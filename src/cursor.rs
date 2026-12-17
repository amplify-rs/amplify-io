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
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::cmp;
#[cfg(feature = "std")]
use std::io;

use crate::error::static_io_err;
use crate::traits::checked_seek_pos;
use crate::{ErrorKind, IoError, IoResult, traits};

/// In-memory seekable cursor over a contiguous byte buffer usable in `core`,
/// `alloc`, and `std` environments.
///
/// `Cursor` wraps any contiguous byte buffer `T` (such as `&[u8]`, `&mut [u8]`,
/// `[u8; N]`, `Vec<u8>`, or `Confined<Vec<u8>, MIN, MAX>`) to provide
/// [`traits::Read`], [`traits::BufRead`], [`traits::Seek`], and
/// [`traits::Write`] implementations, plus [`Self::is_eof`] and
/// [`Self::remaining_slice`] for trailing-byte checks.
///
/// Seeking beyond the end is permitted. For growable `Vec<u8>` buffers, the
/// next non-empty write zero-pads the gap using fallible reservation; use
/// [`Self::with_write_limit`] when seek positions originate from untrusted
/// input.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cursor<T> {
    inner: T,
    pos: u64,
    write_limit: u64,
}

impl<T: Default> Default for Cursor<T> {
    #[inline]
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> Cursor<T> {
    /// Creates a new cursor wrapping `inner` at position `0` with no write
    /// limit.
    #[inline]
    pub const fn new(inner: T) -> Self {
        Self::with_write_limit(inner, u64::MAX)
    }

    /// Creates a cursor that permits writes ending at or before `limit`.
    ///
    /// A non-empty write that would end past `limit` fails with
    /// [`ErrorKind::FileTooLarge`] before allocating, zero-padding, or mutating
    /// the underlying buffer.
    #[inline]
    pub const fn with_write_limit(inner: T, limit: u64) -> Self {
        Self {
            inner,
            pos: 0,
            write_limit: limit,
        }
    }

    /// Returns the maximum write end position, or [`u64::MAX`] by default.
    #[inline]
    pub const fn write_limit(&self) -> u64 {
        self.write_limit
    }

    /// Consumes this cursor, returning the underlying value.
    #[inline]
    pub fn into_inner(self) -> T {
        self.inner
    }

    /// Returns a shared reference to the underlying value in this cursor.
    #[inline]
    pub const fn get_ref(&self) -> &T {
        &self.inner
    }

    /// Returns a mutable reference to the underlying value in this cursor.
    #[inline]
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.inner
    }

    /// Returns the current byte position of this cursor.
    #[inline]
    pub const fn position(&self) -> u64 {
        self.pos
    }

    /// Sets the current byte position of this cursor.
    #[inline]
    pub fn set_position(&mut self, pos: u64) {
        self.pos = pos;
    }
}

impl<T: AsRef<[u8]>> Cursor<T> {
    /// Returns `true` if the underlying byte slice has zero length.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.inner.as_ref().is_empty()
    }

    /// Returns `true` if the cursor position is at or beyond the end of the
    /// underlying byte slice.
    #[inline]
    pub fn is_eof(&self) -> bool {
        let len = self.inner.as_ref().len();
        match usize::try_from(self.pos) {
            Ok(pos) => pos >= len,
            Err(_) => true,
        }
    }

    /// Returns the unread suffix of the underlying byte slice starting at the
    /// current position (or `&[]` if positioned at or past EOF).
    #[inline]
    pub fn remaining_slice(&self) -> &[u8] {
        let slice = self.inner.as_ref();
        match usize::try_from(self.pos) {
            Ok(pos) if pos < slice.len() => &slice[pos..],
            _ => &[],
        }
    }
}

impl<T: AsRef<[u8]>> traits::Read for Cursor<T> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        let rem = self.remaining_slice();
        let n = cmp::min(buf.len(), rem.len());
        buf[..n].copy_from_slice(&rem[..n]);
        self.pos = self.pos.saturating_add(n as u64);
        Ok(n)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        let rem = self.remaining_slice();
        if buf.len() > rem.len() {
            self.pos = self.pos.saturating_add(rem.len() as u64);
            return Err(static_io_err!(
                ErrorKind::UnexpectedEof,
                "failed to fill whole buffer"
            ));
        }
        buf.copy_from_slice(&rem[..buf.len()]);
        self.pos = self.pos.saturating_add(buf.len() as u64);
        Ok(())
    }

    #[cfg(feature = "alloc")]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        let rem = self.remaining_slice();
        let len = rem.len();
        if len > 0 {
            buf.try_reserve(len)
                .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
            buf.extend_from_slice(rem);
            self.pos = self.pos.saturating_add(len as u64);
        }
        Ok(len)
    }

    #[cfg(feature = "alloc")]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        let rem = self.remaining_slice();
        let len = rem.len();
        if len == 0 {
            return Ok(0);
        }
        let text = core::str::from_utf8(rem).map_err(|_| {
            static_io_err!(ErrorKind::InvalidData, "stream did not contain valid UTF-8")
        })?;
        buf.try_reserve(len)
            .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
        buf.push_str(text);
        self.pos = self.pos.saturating_add(len as u64);
        Ok(len)
    }
}

impl<T: AsRef<[u8]>> traits::BufRead for Cursor<T> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        Ok(self.remaining_slice())
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        self.pos = self.pos.saturating_add(amt as u64);
    }
}

impl<T: AsRef<[u8]>> traits::Seek for Cursor<T> {
    #[inline]
    fn seek(&mut self, style: traits::SeekFrom) -> IoResult<u64> {
        checked_seek_pos(&mut self.pos, self.inner.as_ref().len() as u64, style)
    }

    #[inline]
    fn stream_position(&mut self) -> IoResult<u64> {
        Ok(self.pos)
    }
}

fn slice_write(pos: &mut u64, write_limit: u64, dst: &mut [u8], buf: &[u8]) -> IoResult<usize> {
    if buf.is_empty() {
        return Ok(0);
    }
    let len_u64 =
        u64::try_from(buf.len()).map_err(|_| IoError::from_kind(ErrorKind::InvalidInput))?;
    let requested_end = pos
        .checked_add(len_u64)
        .ok_or_else(|| IoError::from_kind(ErrorKind::InvalidInput))?;
    if requested_end > write_limit {
        return Err(IoError::from_kind(ErrorKind::FileTooLarge));
    }
    let Ok(pos_idx) = usize::try_from(*pos) else {
        return Ok(0);
    };
    if pos_idx >= dst.len() {
        return Ok(0);
    }
    let amt = cmp::min(buf.len(), dst.len() - pos_idx);
    dst[pos_idx..pos_idx + amt].copy_from_slice(&buf[..amt]);
    *pos += amt as u64;
    Ok(amt)
}

#[cfg(feature = "alloc")]
fn vec_write(pos: &mut u64, write_limit: u64, dst: &mut Vec<u8>, buf: &[u8]) -> IoResult<usize> {
    if buf.is_empty() {
        return Ok(0);
    }
    let len_u64 =
        u64::try_from(buf.len()).map_err(|_| IoError::from_kind(ErrorKind::InvalidInput))?;
    let end = pos
        .checked_add(len_u64)
        .ok_or_else(|| IoError::from_kind(ErrorKind::InvalidInput))?;
    if end > write_limit {
        return Err(IoError::from_kind(ErrorKind::FileTooLarge));
    }
    let end_idx = usize::try_from(end).map_err(|_| IoError::from_kind(ErrorKind::InvalidInput))?;
    if isize::try_from(end_idx).is_err() {
        return Err(IoError::from_kind(ErrorKind::OutOfMemory));
    }
    let pos_idx = end_idx - buf.len();
    let additional = end_idx.saturating_sub(dst.len());
    if additional > 0 {
        dst.try_reserve(additional)
            .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
    }
    if pos_idx > dst.len() {
        dst.resize(pos_idx, 0);
    }
    let overwrite = cmp::min(buf.len(), dst.len() - pos_idx);
    if overwrite > 0 {
        dst[pos_idx..pos_idx + overwrite].copy_from_slice(&buf[..overwrite]);
    }
    if overwrite < buf.len() {
        dst.extend_from_slice(&buf[overwrite..]);
    }
    *pos = end;
    Ok(buf.len())
}

impl traits::Write for Cursor<&mut [u8]> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        slice_write(&mut self.pos, self.write_limit, self.inner, buf)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

impl<const N: usize> traits::Write for Cursor<[u8; N]> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        slice_write(&mut self.pos, self.write_limit, &mut self.inner, buf)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

#[cfg(feature = "alloc")]
impl traits::Write for Cursor<Box<[u8]>> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        slice_write(&mut self.pos, self.write_limit, &mut self.inner, buf)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

#[cfg(feature = "alloc")]
impl traits::Write for Cursor<Vec<u8>> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        vec_write(&mut self.pos, self.write_limit, &mut self.inner, buf)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

#[cfg(feature = "alloc")]
impl traits::Write for Cursor<&mut Vec<u8>> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        vec_write(&mut self.pos, self.write_limit, self.inner, buf)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

#[cfg(feature = "std")]
impl<T: AsRef<[u8]>> io::Read for Cursor<T> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        traits::Read::read(self, buf).map_err(io::Error::from)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        traits::Read::read_exact(self, buf).map_err(io::Error::from)
    }

    #[inline]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> io::Result<usize> {
        traits::Read::read_to_end(self, buf).map_err(io::Error::from)
    }

    #[inline]
    fn read_to_string(&mut self, buf: &mut String) -> io::Result<usize> {
        traits::Read::read_to_string(self, buf).map_err(io::Error::from)
    }
}

#[cfg(feature = "std")]
impl<T: AsRef<[u8]>> io::BufRead for Cursor<T> {
    #[inline]
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        traits::BufRead::fill_buf(self).map_err(io::Error::from)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        traits::BufRead::consume(self, amt);
    }
}

#[cfg(feature = "std")]
impl<T: AsRef<[u8]>> io::Seek for Cursor<T> {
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
impl io::Write for Cursor<&mut [u8]> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        traits::Write::write(self, buf).map_err(io::Error::from)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(feature = "std")]
impl<const N: usize> io::Write for Cursor<[u8; N]> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        traits::Write::write(self, buf).map_err(io::Error::from)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(feature = "std")]
impl io::Write for Cursor<Box<[u8]>> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        traits::Write::write(self, buf).map_err(io::Error::from)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(feature = "std")]
impl io::Write for Cursor<Vec<u8>> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        traits::Write::write(self, buf).map_err(io::Error::from)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(feature = "std")]
impl io::Write for Cursor<&mut Vec<u8>> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        traits::Write::write(self, buf).map_err(io::Error::from)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
