// SPDX-License-Identifier: Apache-2.0
//
// Written in 2019-2026 by
//     Dr. Maxim Orlovsky <orlovsky@ubideco.org>
//
// Copyright 2019-2026 Laboratories for Ubiquitous and Deterministic Computing,
// Institute for Distributed and Cognitive Computing (InDCS), Switzerland.
// All rights reserved.
//
// Copyright (C) 2019-2026 Dr Maxim Orlovsky.
// All rights reserved.
//
// Licensed under the Apache License, Version 2.0 (the "License"); you may not
// use this file except in compliance with the License. You may obtain a copy of
// the License at <http://www.apache.org/licenses/LICENSE-2.0>
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS, WITHOUT
// WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the
// License for the specific language governing permissions and limitations under
// the License.

use std::cmp::Ordering;
use std::error::Error as StdError;
use std::fmt::{self, Debug, Display, Formatter, Write as _};
use std::hash::{Hash, Hasher};
use std::io;
use std::sync::Arc;

struct StackBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackBuf<N> {
    #[inline]
    const fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    #[inline]
    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl<const N: usize> fmt::Write for StackBuf<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let Some(end) = self.len.checked_add(bytes.len()) else {
            return Err(fmt::Error);
        };
        if end > N {
            return Err(fmt::Error);
        }
        self.buf[self.len..end].copy_from_slice(bytes);
        self.len = end;
        Ok(())
    }
}

struct MatchBuf<'a> {
    expected: &'a [u8],
    pos: usize,
}

impl fmt::Write for MatchBuf<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let Some(end) = self.pos.checked_add(bytes.len()) else {
            return Err(fmt::Error);
        };
        if end > self.expected.len() || &self.expected[self.pos..end] != bytes {
            return Err(fmt::Error);
        }
        self.pos = end;
        Ok(())
    }
}

fn is_plain_kind(err: &io::Error, kind: io::ErrorKind) -> bool {
    let plain = io::Error::from(kind);
    let mut expected_dbg = StackBuf::<128>::new();
    if write!(expected_dbg, "{plain:?}").is_err() {
        return false;
    }
    let mut dbg_matcher = MatchBuf {
        expected: expected_dbg.as_bytes(),
        pos: 0,
    };
    if write!(dbg_matcher, "{err:?}").is_err() || dbg_matcher.pos != expected_dbg.len {
        return false;
    }
    let mut expected_disp = StackBuf::<128>::new();
    if write!(expected_disp, "{plain}").is_err() {
        return false;
    }
    let mut disp_matcher = MatchBuf {
        expected: expected_disp.as_bytes(),
        pos: 0,
    };
    write!(disp_matcher, "{err}").is_ok() && disp_matcher.pos == expected_disp.len
}

struct CustomError {
    error: io::Error,
    key: (Box<str>, Option<Box<str>>),
}

impl CustomError {
    fn new(error: io::Error) -> Self {
        // Formatting can depend on mutable state. Capture both fields before
        // the error can enter a collection, and share them with every clone.
        let display = error.to_string().into_boxed_str();
        let debug = error
            .get_ref()
            .map(|inner| format!("{inner:?}").into_boxed_str());
        Self {
            error,
            key: (display, debug),
        }
    }
}

struct SharedIoError(Arc<CustomError>);

impl Display for SharedIoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0.error, f)
    }
}

impl Debug for SharedIoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(inner) = self.0.error.get_ref() {
            Debug::fmt(inner, f)
        } else {
            Debug::fmt(&self.0.error, f)
        }
    }
}

impl StdError for SharedIoError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.0.error.source()
    }
}

#[derive(Clone)]
enum IoErrorRepr {
    Kind(io::ErrorKind),
    Os(i32),
    Custom(Arc<CustomError>),
}

/// Cloneable, comparable, hashable I/O error wrapper preserving
/// [`io::ErrorKind`], raw OS error codes, and custom inner errors.
///
/// Bare [`io::ErrorKind`] and raw OS error values are stored inline without
/// heap allocation, while custom [`io::Error`] payloads are shared via [`Arc`]
/// so [`Clone`] is O(1) and lossless.
///
/// Converting a custom error captures its [`Display`] text and the [`Debug`]
/// text of its inner payload, if present. Equality, ordering, and hashing use
/// this immutable snapshot, shared across clones. The snapshot costs space
/// proportional to the rendered text. Formatting the wrapper itself still
/// delegates to the live error, whose output may change over time.
///
/// # Example
/// ```
/// use std::io;
///
/// use amplify_io::IoError;
///
/// let err = IoError::from(io::Error::new(io::ErrorKind::InvalidInput, "bad input"));
/// assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
/// assert_eq!(err.clone(), err);
/// ```
#[derive(Clone)]
pub struct IoError(IoErrorRepr);

impl IoError {
    /// Returns [`io::ErrorKind`] of this error.
    #[inline]
    pub fn kind(&self) -> io::ErrorKind {
        match &self.0 {
            IoErrorRepr::Kind(kind) => *kind,
            IoErrorRepr::Os(code) => io::Error::from_raw_os_error(*code).kind(),
            IoErrorRepr::Custom(err) => err.error.kind(),
        }
    }

    /// Returns the OS error that this error represents, if any.
    #[inline]
    pub fn raw_os_error(&self) -> Option<i32> {
        match &self.0 {
            IoErrorRepr::Os(code) => Some(*code),
            IoErrorRepr::Kind(_) | IoErrorRepr::Custom(_) => None,
        }
    }

    /// Returns a reference to the inner custom error payload, if any.
    #[inline]
    pub fn get_ref(&self) -> Option<&(dyn StdError + Send + Sync + 'static)> {
        match &self.0 {
            IoErrorRepr::Custom(err) => err.error.get_ref(),
            IoErrorRepr::Kind(_) | IoErrorRepr::Os(_) => None,
        }
    }
}

impl PartialEq for IoError {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for IoError {}

impl PartialOrd for IoError {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for IoError {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.kind().cmp(&other.kind()) {
            Ordering::Equal => {}
            ordering => return ordering,
        }
        match (&self.0, &other.0) {
            (IoErrorRepr::Kind(_), IoErrorRepr::Kind(_)) => Ordering::Equal,
            (IoErrorRepr::Kind(_), _) => Ordering::Less,
            (_, IoErrorRepr::Kind(_)) => Ordering::Greater,
            (IoErrorRepr::Os(a), IoErrorRepr::Os(b)) => a.cmp(b),
            (IoErrorRepr::Os(_), IoErrorRepr::Custom(_)) => Ordering::Less,
            (IoErrorRepr::Custom(_), IoErrorRepr::Os(_)) => Ordering::Greater,
            (IoErrorRepr::Custom(a), IoErrorRepr::Custom(b)) => {
                if Arc::ptr_eq(a, b) {
                    return Ordering::Equal;
                }
                a.key.cmp(&b.key)
            }
        }
    }
}

impl Hash for IoError {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.kind().hash(state);
        match &self.0 {
            IoErrorRepr::Kind(_) => 0u8.hash(state),
            IoErrorRepr::Os(code) => {
                1u8.hash(state);
                code.hash(state);
            }
            IoErrorRepr::Custom(err) => {
                2u8.hash(state);
                err.key.hash(state);
            }
        }
    }
}

impl Display for IoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.0 {
            IoErrorRepr::Kind(kind) => Display::fmt(&io::Error::from(*kind), f),
            IoErrorRepr::Os(code) => Display::fmt(&io::Error::from_raw_os_error(*code), f),
            IoErrorRepr::Custom(err) => Display::fmt(&err.error, f),
        }
    }
}

impl Debug for IoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.0 {
            IoErrorRepr::Kind(kind) => Debug::fmt(&io::Error::from(*kind), f),
            IoErrorRepr::Os(code) => Debug::fmt(&io::Error::from_raw_os_error(*code), f),
            IoErrorRepr::Custom(err) => Debug::fmt(&err.error, f),
        }
    }
}

impl StdError for IoError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match &self.0 {
            IoErrorRepr::Custom(err) => err.error.source(),
            IoErrorRepr::Kind(_) | IoErrorRepr::Os(_) => None,
        }
    }
}

impl From<io::Error> for IoError {
    fn from(err: io::Error) -> Self {
        if let Some(code) = err.raw_os_error() {
            return Self(IoErrorRepr::Os(code));
        }
        let kind = err.kind();
        if let Some(inner) = err.get_ref() {
            if let Some(shared) = inner.downcast_ref::<SharedIoError>()
                && shared.0.error.kind() == kind
            {
                return Self(IoErrorRepr::Custom(Arc::clone(&shared.0)));
            }
        } else if is_plain_kind(&err, kind) {
            return Self(IoErrorRepr::Kind(kind));
        }
        Self(IoErrorRepr::Custom(Arc::new(CustomError::new(err))))
    }
}

impl From<io::ErrorKind> for IoError {
    #[inline]
    fn from(kind: io::ErrorKind) -> Self {
        Self(IoErrorRepr::Kind(kind))
    }
}

impl From<IoError> for io::Error {
    fn from(err: IoError) -> Self {
        match err.0 {
            IoErrorRepr::Kind(kind) => io::Error::from(kind),
            IoErrorRepr::Os(code) => io::Error::from_raw_os_error(code),
            IoErrorRepr::Custom(arc) => match Arc::try_unwrap(arc) {
                Ok(inner) => inner.error,
                Err(shared) => io::Error::new(shared.error.kind(), SharedIoError(shared)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};
    use std::hash::DefaultHasher;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    use super::*;

    fn hash_of(error: &IoError) -> u64 {
        let mut hasher = DefaultHasher::new();
        error.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn custom_keys_remain_stable_when_debug_or_display_changes() {
        #[derive(Debug)]
        struct Progress {
            count: AtomicUsize,
            state: Mutex<()>,
        }

        impl Display for Progress {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                Display::fmt(&self.count.load(AtomicOrdering::Relaxed), f)
            }
        }
        impl StdError for Progress {}

        let make_error = |count| {
            IoError::from(io::Error::other(Progress {
                count: AtomicUsize::new(count),
                state: Mutex::new(()),
            }))
        };
        let error = make_error(1);
        let same = make_error(1);
        let later = make_error(2);
        let hash = hash_of(&error);
        let hashed = HashSet::from([error.clone()]);
        let sorted = BTreeSet::from([error.clone(), later.clone()]);
        let progress = error.get_ref().unwrap().downcast_ref::<Progress>().unwrap();

        // Even just locking the mutex changes its derived Debug output.
        let _guard = progress.state.lock().unwrap();
        assert_eq!(error, same);
        assert_eq!(hash_of(&error), hash);
        progress.count.store(3, AtomicOrdering::Relaxed);
        assert_eq!(error.to_string(), "3");
        assert!(error < later);
        assert!(hashed.contains(&error));
        assert!(sorted.contains(&same));
        let recovered = IoError::from(io::Error::from(error.clone()));
        assert_eq!(recovered, same);
        assert_eq!(hash_of(&recovered), hash);
    }

    #[test]
    fn long_custom_keys_are_rendered_once_across_clones() {
        struct LongMessage(Arc<AtomicUsize>);

        impl Display for LongMessage {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                self.0.fetch_add(1, AtomicOrdering::Relaxed);
                write!(f, "{:0400}", 1)
            }
        }
        impl Debug for LongMessage {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                Display::fmt(self, f)
            }
        }
        impl StdError for LongMessage {}

        let calls = Arc::new(AtomicUsize::new(0));
        let error = IoError::from(io::Error::other(LongMessage(Arc::clone(&calls))));
        let other = IoError::from(io::Error::other(LongMessage(Arc::default())));
        let clone = error.clone();
        for key in [&error, &clone] {
            assert_eq!(hash_of(key), hash_of(&other));
            assert_eq!(*key, other);
        }
        assert_eq!(calls.load(AtomicOrdering::Relaxed), 2);
    }

    #[test]
    fn io_error_traits_formatting_and_conversions() {
        let from_kind = IoError::from(io::ErrorKind::NotFound);
        assert_eq!(from_kind.kind(), io::ErrorKind::NotFound);
        assert!(from_kind.source().is_none());

        let detailed = IoError::from(io::Error::other("alpha"));
        let detailed_same = IoError::from(io::Error::other("alpha"));
        let detailed_diff = IoError::from(io::Error::other("beta"));
        let cloned = detailed.clone();

        assert_eq!(detailed, detailed_same);
        assert_eq!(detailed, cloned);
        assert_ne!(detailed, detailed_diff);
        assert_ne!(detailed, from_kind);

        assert_eq!(detailed.partial_cmp(&detailed_same), Some(Ordering::Equal));
        assert_eq!(detailed.cmp(&detailed_diff), Ordering::Less);
        assert_ne!(from_kind.cmp(&detailed), Ordering::Equal);

        let mut set = HashSet::new();
        assert!(set.insert(detailed_same));
        assert!(!set.insert(cloned.clone()));
        assert!(set.insert(from_kind.clone()));

        assert!(format!("{detailed}").contains("alpha"));
        assert!(format!("{detailed:?}").contains("alpha"));

        let recovered_detailed: io::Error = detailed.into();
        assert_eq!(recovered_detailed.kind(), io::ErrorKind::Other);
        assert_eq!(recovered_detailed.to_string(), "alpha");

        let recovered_cloned: io::Error = cloned.into();
        assert_eq!(recovered_cloned.kind(), io::ErrorKind::Other);
        assert_eq!(recovered_cloned.to_string(), "alpha");
        assert!(recovered_cloned.get_ref().is_some());

        let recovered_kind: io::Error = from_kind.into();
        assert_eq!(recovered_kind.kind(), io::ErrorKind::NotFound);
        assert!(recovered_kind.get_ref().is_none());
    }

    #[test]
    fn io_error_compact_layout_kind_os_source_and_composite_hash() {
        use std::io::Read as _;

        assert!(size_of::<IoError>() <= 16);

        // Bare ErrorKind equals From<io::Error::from(kind)> across round-trips.
        for kind in [
            io::ErrorKind::NotFound,
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::WouldBlock,
            io::ErrorKind::Interrupted,
            io::ErrorKind::InvalidInput,
            io::ErrorKind::InvalidData,
            io::ErrorKind::UnexpectedEof,
            io::ErrorKind::OutOfMemory,
            io::ErrorKind::Other,
        ] {
            let a = IoError::from(kind);
            let b = IoError::from(io::Error::from(kind));
            assert_eq!(a, b);
            assert_eq!(a.cmp(&b), Ordering::Equal);
            assert_eq!(format!("{a}"), format!("{b}"));
            assert_eq!(format!("{a:?}"), format!("{b:?}"));

            assert_eq!(hash_of(&a), hash_of(&b));

            let round_tripped = IoError::from(io::Error::from(a.clone()));
            assert_eq!(a, round_tripped);
        }

        // Raw OS errors preserve errno across Clone and round-trip.
        let os_err = IoError::from(io::Error::from_raw_os_error(2));
        assert_eq!(os_err.raw_os_error(), Some(2));
        assert_eq!(os_err.clone().raw_os_error(), Some(2));
        assert_ne!(os_err, IoError::from(os_err.kind()));
        let back_os: io::Error = os_err.clone().into();
        assert_eq!(back_os.raw_os_error(), Some(2));
        assert_eq!(IoError::from(back_os), os_err);

        // Custom error with source() chain and lossless round-trip without
        // double-wrapping.
        #[derive(Debug)]
        struct LeafErr(#[allow(dead_code)] u8);
        impl Display for LeafErr {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                f.write_str("leaf")
            }
        }
        impl StdError for LeafErr {}

        #[derive(Debug)]
        struct ChainErr(LeafErr);
        impl Display for ChainErr {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                f.write_str("chain")
            }
        }
        impl StdError for ChainErr {
            fn source(&self) -> Option<&(dyn StdError + 'static)> {
                Some(&self.0)
            }
        }

        let chain = IoError::from(io::Error::new(
            io::ErrorKind::InvalidData,
            ChainErr(LeafErr(1)),
        ));
        let chain2 = IoError::from(io::Error::new(
            io::ErrorKind::InvalidData,
            ChainErr(LeafErr(2)),
        ));
        assert_ne!(chain, chain2);
        assert!(chain < chain2);
        assert!(chain.get_ref().is_some());
        assert_eq!(
            chain.source().map(ToString::to_string).as_deref(),
            Some("leaf")
        );

        let shared_clone = chain.clone();
        let back_shared: io::Error = shared_clone.into();
        assert_eq!(back_shared.to_string(), "chain");
        assert_eq!(
            back_shared.source().map(ToString::to_string).as_deref(),
            Some("leaf")
        );
        let unwrapped = IoError::from(back_shared);
        assert_eq!(unwrapped, chain);
        assert_eq!(
            unwrapped.source().map(ToString::to_string).as_deref(),
            Some("leaf")
        );

        // SimpleMessage errors (such as read_exact EOF) preserve their message.
        let eof_err = io::Cursor::new(&[][..])
            .read_exact(&mut [0u8; 1])
            .unwrap_err();
        let eof_msg = eof_err.to_string();
        let wrapped_eof = IoError::from(eof_err);
        assert_eq!(wrapped_eof.kind(), io::ErrorKind::UnexpectedEof);
        assert_eq!(wrapped_eof.to_string(), eof_msg);
        assert_ne!(wrapped_eof, IoError::from(io::ErrorKind::UnexpectedEof));
        let eof_rt = IoError::from(io::Error::from(wrapped_eof.clone()));
        assert_eq!(eof_rt, wrapped_eof);
        assert_eq!(eof_rt.to_string(), eof_msg);

        // Long keys retain the entire message, including differing suffixes.
        let long_a = IoError::from(io::Error::other("x".repeat(400) + "a"));
        let long_b = IoError::from(io::Error::other("x".repeat(400) + "b"));
        assert!(long_a < long_b);
        assert_eq!(long_a, long_a.clone());

        // Composite keys must not collide on boundary-shifted strings.
        let pair1 = (
            IoError::from(io::Error::other("ab")),
            IoError::from(io::Error::other("c")),
        );
        let pair2 = (
            IoError::from(io::Error::other("a")),
            IoError::from(io::Error::other("bc")),
        );
        let mut h1 = DefaultHasher::new();
        let mut h2 = DefaultHasher::new();
        pair1.hash(&mut h1);
        pair2.hash(&mut h2);
        assert_ne!(h1.finish(), h2.finish());
    }
}
