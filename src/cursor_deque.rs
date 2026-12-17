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

use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp;
use core::fmt::{self, Debug, Formatter};
#[cfg(feature = "std")]
use std::io::{self, IoSlice, IoSliceMut};

use super::deques::{AsDequeMut, AsDequeRef};
use crate::error::static_io_err;
use crate::traits::{self, checked_seek_pos};
use crate::{ErrorKind, IoError, IoResult};

/// A `CursorDeque` wraps an in-memory buffer and provides it with a
/// [`traits::Seek`] (and `std::io::Seek` under `std`) implementation.
///
/// `CursorDeque`s are used with in-memory buffers, anything that implements
/// [`AsDequeRef<u8>`], to allow them to implement [`traits::Read`] and/or
/// [`traits::Write`] (plus `std::io::Read` / `std::io::Write` under `std`),
/// allowing these buffers to be used anywhere you might use a reader or writer
/// that would otherwise need a standard file or network socket.
///
/// This is similar to [`crate::Cursor`], but works with [`VecDeque`].
/// Invalid UTF-8 in [`traits::Read::read_to_string`] leaves both the position
/// and the destination unchanged.
///
/// Seeking beyond the end is allowed. The next nonempty write fills the
/// gap with zeroes. Use [`Self::with_write_limit`] for untrusted positions.
/// Buffer growth uses fallible reservation, but obtaining mutable access
/// to a shared or borrowed copy-on-write buffer can first clone the entire
/// deque using infallible allocation.
#[derive(Clone, PartialEq, Eq)]
pub struct CursorDeque<T: AsDequeRef<u8>> {
    inner: T,
    pos: u64,
    write_limit: u64,
}

impl<T: AsDequeRef<u8> + Default> Default for CursorDeque<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: AsDequeRef<u8>> CursorDeque<T> {
    /// Creates a new cursor wrapping the provided underlying in-memory buffer.
    ///
    /// Starts at position zero with no configured write limit.
    #[inline]
    pub fn new(inner: T) -> Self {
        Self::with_write_limit(inner, u64::MAX)
    }

    /// Creates a cursor that permits writes ending at or before `limit`.
    ///
    /// A nonempty write that would exceed the limit fails with
    /// [`ErrorKind::FileTooLarge`] before copying or reserving any buffer
    /// space. Position overflow returns [`ErrorKind::InvalidInput`]. Empty
    /// writes always succeed.
    ///
    /// The limit applies only to writes through this cursor. Existing
    /// contents, reads, seeks and direct mutation via [`Self::get_mut`]
    /// remain unrestricted. Allocated capacity can exceed the limit.
    ///
    /// ```
    /// use amplify_io::alloc::collections::VecDeque;
    /// use amplify_io::traits::Write;
    /// use amplify_io::{CursorDeque, ErrorKind};
    ///
    /// let mut cursor = CursorDeque::with_write_limit(VecDeque::new(), 4);
    /// cursor.set_position(3);
    /// cursor.write_all(b"x").unwrap();
    /// assert_eq!(
    ///     cursor.write(b"y").unwrap_err().kind(),
    ///     ErrorKind::FileTooLarge
    /// );
    /// assert_eq!(cursor.into_inner(), [0, 0, 0, b'x']);
    /// ```
    #[inline]
    pub fn with_write_limit(inner: T, limit: u64) -> Self {
        Self {
            inner,
            pos: 0,
            write_limit: limit,
        }
    }

    /// Returns the maximum write end position, or [`u64::MAX`] by default.
    #[inline]
    pub fn write_limit(&self) -> u64 {
        self.write_limit
    }

    /// Consumes this cursor, returning the underlying value.
    #[inline]
    pub fn into_inner(self) -> T {
        self.inner
    }

    /// Gets a reference to the underlying value in this cursor.
    #[inline]
    pub fn get_ref(&self) -> &T {
        &self.inner
    }

    /// Gets a mutable reference to the underlying value in this cursor.
    ///
    /// Care should be taken to avoid modifying the internal I/O state of the
    /// underlying value as it may corrupt this cursor's position.
    #[inline]
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.inner
    }

    /// Returns the current position of this cursor.
    #[inline]
    pub fn position(&self) -> u64 {
        self.pos
    }

    /// Sets the position of this cursor.
    #[inline]
    pub fn set_position(&mut self, pos: u64) {
        self.pos = pos;
    }

    /// Checks if the underlying `VecDeque` is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.inner.as_deque_ref().is_empty()
    }
}

#[inline]
fn remaining_slices(pos: u64, inner: &VecDeque<u8>) -> (&[u8], &[u8]) {
    let Ok(pos_idx) = usize::try_from(pos) else {
        return (&[], &[]);
    };
    if pos_idx >= inner.len() {
        return (&[], &[]);
    }
    let (s1, s2) = inner.as_slices();
    if pos_idx < s1.len() {
        (&s1[pos_idx..], s2)
    } else {
        (&s2[pos_idx - s1.len()..], &[])
    }
}

#[inline]
fn cursor_read(pos: &mut u64, inner: &VecDeque<u8>, buf: &mut [u8]) -> IoResult<usize> {
    let (first, second) = remaining_slices(*pos, inner);
    if first.is_empty() || buf.is_empty() {
        return Ok(0);
    }
    let n1 = cmp::min(buf.len(), first.len());
    buf[..n1].copy_from_slice(&first[..n1]);
    let mut written = n1;
    if written < buf.len() && !second.is_empty() {
        let n2 = cmp::min(buf.len() - written, second.len());
        buf[written..written + n2].copy_from_slice(&second[..n2]);
        written += n2;
    }
    *pos = pos.saturating_add(written as u64);
    Ok(written)
}

fn cursor_read_to_end(pos: &mut u64, inner: &VecDeque<u8>, buf: &mut Vec<u8>) -> IoResult<usize> {
    let (first, second) = remaining_slices(*pos, inner);
    let remaining = first.len() + second.len();
    if remaining == 0 {
        return Ok(0);
    }
    buf.try_reserve(remaining)
        .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
    buf.extend_from_slice(first);
    buf.extend_from_slice(second);
    *pos = pos.saturating_add(remaining as u64);
    Ok(remaining)
}

#[inline]
fn valid_utf8(bytes: &[u8]) -> IoResult<&str> {
    core::str::from_utf8(bytes)
        .map_err(|_| static_io_err!(ErrorKind::InvalidData, "stream did not contain valid UTF-8"))
}

fn cursor_read_to_string(pos: &mut u64, inner: &VecDeque<u8>, buf: &mut String) -> IoResult<usize> {
    let (first, second) = remaining_slices(*pos, inner);
    let remaining = first.len() + second.len();
    if remaining == 0 {
        return Ok(0);
    }

    // A continuation byte at the start of the second slice belongs to a
    // character split across the wrap. Inspect at most three bytes per side
    // to isolate it, then validate each disjoint piece exactly once.
    let mut bridge = [0; 4];
    let (prefix, middle, suffix) = if let [0x80..=0xBF, ..] = second {
        let trailing = first
            .iter()
            .rev()
            .take(3)
            .position(|&byte| !matches!(byte, 0x80..=0xBF))
            .ok_or_else(|| {
                static_io_err!(ErrorKind::InvalidData, "stream did not contain valid UTF-8")
            })?;
        let (prefix, tail) = first.split_at(first.len() - trailing - 1);
        let leading = second
            .iter()
            .take(bridge.len() - tail.len())
            .take_while(|&&byte| matches!(byte, 0x80..=0xBF))
            .count();
        let (head, suffix) = second.split_at(leading);
        let len = tail.len() + head.len();
        bridge[..tail.len()].copy_from_slice(tail);
        bridge[tail.len()..len].copy_from_slice(head);
        (prefix, valid_utf8(&bridge[..len])?, suffix)
    } else {
        (first, "", second)
    };
    let prefix = valid_utf8(prefix)?;
    let suffix = valid_utf8(suffix)?;
    buf.try_reserve(remaining)
        .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
    buf.push_str(prefix);
    buf.push_str(middle);
    buf.push_str(suffix);
    *pos = pos.saturating_add(remaining as u64);
    Ok(remaining)
}

#[inline]
fn cursor_fill_buf(pos: u64, inner: &VecDeque<u8>) -> IoResult<&[u8]> {
    Ok(remaining_slices(pos, inner).0)
}

impl<T: AsDequeRef<u8> + Debug> Debug for CursorDeque<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("CursorDeque")
            .field("inner", &self.inner)
            .field("pos", &self.pos)
            .field("write_limit", &self.write_limit)
            .finish()
    }
}

impl<T: AsDequeRef<u8>> traits::Seek for CursorDeque<T> {
    #[inline]
    fn seek(&mut self, style: traits::SeekFrom) -> IoResult<u64> {
        checked_seek_pos(&mut self.pos, self.inner.as_deque_ref().len() as u64, style)
    }

    #[inline]
    fn stream_position(&mut self) -> IoResult<u64> {
        Ok(self.pos)
    }
}

impl<T: AsDequeRef<u8>> traits::Read for CursorDeque<T> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        cursor_read(&mut self.pos, self.inner.as_deque_ref(), buf)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        cursor_read_to_end(&mut self.pos, self.inner.as_deque_ref(), buf)
    }

    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        cursor_read_to_string(&mut self.pos, self.inner.as_deque_ref(), buf)
    }
}

impl<T: AsDequeRef<u8>> traits::BufRead for CursorDeque<T> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        cursor_fill_buf(self.pos, self.inner.as_deque_ref())
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        self.pos = self.pos.saturating_add(amt as u64);
    }
}

#[inline]
fn validate_write_bounds(pos: u64, len: usize, limit: u64) -> IoResult<(usize, u64, usize)> {
    let len_u64 = u64::try_from(len).map_err(|_| IoError::from_kind(ErrorKind::InvalidInput))?;
    let end = pos
        .checked_add(len_u64)
        .ok_or_else(|| IoError::from_kind(ErrorKind::InvalidInput))?;
    if end > limit {
        return Err(IoError::from_kind(ErrorKind::FileTooLarge));
    }
    let end_idx = usize::try_from(end).map_err(|_| IoError::from_kind(ErrorKind::InvalidInput))?;
    if isize::try_from(end_idx).is_err() {
        return Err(IoError::from_kind(ErrorKind::OutOfMemory));
    }
    Ok((end_idx - len, end, end_idx))
}

fn reserve_and_zero_pad(inner: &mut VecDeque<u8>, pos_idx: usize, end_idx: usize) -> IoResult<()> {
    let additional = end_idx.saturating_sub(inner.len());
    if additional > 0 {
        inner
            .try_reserve(additional)
            .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
    }
    if pos_idx > inner.len() {
        inner.resize(pos_idx, 0);
    }
    Ok(())
}

fn write_reserved_slice(inner: &mut VecDeque<u8>, pos_idx: usize, buf: &[u8]) {
    let overwrite = cmp::min(buf.len(), inner.len() - pos_idx);
    if overwrite > 0 {
        let (s1, s2) = inner.as_mut_slices();
        let mut written = 0;
        if pos_idx < s1.len() {
            let to_write = cmp::min(overwrite, s1.len() - pos_idx);
            s1[pos_idx..pos_idx + to_write].copy_from_slice(&buf[..to_write]);
            written += to_write;
        }
        if written < overwrite {
            let to_write = overwrite - written;
            let s2_pos = pos_idx.saturating_sub(s1.len());
            s2[s2_pos..s2_pos + to_write].copy_from_slice(&buf[written..written + to_write]);
        }
    }
    if overwrite < buf.len() {
        inner.extend(&buf[overwrite..]);
    }
}

impl<T: AsDequeMut<u8>> traits::Write for CursorDeque<T> {
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let (pos_idx, end, end_idx) = validate_write_bounds(self.pos, buf.len(), self.write_limit)?;
        let inner = self.inner.as_deque_mut();
        reserve_and_zero_pad(inner, pos_idx, end_idx)?;
        write_reserved_slice(inner, pos_idx, buf);
        self.pos = end;
        Ok(buf.len())
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

#[cfg(feature = "std")]
impl<T: AsDequeRef<u8>> io::Seek for CursorDeque<T> {
    #[inline]
    fn seek(&mut self, style: io::SeekFrom) -> io::Result<u64> {
        traits::Seek::seek(self, style.into()).map_err(io::Error::from)
    }

    #[inline]
    fn stream_position(&mut self) -> io::Result<u64> {
        Ok(self.pos)
    }
}

#[cfg(feature = "std")]
impl<T: AsDequeRef<u8>> io::Read for CursorDeque<T> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        cursor_read(&mut self.pos, self.inner.as_deque_ref(), buf).map_err(io::Error::from)
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        let inner = self.inner.as_deque_ref();
        let mut total = 0usize;
        for buf in bufs {
            let n = cursor_read(&mut self.pos, inner, buf).map_err(io::Error::from)?;
            total += n;
            if n < buf.len() {
                break;
            }
        }
        Ok(total)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> io::Result<usize> {
        cursor_read_to_end(&mut self.pos, self.inner.as_deque_ref(), buf).map_err(io::Error::from)
    }

    fn read_to_string(&mut self, buf: &mut String) -> io::Result<usize> {
        cursor_read_to_string(&mut self.pos, self.inner.as_deque_ref(), buf)
            .map_err(io::Error::from)
    }
}

#[cfg(feature = "std")]
impl<T: AsDequeRef<u8>> io::BufRead for CursorDeque<T> {
    #[inline]
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        cursor_fill_buf(self.pos, self.inner.as_deque_ref()).map_err(io::Error::from)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        self.pos = self.pos.saturating_add(amt as u64);
    }
}

#[cfg(feature = "std")]
impl<T: AsDequeMut<u8>> io::Write for CursorDeque<T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        traits::Write::write(self, buf).map_err(io::Error::from)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
        let mut total_len = 0usize;
        for slice in bufs {
            total_len = total_len
                .checked_add(slice.len())
                .ok_or(io::ErrorKind::InvalidInput)?;
        }
        if total_len == 0 {
            return Ok(0);
        }
        let (pos_idx, end, end_idx) = validate_write_bounds(self.pos, total_len, self.write_limit)
            .map_err(io::Error::from)?;
        let inner = self.inner.as_deque_mut();
        reserve_and_zero_pad(inner, pos_idx, end_idx).map_err(io::Error::from)?;
        let mut cur_pos = pos_idx;
        for slice in bufs {
            if !slice.is_empty() {
                write_reserved_slice(inner, cur_pos, slice);
                cur_pos += slice.len();
            }
        }
        self.pos = end;
        Ok(total_len)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(all(test, feature = "std"))]
mod test {
    use std::io::{BufRead as _, Read as _, Seek as _, SeekFrom, Write as _};
    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;

    #[test]
    fn test_cursor_deque_smart_pointers() {
        use std::borrow::Cow;
        use std::cell::RefCell;
        use std::sync::{Mutex, RwLock};

        let vd = VecDeque::from(vec![1, 2, 3]);
        let rc = Rc::new(vd.clone());
        let arc = Arc::new(vd.clone());
        let refcell = RefCell::new(vd.clone());
        let mutex = Mutex::new(vd.clone());
        let rwlock = RwLock::new(vd.clone());
        let cow = Cow::Borrowed(&vd);

        let mut rc_cursor = CursorDeque::new(rc);
        let mut buf = [0u8; 3];
        rc_cursor.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [1, 2, 3]);

        let mut arc_cursor = CursorDeque::new(arc);
        arc_cursor.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [1, 2, 3]);

        let mut cow_cursor = CursorDeque::new(cow);
        cow_cursor.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [1, 2, 3]);

        {
            let mut ref_cursor = CursorDeque::new(refcell.borrow());
            ref_cursor.read_exact(&mut buf).unwrap();
            assert_eq!(buf, [1, 2, 3]);
        }

        {
            let mut ref_mut_cursor = CursorDeque::new(refcell.borrow_mut());
            ref_mut_cursor.write_all(&[4, 5, 6]).unwrap();
        }
        assert_eq!(Vec::from(refcell.borrow().clone()), vec![4, 5, 6]);

        {
            let mut mutex_cursor = CursorDeque::new(mutex.lock().unwrap());
            mutex_cursor.write_all(&[4, 5, 6]).unwrap();
            mutex_cursor.set_position(0);
            mutex_cursor.read_exact(&mut buf).unwrap();
            assert_eq!(buf, [4, 5, 6]);
        }

        {
            let mut rw_read_cursor = CursorDeque::new(rwlock.read().unwrap());
            rw_read_cursor.read_exact(&mut buf).unwrap();
            assert_eq!(buf, [1, 2, 3]);
        }

        {
            let mut rw_write_cursor = CursorDeque::new(rwlock.write().unwrap());
            rw_write_cursor.write_all(&[7, 8, 9]).unwrap();
        }
        assert_eq!(Vec::from(rwlock.read().unwrap().clone()), vec![7, 8, 9]);
    }

    #[test]
    fn test_cursor_deque_comprehensive() {
        use std::cell::RefCell;
        use std::sync::Mutex;

        // Test Rc/Arc with writing
        let rc = Rc::new(VecDeque::from(vec![1u8, 2, 3]));
        let mut cursor = CursorDeque::new(rc.clone());
        cursor.write_all(&[4, 5, 6]).unwrap();
        // Since we had another clone (rc), make_mut should have cloned the data
        assert_eq!(Vec::from((*rc).clone()), vec![1, 2, 3]);
        assert_eq!(Vec::from((*cursor.into_inner()).clone()), vec![4, 5, 6]);

        let arc = Arc::new(VecDeque::from(vec![1u8, 2, 3]));
        let mut cursor = CursorDeque::new(arc);
        cursor.write_all(&[7, 8, 9]).unwrap();
        assert_eq!(Vec::from((*cursor.into_inner()).clone()), vec![7, 8, 9]);

        // Test nested references
        let vd = VecDeque::from(vec![1u8, 2, 3]);
        let rc = Rc::new(vd);
        {
            let mut cursor = CursorDeque::new(&rc);
            let mut buf = [0u8; 3];
            cursor.read_exact(&mut buf).unwrap();
            assert_eq!(buf, [1, 2, 3]);
        }

        // Test Arc<Mutex<VecDeque>>
        let mutex = Arc::new(Mutex::new(VecDeque::from(vec![1u8, 2, 3])));
        {
            let mut cursor = CursorDeque::new(mutex.lock().unwrap());
            cursor.write_all(&[10, 11, 12]).unwrap();
        }
        assert_eq!(Vec::from(mutex.lock().unwrap().clone()), vec![10, 11, 12]);

        // Test RefCell
        let refcell = RefCell::new(VecDeque::from(vec![1u8, 2, 3]));
        {
            let mut cursor = CursorDeque::new(refcell.borrow_mut());
            cursor.write_all(&[13, 14, 15]).unwrap();
        }
        assert_eq!(Vec::from(refcell.borrow().clone()), vec![13, 14, 15]);
    }

    #[test]
    fn test_cursor_deque_read() {
        let mut vd = VecDeque::<u8>::new();
        vd.push_back(1);
        vd.push_back(2);
        vd.push_back(3);
        let mut cursor = CursorDeque::new(vd);

        let mut buf = [0u8; 2];
        assert_eq!(cursor.read(&mut buf).unwrap(), 2);
        assert_eq!(buf, [1, 2]);
        assert_eq!(cursor.position(), 2);

        assert_eq!(cursor.read(&mut buf).unwrap(), 1);
        assert_eq!(buf[0], 3);
        assert_eq!(cursor.position(), 3);

        assert_eq!(cursor.read(&mut buf).unwrap(), 0);
    }

    #[test]
    fn test_cursor_deque_write() {
        let mut vd = VecDeque::<u8>::new();
        let mut cursor = CursorDeque::new(&mut vd);

        assert_eq!(cursor.write(&[1, 2]).unwrap(), 2);
        assert_eq!(cursor.position(), 2);
        assert_eq!(
            *cursor.get_ref(),
            &vec![1, 2].into_iter().collect::<VecDeque<u8>>()
        );

        cursor.set_position(1);
        assert_eq!(cursor.write(&[3, 4]).unwrap(), 2);
        assert_eq!(cursor.position(), 3);
        assert_eq!(
            *cursor.get_ref(),
            &vec![1, 3, 4].into_iter().collect::<VecDeque<u8>>()
        );

        cursor.set_position(5);
        assert_eq!(cursor.write(&[5]).unwrap(), 1);
        assert_eq!(
            *cursor.get_ref(),
            &vec![1, 3, 4, 0, 0, 5].into_iter().collect::<VecDeque<u8>>()
        );
    }

    #[test]
    fn test_cursor_deque_seek() {
        let mut vd = VecDeque::<u8>::new();
        vd.extend(vec![1, 2, 3, 4, 5]);
        let mut cursor = CursorDeque::new(vd);

        assert_eq!(cursor.seek(SeekFrom::Start(2)).unwrap(), 2);
        let mut buf = [0u8; 1];
        cursor.read_exact(&mut buf).unwrap();
        assert_eq!(buf[0], 3);

        assert_eq!(cursor.seek(SeekFrom::Current(1)).unwrap(), 4);
        cursor.read_exact(&mut buf).unwrap();
        assert_eq!(buf[0], 5);

        assert_eq!(cursor.seek(SeekFrom::End(-2)).unwrap(), 3);
        cursor.read_exact(&mut buf).unwrap();
        assert_eq!(buf[0], 4);
    }

    #[test]
    fn test_cursor_deque_fragmented() {
        let mut vd = VecDeque::with_capacity(8);
        // Fill and pop to move start index
        for i in 0..6 {
            vd.push_back(i);
        }
        for _ in 0..4 {
            vd.pop_front();
        }
        // Now vd has [4, 5] at the end of the internal buffer.
        // Pushing more will cause wrap-around.
        for i in 6..12 {
            vd.push_back(i);
        }
        // vd content: [4, 5, 6, 7, 8, 9, 10, 11]
        // Internal structure should be two slices.
        let (s1_len, s2_len) = {
            let (s1, s2) = vd.as_slices();
            assert!(!s1.is_empty());
            assert!(!s2.is_empty());
            (s1.len(), s2.len())
        };

        let mut cursor = CursorDeque::new(vd);

        // Test reading across fragmentation boundary
        let mut buf = [0u8; 8];
        assert_eq!(cursor.read(&mut buf).unwrap(), 8);
        assert_eq!(buf, [4, 5, 6, 7, 8, 9, 10, 11]);

        // Test BufRead (fill_buf)
        cursor.set_position(0);
        let filled = cursor.fill_buf().unwrap();
        // fill_buf should return only the first slice if we are in it
        assert_eq!(filled.len(), s1_len);
        assert_eq!(filled, &[4, 5, 6, 7, 8, 9, 10, 11][..s1_len]);
        cursor.consume(s1_len);
        assert_eq!(cursor.position(), s1_len as u64);

        let filled2 = cursor.fill_buf().unwrap();
        assert_eq!(filled2.len(), s2_len);
        assert_eq!(filled2, &[4, 5, 6, 7, 8, 9, 10, 11][s1_len..]);
        cursor.consume(s2_len);
        assert_eq!(cursor.position(), 8);

        // Test writing across fragmentation boundary
        let mut vd = VecDeque::with_capacity(8);
        for i in 0..6 {
            vd.push_back(i);
        }
        for _ in 0..4 {
            vd.pop_front();
        }
        // vd: [4, 5]
        let mut cursor = CursorDeque::new(vd);
        // Write 4 bytes, should wrap around
        cursor.write_all(&[20, 21, 22, 23]).unwrap();
        // Result should be [20, 21, 22, 23] replacing [4, 5] and extending
        assert_eq!(cursor.position(), 4);
        let inner = cursor.into_inner();
        assert_eq!(
            inner,
            vec![20, 21, 22, 23].into_iter().collect::<VecDeque<u8>>()
        );

        // Verify it's still fragmented if it didn't reallocate
        let (_s1, _s2) = inner.as_slices();
        // Depending on VecDeque implementation, it might have reallocated or
        // not. But our code should handle it either way.
        // Let's check reading again with this inner
        let mut cursor = CursorDeque::new(inner);
        let mut buf = [0u8; 4];
        cursor.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [20, 21, 22, 23]);
    }

    fn make_fragmented_deque(data: &[u8], split_at: usize) -> VecDeque<u8> {
        let cap = (data.len() + 4).next_power_of_two();
        let mut vd = VecDeque::with_capacity(cap);
        let pad = cap - split_at;
        for _ in 0..pad {
            vd.push_back(0);
        }
        for _ in 0..pad {
            vd.pop_front();
        }
        for &b in data {
            vd.push_back(b);
        }
        let (s1, s2) = vd.as_slices();
        assert_eq!(s1.len(), split_at);
        assert_eq!(s2.len(), data.len() - split_at);
        vd
    }

    #[test]
    fn test_cursor_deque_write_overflow_oom_empty_and_cow() {
        use std::borrow::Cow;

        // Empty writes past EOF must not allocate or resize.
        let mut cursor = CursorDeque::new(VecDeque::<u8>::new());
        cursor.set_position(10_000);
        assert_eq!(cursor.write(&[]).unwrap(), 0);
        assert!(cursor.is_empty());
        assert_eq!(cursor.get_ref().capacity(), 0);
        assert_eq!(cursor.position(), 10_000);
        assert_eq!(cursor.write_vectored(&[IoSlice::new(&[])]).unwrap(), 0);
        assert!(cursor.is_empty());

        // Empty write at u64::MAX succeeds without overflow.
        cursor.set_position(u64::MAX);
        assert_eq!(cursor.write(&[]).unwrap(), 0);
        assert_eq!(
            cursor.write(b"a").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(cursor.is_empty());

        // Near u64::MAX non-empty write fails gracefully without panic or OOM
        // abort.
        cursor.set_position(u64::MAX - 10);
        let kind = cursor.write(b"a").unwrap_err().kind();
        assert!(matches!(
            kind,
            io::ErrorKind::OutOfMemory | io::ErrorKind::InvalidInput
        ));
        assert!(cursor.is_empty());
        assert_eq!(cursor.position(), u64::MAX - 10);

        let kind = cursor
            .write_vectored(&[IoSlice::new(b"a"), IoSlice::new(b"b")])
            .unwrap_err()
            .kind();
        assert!(matches!(
            kind,
            io::ErrorKind::OutOfMemory | io::ErrorKind::InvalidInput
        ));
        assert!(cursor.is_empty());

        // Copy-on-Write containers must not clone on empty or invalid writes.
        let shared = Rc::new(VecDeque::from([1u8, 2, 3]));
        let mut rc_cursor = CursorDeque::new(Rc::clone(&shared));
        assert_eq!(rc_cursor.write(&[]).unwrap(), 0);
        assert!(Rc::ptr_eq(&shared, rc_cursor.get_ref()));
        assert_eq!(rc_cursor.write_vectored(&[IoSlice::new(&[])]).unwrap(), 0);
        assert!(Rc::ptr_eq(&shared, rc_cursor.get_ref()));
        rc_cursor.set_position(u64::MAX);
        assert_eq!(
            rc_cursor.write(b"x").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(Rc::ptr_eq(&shared, rc_cursor.get_ref()));
        rc_cursor.set_position(u64::MAX - 10);
        assert!(rc_cursor.write(b"x").is_err());
        assert!(Rc::ptr_eq(&shared, rc_cursor.get_ref()));

        let backing = VecDeque::from([1u8, 2, 3]);
        let mut cow_cursor = CursorDeque::new(Cow::Borrowed(&backing));
        assert_eq!(cow_cursor.write(&[]).unwrap(), 0);
        assert!(matches!(cow_cursor.get_ref(), Cow::Borrowed(_)));
        cow_cursor.set_position(u64::MAX);
        assert!(cow_cursor.write(b"x").is_err());
        assert!(matches!(cow_cursor.get_ref(), Cow::Borrowed(_)));
    }

    #[test]
    fn reserve_and_capacity_failures_return_plain_oom_errors() {
        // Force capacity overflow without asking the allocator for memory.
        let mut deque = VecDeque::from([1, 2]);
        let err = reserve_and_zero_pad(&mut deque, 3, usize::MAX).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::OutOfMemory);
        assert!(err.get_ref().is_none());
        assert_eq!(deque, [1, 2]);

        let mut cursor = CursorDeque::new(deque);
        cursor.set_position(isize::MAX as u64);
        let err = cursor.write(b"x").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::OutOfMemory);
        assert!(err.get_ref().is_none());
        assert_eq!(cursor.position(), isize::MAX as u64);
        assert_eq!(cursor.into_inner(), [1, 2]);
    }

    #[test]
    fn write_limit_is_checked_before_cloning_padding_or_mutating() {
        let default = CursorDeque::<VecDeque<u8>>::default();
        assert_eq!(default.write_limit(), u64::MAX);
        assert_eq!(default, CursorDeque::new(VecDeque::new()));

        let shared = Rc::new(VecDeque::from([1, 2]));
        let mut cursor = CursorDeque::with_write_limit(Rc::clone(&shared), 5);
        assert_eq!(cursor.write_limit(), 5);
        cursor.seek(SeekFrom::Start(12)).unwrap();
        assert_eq!(cursor.write(&[]).unwrap(), 0);
        assert_eq!(cursor.write_vectored(&[IoSlice::new(&[])]).unwrap(), 0);
        assert_eq!(
            cursor.write(b"x").unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
        assert_eq!(cursor.position(), 12);
        assert!(Rc::ptr_eq(&shared, cursor.get_ref()));

        cursor.set_position(3);
        let slices = [IoSlice::new(b"ab"), IoSlice::new(b"c")];
        let err = cursor.write_vectored(&slices).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::FileTooLarge);
        assert_eq!(cursor.position(), 3);
        assert!(Rc::ptr_eq(&shared, cursor.get_ref()));
        assert_eq!(cursor.write_vectored(&slices[..1]).unwrap(), 2);
        assert_eq!(cursor.position(), 5);
        assert_eq!(**cursor.get_ref(), [1, 2, 0, b'a', b'b']);
        assert_eq!(*shared, [1, 2]);

        let mut read_only = CursorDeque::with_write_limit(shared, 0);
        assert_eq!(
            read_only.write(b"x").unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
        assert_eq!(read_only.fill_buf().unwrap(), [1, 2]);
    }

    #[test]
    fn test_cursor_deque_consume_saturates() {
        let mut cursor = CursorDeque::new(VecDeque::from([1u8, 2, 3]));
        cursor.set_position(u64::MAX - 2);
        cursor.consume(10);
        assert_eq!(cursor.position(), u64::MAX);
        cursor.consume(usize::MAX);
        assert_eq!(cursor.position(), u64::MAX);
        assert_eq!(cursor.fill_buf().unwrap(), b"");
        assert_eq!(cursor.read(&mut [0u8; 4]).unwrap(), 0);
    }

    #[test]
    fn test_cursor_deque_bulk_vectored_and_utf8_bridge() {
        // stream_position + read_to_end + read_vectored across wrap boundary.
        let vd = make_fragmented_deque(b"abcdefghij", 4);
        let mut cursor = CursorDeque::new(vd);
        cursor.set_position(2);
        assert_eq!(cursor.stream_position().unwrap(), 2);

        let mut p1 = [0u8; 3];
        let mut p2 = [0u8; 2];
        let n = cursor
            .read_vectored(&mut [
                IoSliceMut::new(&mut []),
                IoSliceMut::new(&mut p1),
                IoSliceMut::new(&mut p2),
            ])
            .unwrap();
        assert_eq!(n, 5);
        assert_eq!(&p1, b"cde");
        assert_eq!(&p2, b"fg");
        assert_eq!(cursor.stream_position().unwrap(), 7);

        let mut tail = Vec::new();
        assert_eq!(cursor.read_to_end(&mut tail).unwrap(), 3);
        assert_eq!(&tail, b"hij");
        assert_eq!(cursor.read_to_end(&mut tail).unwrap(), 0);

        // write_vectored overwriting across s1/s2 and extending.
        let vd = make_fragmented_deque(b"01234567", 3);
        let mut cursor = CursorDeque::new(vd);
        cursor.set_position(2);
        let written = cursor
            .write_vectored(&[
                IoSlice::new(b""),
                IoSlice::new(b"AB"),
                IoSlice::new(b"CDEFGH"),
            ])
            .unwrap();
        assert_eq!(written, 8);
        assert_eq!(cursor.position(), 10);
        let result: Vec<u8> = cursor.into_inner().into_iter().collect();
        assert_eq!(&result, b"01ABCDEFGH");

        // read_to_string across every possible split point of 2-, 3-, and
        // 4-byte UTF-8 chars.
        let text = "aé€🦀z";
        let bytes = text.as_bytes();
        for split_at in 1..bytes.len() {
            let vd = make_fragmented_deque(bytes, split_at);
            let mut cursor = CursorDeque::new(vd);
            let mut out = String::from("pre:");
            let n = cursor.read_to_string(&mut out).unwrap();
            assert_eq!(n, bytes.len());
            assert_eq!(out, format!("pre:{text}"));
            assert_eq!(cursor.position(), bytes.len() as u64);
        }
    }

    #[test]
    fn invalid_utf8_preserves_destination_and_nonzero_position_at_every_split() {
        for bad in [
            &b"_a\xF0\x9F\xFFz"[..],
            b"_a\x80z",
            b"_a\xC2",
            b"_a\xE0\x80\x80z",
            b"_a\xED\xA0\x80z",
            b"_a\xF4\x90\x80\x80z",
            b"_a\xF0\x9F\xA6\x80\x80z",
            b"_\x80\x80\x80\x80",
        ] {
            for split_at in 1..=bad.len() {
                let vd = make_fragmented_deque(bad, split_at);
                let mut cursor = CursorDeque::new(vd);
                cursor.set_position(1);
                let mut out = String::from("keep");
                let err = cursor.read_to_string(&mut out).unwrap_err();
                assert_eq!(err.kind(), io::ErrorKind::InvalidData);
                assert_eq!(out, "keep");
                assert_eq!(cursor.position(), 1);
                let mut raw = Vec::new();
                cursor.read_to_end(&mut raw).unwrap();
                assert_eq!(raw, &bad[1..]);
            }
        }
    }
}
