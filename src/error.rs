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

#[cfg(feature = "alloc")]
use alloc::boxed::Box;
#[cfg(all(feature = "alloc", not(feature = "std")))]
use alloc::format;
#[cfg(all(feature = "alloc", not(feature = "std")))]
use alloc::string::ToString;
#[cfg(all(feature = "alloc", not(feature = "std"), target_has_atomic = "ptr"))]
use alloc::sync::Arc;
use core::cmp::Ordering;
use core::error::Error as CoreError;
#[cfg(feature = "std")]
use core::fmt::Write as _;
use core::fmt::{self, Debug, Display, Formatter};
use core::hash::{Hash, Hasher};
#[cfg(feature = "std")]
use std::io;
#[cfg(feature = "std")]
use std::sync::Arc;

/// Standard I/O error categories available in `no_std` and `std` environments.
///
/// Mirrors `std::io::ErrorKind` and converts losslessly to and from it when
/// the `std` feature is enabled.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[non_exhaustive]
pub enum ErrorKind {
    /// An entity was not found, often a file.
    NotFound,
    /// The operation lacked the necessary privileges to complete.
    PermissionDenied,
    /// The connection was refused by the remote server.
    ConnectionRefused,
    /// The connection was reset by the remote server.
    ConnectionReset,
    /// The remote host is not reachable.
    HostUnreachable,
    /// The network containing the remote host is not reachable.
    NetworkUnreachable,
    /// The connection was aborted (terminated) by the remote server.
    ConnectionAborted,
    /// The network operation failed because it was not connected yet.
    NotConnected,
    /// A socket address could not be bound because the address is already in
    /// use elsewhere.
    AddrInUse,
    /// A nonexistent interface was requested or the requested address was not
    /// local.
    AddrNotAvailable,
    /// The system's networking is down.
    NetworkDown,
    /// The operation failed because a pipe was closed.
    BrokenPipe,
    /// An entity already exists, often a file.
    AlreadyExists,
    /// The operation needs to block to complete, but the blocking operation was
    /// requested to not occur.
    WouldBlock,
    /// A filesystem object is, unexpectedly, not a directory.
    NotADirectory,
    /// A filesystem object is, unexpectedly, a directory.
    IsADirectory,
    /// A non-empty directory was specified where an empty directory was
    /// expected.
    DirectoryNotEmpty,
    /// The filesystem or storage medium is read-only, but a write operation was
    /// attempted.
    ReadOnlyFilesystem,
    /// Stale network file handle.
    StaleNetworkFileHandle,
    /// A parameter was incorrect.
    InvalidInput,
    /// Data not valid for the operation were encountered.
    InvalidData,
    /// The I/O operation's timeout expired, causing it to be canceled.
    TimedOut,
    /// An error returned when an operation could not be completed because a
    /// call to `write` returned `Ok(0)`.
    WriteZero,
    /// The underlying storage (typically, a filesystem) is full.
    StorageFull,
    /// Seek on unseekable file.
    NotSeekable,
    /// Storage quota exceeded.
    QuotaExceeded,
    /// File larger than allowed or supported.
    FileTooLarge,
    /// Resource is busy.
    ResourceBusy,
    /// Executable file is busy.
    ExecutableFileBusy,
    /// Deadlock (avoided).
    Deadlock,
    /// Cross-device or cross-filesystem (hard) link or rename.
    CrossesDevices,
    /// Too many (hard) links to the same filesystem object.
    TooManyLinks,
    /// A filename was invalid.
    InvalidFilename,
    /// Program argument list too long.
    ArgumentListTooLong,
    /// This operation was interrupted.
    Interrupted,
    /// This operation is unsupported on this platform.
    Unsupported,
    /// An error returned when an operation could not be completed because an
    /// "end of file" was reached prematurely.
    UnexpectedEof,
    /// An operation could not be completed, because it failed to allocate
    /// enough memory.
    OutOfMemory,
    /// A custom error that does not fall under any other I/O error kind.
    Other,
}

impl ErrorKind {
    /// Returns a static human-readable description of this error kind.
    #[inline]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::NotFound => "entity not found",
            Self::PermissionDenied => "permission denied",
            Self::ConnectionRefused => "connection refused",
            Self::ConnectionReset => "connection reset",
            Self::HostUnreachable => "host unreachable",
            Self::NetworkUnreachable => "network unreachable",
            Self::ConnectionAborted => "connection aborted",
            Self::NotConnected => "not connected",
            Self::AddrInUse => "address in use",
            Self::AddrNotAvailable => "address not available",
            Self::NetworkDown => "network down",
            Self::BrokenPipe => "broken pipe",
            Self::AlreadyExists => "entity already exists",
            Self::WouldBlock => "operation would block",
            Self::NotADirectory => "not a directory",
            Self::IsADirectory => "is a directory",
            Self::DirectoryNotEmpty => "directory not empty",
            Self::ReadOnlyFilesystem => "read-only filesystem or storage medium",
            Self::StaleNetworkFileHandle => "stale network file handle",
            Self::InvalidInput => "invalid input parameter",
            Self::InvalidData => "invalid data",
            Self::TimedOut => "timed out",
            Self::WriteZero => "write zero",
            Self::StorageFull => "storage full",
            Self::NotSeekable => "seek on unseekable file",
            Self::QuotaExceeded => "quota exceeded",
            Self::FileTooLarge => "file too large",
            Self::ResourceBusy => "resource busy",
            Self::ExecutableFileBusy => "executable file busy",
            Self::Deadlock => "deadlock",
            Self::CrossesDevices => "cross-device link or rename",
            Self::TooManyLinks => "too many links",
            Self::InvalidFilename => "invalid filename",
            Self::ArgumentListTooLong => "argument list too long",
            Self::Interrupted => "operation interrupted",
            Self::Unsupported => "unsupported",
            Self::UnexpectedEof => "unexpected end of file",
            Self::OutOfMemory => "out of memory",
            Self::Other => "other error",
        }
    }

    #[cfg(feature = "std")]
    const fn try_from_std(kind: io::ErrorKind) -> Option<Self> {
        Some(match kind {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            io::ErrorKind::ConnectionRefused => Self::ConnectionRefused,
            io::ErrorKind::ConnectionReset => Self::ConnectionReset,
            io::ErrorKind::HostUnreachable => Self::HostUnreachable,
            io::ErrorKind::NetworkUnreachable => Self::NetworkUnreachable,
            io::ErrorKind::ConnectionAborted => Self::ConnectionAborted,
            io::ErrorKind::NotConnected => Self::NotConnected,
            io::ErrorKind::AddrInUse => Self::AddrInUse,
            io::ErrorKind::AddrNotAvailable => Self::AddrNotAvailable,
            io::ErrorKind::NetworkDown => Self::NetworkDown,
            io::ErrorKind::BrokenPipe => Self::BrokenPipe,
            io::ErrorKind::AlreadyExists => Self::AlreadyExists,
            io::ErrorKind::WouldBlock => Self::WouldBlock,
            io::ErrorKind::NotADirectory => Self::NotADirectory,
            io::ErrorKind::IsADirectory => Self::IsADirectory,
            io::ErrorKind::DirectoryNotEmpty => Self::DirectoryNotEmpty,
            io::ErrorKind::ReadOnlyFilesystem => Self::ReadOnlyFilesystem,
            io::ErrorKind::StaleNetworkFileHandle => Self::StaleNetworkFileHandle,
            io::ErrorKind::InvalidInput => Self::InvalidInput,
            io::ErrorKind::InvalidData => Self::InvalidData,
            io::ErrorKind::TimedOut => Self::TimedOut,
            io::ErrorKind::WriteZero => Self::WriteZero,
            io::ErrorKind::StorageFull => Self::StorageFull,
            io::ErrorKind::NotSeekable => Self::NotSeekable,
            io::ErrorKind::QuotaExceeded => Self::QuotaExceeded,
            io::ErrorKind::FileTooLarge => Self::FileTooLarge,
            io::ErrorKind::ResourceBusy => Self::ResourceBusy,
            io::ErrorKind::ExecutableFileBusy => Self::ExecutableFileBusy,
            io::ErrorKind::Deadlock => Self::Deadlock,
            io::ErrorKind::CrossesDevices => Self::CrossesDevices,
            io::ErrorKind::TooManyLinks => Self::TooManyLinks,
            io::ErrorKind::InvalidFilename => Self::InvalidFilename,
            io::ErrorKind::ArgumentListTooLong => Self::ArgumentListTooLong,
            io::ErrorKind::Interrupted => Self::Interrupted,
            io::ErrorKind::Unsupported => Self::Unsupported,
            io::ErrorKind::UnexpectedEof => Self::UnexpectedEof,
            io::ErrorKind::OutOfMemory => Self::OutOfMemory,
            io::ErrorKind::Other => Self::Other,
            _ => return None,
        })
    }
}

impl Display for ErrorKind {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(feature = "std")]
impl From<io::ErrorKind> for ErrorKind {
    #[inline]
    fn from(kind: io::ErrorKind) -> Self {
        Self::try_from_std(kind).unwrap_or(Self::Other)
    }
}

#[cfg(feature = "std")]
impl From<ErrorKind> for io::ErrorKind {
    #[inline]
    fn from(kind: ErrorKind) -> Self {
        match kind {
            ErrorKind::NotFound => Self::NotFound,
            ErrorKind::PermissionDenied => Self::PermissionDenied,
            ErrorKind::ConnectionRefused => Self::ConnectionRefused,
            ErrorKind::ConnectionReset => Self::ConnectionReset,
            ErrorKind::HostUnreachable => Self::HostUnreachable,
            ErrorKind::NetworkUnreachable => Self::NetworkUnreachable,
            ErrorKind::ConnectionAborted => Self::ConnectionAborted,
            ErrorKind::NotConnected => Self::NotConnected,
            ErrorKind::AddrInUse => Self::AddrInUse,
            ErrorKind::AddrNotAvailable => Self::AddrNotAvailable,
            ErrorKind::NetworkDown => Self::NetworkDown,
            ErrorKind::BrokenPipe => Self::BrokenPipe,
            ErrorKind::AlreadyExists => Self::AlreadyExists,
            ErrorKind::WouldBlock => Self::WouldBlock,
            ErrorKind::NotADirectory => Self::NotADirectory,
            ErrorKind::IsADirectory => Self::IsADirectory,
            ErrorKind::DirectoryNotEmpty => Self::DirectoryNotEmpty,
            ErrorKind::ReadOnlyFilesystem => Self::ReadOnlyFilesystem,
            ErrorKind::StaleNetworkFileHandle => Self::StaleNetworkFileHandle,
            ErrorKind::InvalidInput => Self::InvalidInput,
            ErrorKind::InvalidData => Self::InvalidData,
            ErrorKind::TimedOut => Self::TimedOut,
            ErrorKind::WriteZero => Self::WriteZero,
            ErrorKind::StorageFull => Self::StorageFull,
            ErrorKind::NotSeekable => Self::NotSeekable,
            ErrorKind::QuotaExceeded => Self::QuotaExceeded,
            ErrorKind::FileTooLarge => Self::FileTooLarge,
            ErrorKind::ResourceBusy => Self::ResourceBusy,
            ErrorKind::ExecutableFileBusy => Self::ExecutableFileBusy,
            ErrorKind::Deadlock => Self::Deadlock,
            ErrorKind::CrossesDevices => Self::CrossesDevices,
            ErrorKind::TooManyLinks => Self::TooManyLinks,
            ErrorKind::InvalidFilename => Self::InvalidFilename,
            ErrorKind::ArgumentListTooLong => Self::ArgumentListTooLong,
            ErrorKind::Interrupted => Self::Interrupted,
            ErrorKind::Unsupported => Self::Unsupported,
            ErrorKind::UnexpectedEof => Self::UnexpectedEof,
            ErrorKind::OutOfMemory => Self::OutOfMemory,
            ErrorKind::Other => Self::Other,
        }
    }
}

#[cfg(feature = "std")]
impl PartialEq<io::ErrorKind> for ErrorKind {
    #[inline]
    fn eq(&self, other: &io::ErrorKind) -> bool {
        io::ErrorKind::from(*self) == *other
    }
}

#[cfg(feature = "std")]
impl PartialEq<ErrorKind> for io::ErrorKind {
    #[inline]
    fn eq(&self, other: &ErrorKind) -> bool {
        *self == Self::from(*other)
    }
}

/// Static I/O error descriptor usable in `const` and allocator-free `no_std`
/// contexts while keeping [`IoError`] pointer-sized.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct StaticIoError {
    /// Category of the I/O error.
    pub kind: ErrorKind,
    /// Static human-readable message describing the failure.
    pub message: &'static str,
}

impl StaticIoError {
    /// Creates a new static I/O error descriptor.
    #[inline]
    pub const fn new(kind: ErrorKind, message: &'static str) -> Self {
        Self { kind, message }
    }
}

impl Display for StaticIoError {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.message)
    }
}

impl CoreError for StaticIoError {}

macro_rules! static_io_err {
    ($kind:expr, $msg:literal) => {{
        static ERR: $crate::StaticIoError = $crate::StaticIoError::new($kind, $msg);
        $crate::IoError::from_static(&ERR)
    }};
}
pub(crate) use static_io_err;

/// Specialized `Result` type for `amplify_io` operations.
pub type IoResult<T> = Result<T, IoError>;

#[cfg(feature = "std")]
struct StackBuf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

#[cfg(feature = "std")]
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

#[cfg(feature = "std")]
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

#[cfg(feature = "std")]
struct MatchBuf<'a> {
    expected: &'a [u8],
    pos: usize,
}

#[cfg(feature = "std")]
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

#[cfg(feature = "std")]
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

#[cfg(feature = "std")]
struct CustomError {
    error: io::Error,
    key: (Box<str>, Option<Box<str>>),
}

#[cfg(feature = "std")]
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

#[cfg(all(feature = "alloc", not(feature = "std"), target_has_atomic = "ptr"))]
struct CustomError {
    kind: ErrorKind,
    error: Box<dyn CoreError + Send + Sync + 'static>,
    key: (Box<str>, Option<Box<str>>),
}

#[cfg(all(feature = "alloc", not(feature = "std"), target_has_atomic = "ptr"))]
impl CustomError {
    fn new<E: CoreError + Send + Sync + 'static>(kind: ErrorKind, error: E) -> Self {
        let display = error.to_string().into_boxed_str();
        let debug = Some(format!("{error:?}").into_boxed_str());
        Self {
            kind,
            error: Box::new(error),
            key: (display, debug),
        }
    }
}

#[cfg(all(
    feature = "alloc",
    not(feature = "std"),
    not(target_has_atomic = "ptr")
))]
struct FallbackCustomError {
    kind: ErrorKind,
    error: Option<Box<dyn CoreError + Send + Sync + 'static>>,
    key: (Box<str>, Option<Box<str>>),
}

#[cfg(all(
    feature = "alloc",
    not(feature = "std"),
    not(target_has_atomic = "ptr")
))]
impl Clone for FallbackCustomError {
    fn clone(&self) -> Self {
        Self {
            kind: self.kind,
            error: None,
            key: self.key.clone(),
        }
    }
}

#[cfg(all(
    feature = "alloc",
    not(feature = "std"),
    not(target_has_atomic = "ptr")
))]
impl FallbackCustomError {
    fn new<E: CoreError + Send + Sync + 'static>(kind: ErrorKind, error: E) -> Self {
        let display = error.to_string().into_boxed_str();
        let debug = Some(format!("{error:?}").into_boxed_str());
        Self {
            kind,
            error: Some(Box::new(error)),
            key: (display, debug),
        }
    }
}

#[cfg(feature = "std")]
struct SharedIoError(Arc<CustomError>);

#[cfg(feature = "std")]
impl Display for SharedIoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0.error, f)
    }
}

#[cfg(feature = "std")]
impl Debug for SharedIoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(inner) = self.0.error.get_ref() {
            Debug::fmt(inner, f)
        } else {
            Debug::fmt(&self.0.error, f)
        }
    }
}

#[cfg(feature = "std")]
impl CoreError for SharedIoError {
    fn source(&self) -> Option<&(dyn CoreError + 'static)> {
        self.0.error.source()
    }
}

#[cfg(feature = "std")]
struct SharedStaticIoError(&'static StaticIoError);

#[cfg(feature = "std")]
impl Display for SharedStaticIoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.message)
    }
}

#[cfg(feature = "std")]
impl Debug for SharedStaticIoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Debug::fmt(&self.0.message, f)
    }
}

#[cfg(feature = "std")]
impl CoreError for SharedStaticIoError {}

#[derive(Clone)]
enum IoErrorRepr {
    Kind(ErrorKind),
    Static(&'static StaticIoError),
    #[cfg(feature = "std")]
    StdKind(io::ErrorKind),
    #[cfg(feature = "std")]
    Os(i32),
    #[cfg(all(feature = "alloc", target_has_atomic = "ptr"))]
    Custom(Arc<CustomError>),
    #[cfg(all(
        feature = "alloc",
        not(feature = "std"),
        not(target_has_atomic = "ptr")
    ))]
    Custom(Box<FallbackCustomError>),
}

/// Cloneable, comparable, hashable I/O error usable across `core`, `alloc`, and
/// `std`.
///
/// Bare [`ErrorKind`], static messages ([`StaticIoError`]), and (under `std`)
/// raw OS error codes are stored inline without heap allocation, while custom
/// error payloads (under `alloc` / `std`) are shared via `Arc` so [`Clone`] is
/// O(1) and lossless on targets with pointer atomics.
///
/// Converting a custom error captures its [`Display`] text and the [`Debug`]
/// text of its inner payload, if present. Equality, ordering, and hashing use
/// this immutable snapshot, shared across clones. The snapshot costs space
/// proportional to the rendered text. Formatting the wrapper itself still
/// delegates to the live error, whose output may change over time.
///
/// # Example
/// ```
/// use amplify_io::{ErrorKind, IoError};
///
/// let err = IoError::from(ErrorKind::InvalidInput);
/// assert_eq!(err.kind(), ErrorKind::InvalidInput);
/// assert_eq!(err.clone(), err);
/// ```
#[derive(Clone)]
pub struct IoError(IoErrorRepr);

impl IoError {
    /// Creates an [`IoError`] from a bare [`ErrorKind`] without allocation.
    #[inline]
    pub const fn from_kind(kind: ErrorKind) -> Self {
        Self(IoErrorRepr::Kind(kind))
    }

    /// Creates an [`IoError`] from a static [`StaticIoError`] descriptor
    /// without allocation.
    #[inline]
    pub const fn from_static(err: &'static StaticIoError) -> Self {
        Self(IoErrorRepr::Static(err))
    }

    /// Creates a new I/O error from a known [`ErrorKind`] and arbitrary custom
    /// error payload.
    #[cfg(feature = "alloc")]
    pub fn new<E>(kind: ErrorKind, error: E) -> Self
    where
        E: CoreError + Send + Sync + 'static,
    {
        #[cfg(feature = "std")]
        {
            Self::from(io::Error::new(kind.into(), error))
        }
        #[cfg(all(not(feature = "std"), target_has_atomic = "ptr"))]
        {
            Self(IoErrorRepr::Custom(Arc::new(CustomError::new(kind, error))))
        }
        #[cfg(all(not(feature = "std"), not(target_has_atomic = "ptr")))]
        {
            Self(IoErrorRepr::Custom(Box::new(FallbackCustomError::new(
                kind, error,
            ))))
        }
    }

    /// Creates a new [`ErrorKind::Other`] I/O error from an arbitrary custom
    /// error payload.
    #[cfg(feature = "alloc")]
    #[inline]
    pub fn other<E>(error: E) -> Self
    where
        E: CoreError + Send + Sync + 'static,
    {
        Self::new(ErrorKind::Other, error)
    }

    /// Returns the [`ErrorKind`] of this error.
    #[inline]
    pub fn kind(&self) -> ErrorKind {
        match &self.0 {
            IoErrorRepr::Kind(kind) => *kind,
            IoErrorRepr::Static(err) => err.kind,
            #[cfg(feature = "std")]
            IoErrorRepr::StdKind(kind) => ErrorKind::from(*kind),
            #[cfg(feature = "std")]
            IoErrorRepr::Os(code) => io::Error::from_raw_os_error(*code).kind().into(),
            #[cfg(feature = "std")]
            IoErrorRepr::Custom(err) => err.error.kind().into(),
            #[cfg(all(feature = "alloc", not(feature = "std")))]
            IoErrorRepr::Custom(err) => err.kind,
        }
    }

    /// Returns the OS error that this error represents, if any.
    #[inline]
    pub fn raw_os_error(&self) -> Option<i32> {
        match &self.0 {
            #[cfg(feature = "std")]
            IoErrorRepr::Os(code) => Some(*code),
            _ => None,
        }
    }

    /// Returns a reference to the inner custom error payload, if any.
    #[inline]
    pub fn get_ref(&self) -> Option<&(dyn CoreError + Send + Sync + 'static)> {
        match &self.0 {
            IoErrorRepr::Static(err) => Some(*err),
            #[cfg(feature = "std")]
            IoErrorRepr::Custom(err) => err.error.get_ref(),
            #[cfg(all(feature = "alloc", not(feature = "std"), target_has_atomic = "ptr"))]
            IoErrorRepr::Custom(err) => Some(&*err.error),
            #[cfg(all(
                feature = "alloc",
                not(feature = "std"),
                not(target_has_atomic = "ptr")
            ))]
            IoErrorRepr::Custom(err) => err.error.as_deref(),
            _ => None,
        }
    }

    #[inline]
    fn variant_rank(&self) -> u8 {
        match &self.0 {
            IoErrorRepr::Kind(_) => 0,
            #[cfg(feature = "std")]
            IoErrorRepr::StdKind(_) => 1,
            #[cfg(feature = "std")]
            IoErrorRepr::Os(_) => 2,
            IoErrorRepr::Static(_) => 3,
            #[cfg(feature = "alloc")]
            IoErrorRepr::Custom(_) => 4,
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
        match self.variant_rank().cmp(&other.variant_rank()) {
            Ordering::Equal => {}
            ordering => return ordering,
        }
        match (&self.0, &other.0) {
            (IoErrorRepr::Kind(_), IoErrorRepr::Kind(_)) => Ordering::Equal,
            (IoErrorRepr::Static(a), IoErrorRepr::Static(b)) => a.message.cmp(b.message),
            #[cfg(feature = "std")]
            (IoErrorRepr::StdKind(a), IoErrorRepr::StdKind(b)) => a.cmp(b),
            #[cfg(feature = "std")]
            (IoErrorRepr::Os(a), IoErrorRepr::Os(b)) => a.cmp(b),
            #[cfg(all(feature = "alloc", target_has_atomic = "ptr"))]
            (IoErrorRepr::Custom(a), IoErrorRepr::Custom(b)) => {
                if Arc::ptr_eq(a, b) {
                    return Ordering::Equal;
                }
                a.key.cmp(&b.key)
            }
            #[cfg(all(
                feature = "alloc",
                not(feature = "std"),
                not(target_has_atomic = "ptr")
            ))]
            (IoErrorRepr::Custom(a), IoErrorRepr::Custom(b)) => a.key.cmp(&b.key),
            _ => unreachable!("matching variant_rank guarantees matching IoErrorRepr arms"),
        }
    }
}

impl Hash for IoError {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.kind().hash(state);
        self.variant_rank().hash(state);
        match &self.0 {
            IoErrorRepr::Kind(_) => {}
            IoErrorRepr::Static(err) => err.message.hash(state),
            #[cfg(feature = "std")]
            IoErrorRepr::StdKind(kind) => kind.hash(state),
            #[cfg(feature = "std")]
            IoErrorRepr::Os(code) => code.hash(state),
            #[cfg(feature = "alloc")]
            IoErrorRepr::Custom(err) => err.key.hash(state),
        }
    }
}

impl Display for IoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.0 {
            #[cfg(feature = "std")]
            IoErrorRepr::Kind(kind) => {
                Display::fmt(&io::Error::from(io::ErrorKind::from(*kind)), f)
            }
            #[cfg(not(feature = "std"))]
            IoErrorRepr::Kind(kind) => Display::fmt(kind, f),
            IoErrorRepr::Static(err) => f.write_str(err.message),
            #[cfg(feature = "std")]
            IoErrorRepr::StdKind(kind) => Display::fmt(&io::Error::from(*kind), f),
            #[cfg(feature = "std")]
            IoErrorRepr::Os(code) => Display::fmt(&io::Error::from_raw_os_error(*code), f),
            #[cfg(feature = "std")]
            IoErrorRepr::Custom(err) => Display::fmt(&err.error, f),
            #[cfg(all(feature = "alloc", not(feature = "std"), target_has_atomic = "ptr"))]
            IoErrorRepr::Custom(err) => Display::fmt(&*err.error, f),
            #[cfg(all(
                feature = "alloc",
                not(feature = "std"),
                not(target_has_atomic = "ptr")
            ))]
            IoErrorRepr::Custom(err) => f.write_str(&err.key.0),
        }
    }
}

impl Debug for IoError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.0 {
            #[cfg(feature = "std")]
            IoErrorRepr::Kind(kind) => Debug::fmt(&io::Error::from(io::ErrorKind::from(*kind)), f),
            #[cfg(not(feature = "std"))]
            IoErrorRepr::Kind(kind) => f.debug_tuple("Kind").field(kind).finish(),
            IoErrorRepr::Static(err) => f
                .debug_struct("Custom")
                .field("kind", &err.kind)
                .field("error", &err.message)
                .finish(),
            #[cfg(feature = "std")]
            IoErrorRepr::StdKind(kind) => Debug::fmt(&io::Error::from(*kind), f),
            #[cfg(feature = "std")]
            IoErrorRepr::Os(code) => Debug::fmt(&io::Error::from_raw_os_error(*code), f),
            #[cfg(feature = "std")]
            IoErrorRepr::Custom(err) => Debug::fmt(&err.error, f),
            #[cfg(all(feature = "alloc", not(feature = "std"), target_has_atomic = "ptr"))]
            IoErrorRepr::Custom(err) => f
                .debug_struct("Custom")
                .field("kind", &err.kind)
                .field("error", &err.error)
                .finish(),
            #[cfg(all(
                feature = "alloc",
                not(feature = "std"),
                not(target_has_atomic = "ptr")
            ))]
            IoErrorRepr::Custom(err) => f
                .debug_struct("Custom")
                .field("kind", &err.kind)
                .field("error", &err.key.0)
                .finish(),
        }
    }
}

impl CoreError for IoError {
    fn source(&self) -> Option<&(dyn CoreError + 'static)> {
        match &self.0 {
            #[cfg(feature = "std")]
            IoErrorRepr::Custom(err) => err.error.source(),
            #[cfg(all(feature = "alloc", not(feature = "std"), target_has_atomic = "ptr"))]
            IoErrorRepr::Custom(err) => err.error.source(),
            #[cfg(all(
                feature = "alloc",
                not(feature = "std"),
                not(target_has_atomic = "ptr")
            ))]
            IoErrorRepr::Custom(err) => err.error.as_deref().and_then(CoreError::source),
            _ => None,
        }
    }
}

impl From<ErrorKind> for IoError {
    #[inline]
    fn from(kind: ErrorKind) -> Self {
        Self::from_kind(kind)
    }
}

impl From<&'static StaticIoError> for IoError {
    #[inline]
    fn from(err: &'static StaticIoError) -> Self {
        Self::from_static(err)
    }
}

#[cfg(feature = "std")]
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
            if let Some(shared_static) = inner.downcast_ref::<SharedStaticIoError>()
                && io::ErrorKind::from(shared_static.0.kind) == kind
            {
                return Self(IoErrorRepr::Static(shared_static.0));
            }
        } else if is_plain_kind(&err, kind) {
            return Self::from(kind);
        }
        Self(IoErrorRepr::Custom(Arc::new(CustomError::new(err))))
    }
}

#[cfg(feature = "std")]
impl From<io::ErrorKind> for IoError {
    #[inline]
    fn from(kind: io::ErrorKind) -> Self {
        match ErrorKind::try_from_std(kind) {
            Some(mapped) => Self(IoErrorRepr::Kind(mapped)),
            None => Self(IoErrorRepr::StdKind(kind)),
        }
    }
}

#[cfg(feature = "std")]
impl From<IoError> for io::Error {
    fn from(err: IoError) -> Self {
        match err.0 {
            IoErrorRepr::Kind(kind) => io::Error::from(io::ErrorKind::from(kind)),
            IoErrorRepr::Static(err) => io::Error::new(err.kind.into(), SharedStaticIoError(err)),
            IoErrorRepr::StdKind(kind) => io::Error::from(kind),
            IoErrorRepr::Os(code) => io::Error::from_raw_os_error(code),
            IoErrorRepr::Custom(arc) => match Arc::try_unwrap(arc) {
                Ok(inner) => inner.error,
                Err(shared) => io::Error::new(shared.error.kind(), SharedIoError(shared)),
            },
        }
    }
}

#[cfg(all(test, feature = "std"))]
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
        impl CoreError for Progress {}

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
        impl CoreError for LongMessage {}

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

        // Static error round-trips losslessly through std::io::Error.
        let s_err = static_io_err!(ErrorKind::UnexpectedEof, "premature end");
        assert_eq!(s_err.kind(), ErrorKind::UnexpectedEof);
        assert_eq!(s_err.to_string(), "premature end");
        let s_rt = IoError::from(io::Error::from(s_err.clone()));
        assert_eq!(s_rt, s_err);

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
        impl CoreError for LeafErr {}

        #[derive(Debug)]
        struct ChainErr(LeafErr);
        impl Display for ChainErr {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                f.write_str("chain")
            }
        }
        impl CoreError for ChainErr {
            fn source(&self) -> Option<&(dyn CoreError + 'static)> {
                Some(&self.0)
            }
        }

        let chain = IoError::new(ErrorKind::InvalidData, ChainErr(LeafErr(1)));
        let chain2 = IoError::new(ErrorKind::InvalidData, ChainErr(LeafErr(2)));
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
