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

//! Byte-counting I/O adapters for read, write, and splittable bidirectional
//! streams.

#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
#[cfg(any(feature = "alloc", feature = "std"))]
use core::any;
use core::mem;
#[cfg(feature = "std")]
use std::io;
#[cfg(all(feature = "std", any(unix, target_os = "wasi")))]
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, RawFd};
#[cfg(all(feature = "std", windows))]
use std::os::windows::io::{AsRawSocket, AsSocket, BorrowedSocket, RawSocket};

use crate::error::static_io_err;
use crate::{ErrorKind, IoError, IoPair, IoResult, traits};
#[cfg(feature = "std")]
use crate::{JoinIoError, SplitIo, SplitIoError};

/// Zero-sized no-op I/O endpoint yielding immediate EOF on reads (like
/// `std::io::Empty`) and discarding all written bytes (like `std::io::Sink`).
///
/// Unlike `Empty` and `Sink`, `NullIo` is available in `core` and implements
/// [`PartialEq`], [`Eq`], [`PartialOrd`], [`Ord`], [`Hash`], [`traits::Read`],
/// [`traits::BufRead`], [`traits::Write`], [`traits::Seek`] (and `SplitIo`
/// under `std`), allowing it to serve as the zero-overhead default handle for
/// [`ReadCounter`], [`WriteCounter`], and [`IoCounter`].
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Default, Debug)]
pub struct NullIo;

impl traits::Read for NullIo {
    #[inline]
    fn read(&mut self, _buf: &mut [u8]) -> IoResult<usize> {
        Ok(0)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_to_end(&mut self, _buf: &mut Vec<u8>) -> IoResult<usize> {
        Ok(0)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_to_string(&mut self, _buf: &mut String) -> IoResult<usize> {
        Ok(0)
    }
}

impl traits::BufRead for NullIo {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        Ok(&[])
    }

    #[inline]
    fn consume(&mut self, _amt: usize) {}
}

impl traits::Write for NullIo {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        Ok(buf.len())
    }

    #[inline]
    fn write_all(&mut self, _buf: &[u8]) -> IoResult<()> {
        Ok(())
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

impl traits::Seek for NullIo {
    #[inline]
    fn seek(&mut self, pos: traits::SeekFrom) -> IoResult<u64> {
        let (traits::SeekFrom::Start(_)
        | traits::SeekFrom::End(0..)
        | traits::SeekFrom::Current(0..)) = pos
        else {
            return Err(static_io_err!(
                ErrorKind::InvalidInput,
                "invalid seek to a negative position"
            ));
        };
        Ok(0)
    }

    #[inline]
    fn stream_position(&mut self) -> IoResult<u64> {
        Ok(0)
    }
}

#[cfg(feature = "std")]
impl io::Read for NullIo {
    #[inline]
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Ok(0)
    }

    #[inline]
    fn read_vectored(&mut self, _bufs: &mut [io::IoSliceMut<'_>]) -> io::Result<usize> {
        Ok(0)
    }

    #[inline]
    fn read_to_end(&mut self, _buf: &mut Vec<u8>) -> io::Result<usize> {
        Ok(0)
    }

    #[inline]
    fn read_to_string(&mut self, _buf: &mut String) -> io::Result<usize> {
        Ok(0)
    }
}

#[cfg(feature = "std")]
impl io::BufRead for NullIo {
    #[inline]
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        Ok(&[])
    }

    #[inline]
    fn consume(&mut self, _amt: usize) {}
}

#[cfg(feature = "std")]
impl io::Write for NullIo {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }

    #[inline]
    fn write_vectored(&mut self, bufs: &[io::IoSlice<'_>]) -> io::Result<usize> {
        let total = bufs
            .iter()
            .fold(0usize, |acc, slice| acc.saturating_add(slice.len()));
        Ok(total)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(feature = "std")]
impl io::Seek for NullIo {
    #[inline]
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        let (io::SeekFrom::Start(_) | io::SeekFrom::End(0..) | io::SeekFrom::Current(0..)) = pos
        else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid seek to a negative position",
            ));
        };
        Ok(0)
    }

    #[inline]
    fn stream_position(&mut self) -> io::Result<u64> {
        Ok(0)
    }
}

#[cfg(feature = "std")]
impl SplitIo for NullIo {
    type Reader = NullIo;
    type Writer = NullIo;

    #[inline]
    fn split(self) -> Result<(Self::Reader, Self::Writer), SplitIoError<Self>> {
        Ok((NullIo, NullIo))
    }

    #[inline]
    fn try_join(
        _reader: Self::Reader,
        _writer: Self::Writer,
    ) -> Result<Self, JoinIoError<Self::Reader, Self::Writer>> {
        Ok(NullIo)
    }
}

/// Reader yielding an infinite stream of a single repeated byte, usable in
/// `core`, `alloc`, and `std` environments.
///
/// Like `std::io::Repeat`, unbounded `read_to_end` and `read_to_string` calls
/// fail immediately with [`ErrorKind::OutOfMemory`].
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct Repeat(u8);

impl Repeat {
    /// Returns the byte repeated by this reader.
    #[inline]
    pub const fn byte(&self) -> u8 {
        self.0
    }
}

/// Creates an instance of [`Repeat`] that infinitely yields `byte`.
#[inline]
pub const fn repeat(byte: u8) -> Repeat {
    Repeat(byte)
}

impl traits::Read for Repeat {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        buf.fill(self.0);
        Ok(buf.len())
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        buf.fill(self.0);
        Ok(())
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_to_end(&mut self, _buf: &mut Vec<u8>) -> IoResult<usize> {
        Err(IoError::from_kind(ErrorKind::OutOfMemory))
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_to_string(&mut self, _buf: &mut String) -> IoResult<usize> {
        Err(IoError::from_kind(ErrorKind::OutOfMemory))
    }
}

#[cfg(feature = "std")]
impl io::Read for Repeat {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        buf.fill(self.0);
        Ok(buf.len())
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        buf.fill(self.0);
        Ok(())
    }

    #[inline]
    fn read_vectored(&mut self, bufs: &mut [io::IoSliceMut<'_>]) -> io::Result<usize> {
        let mut total = 0usize;
        for buf in bufs {
            buf.fill(self.0);
            total = total.saturating_add(buf.len());
        }
        Ok(total)
    }

    #[inline]
    fn read_to_end(&mut self, _buf: &mut Vec<u8>) -> io::Result<usize> {
        Err(io::ErrorKind::OutOfMemory.into())
    }

    #[inline]
    fn read_to_string(&mut self, _buf: &mut String) -> io::Result<usize> {
        Err(io::ErrorKind::OutOfMemory.into())
    }
}

fn counted_io_read<R: traits::Read>(
    count: &mut u64,
    reader: &mut R,
    buf: &mut [u8],
) -> IoResult<usize> {
    if buf.is_empty() {
        let read = reader.read(buf)?;
        if read != 0 {
            return Err(static_io_err!(
                ErrorKind::InvalidData,
                "inner reader reported non-zero bytes read into an empty buffer"
            ));
        }
        return Ok(0);
    }
    let remaining = u64::MAX - *count;
    if remaining == 0 {
        return Err(IoError::from_kind(ErrorKind::OutOfMemory));
    }
    let allowed = match usize::try_from(remaining) {
        Ok(rem) => buf.len().min(rem),
        Err(_) => buf.len(),
    };
    let read = reader.read(&mut buf[..allowed])?;
    if read > allowed {
        return Err(static_io_err!(
            ErrorKind::InvalidData,
            "inner reader reported more bytes than requested buffer slice"
        ));
    }
    *count += read as u64;
    Ok(read)
}

fn counted_io_fill_buf<R: traits::BufRead>(count: u64, reader: &mut R) -> IoResult<&[u8]> {
    let remaining = u64::MAX - count;
    if remaining == 0 {
        return Err(IoError::from_kind(ErrorKind::OutOfMemory));
    }
    let buf = reader.fill_buf()?;
    let allowed = match usize::try_from(remaining) {
        Ok(rem) => buf.len().min(rem),
        Err(_) => buf.len(),
    };
    Ok(&buf[..allowed])
}

#[inline]
fn counted_io_consume<R: traits::BufRead>(count: &mut u64, reader: &mut R, amt: usize) {
    let remaining = u64::MAX - *count;
    let amt = match usize::try_from(remaining) {
        Ok(rem) => amt.min(rem),
        Err(_) => amt,
    };
    *count += amt as u64;
    reader.consume(amt);
}

fn counted_io_write<W: traits::Write>(
    count: &mut u64,
    writer: &mut W,
    buf: &[u8],
) -> IoResult<usize> {
    if buf.is_empty() {
        let written = writer.write(buf)?;
        if written != 0 {
            return Err(static_io_err!(
                ErrorKind::InvalidData,
                "inner writer reported non-zero bytes written from an empty buffer"
            ));
        }
        return Ok(0);
    }
    let remaining = u64::MAX - *count;
    if remaining == 0 {
        return Err(IoError::from_kind(ErrorKind::OutOfMemory));
    }
    let allowed = match usize::try_from(remaining) {
        Ok(rem) => buf.len().min(rem),
        Err(_) => buf.len(),
    };
    let written = writer.write(&buf[..allowed])?;
    if written > allowed {
        return Err(static_io_err!(
            ErrorKind::InvalidData,
            "inner writer reported more bytes than provided buffer slice"
        ));
    }
    *count += written as u64;
    Ok(written)
}

// Generic constructors accept non-'static readers, so they cannot use Any.
// Also reject a directly wrapped Repeat as a best-effort precaution. Type
// names are diagnostic and can collide. This check can only deny a bulk
// read, never grant access, downcast, or replace the explicit infinite flag.
#[cfg(any(feature = "alloc", feature = "std"))]
fn looks_like_repeat<R>() -> bool {
    let name = any::type_name::<R>();
    let is_core_repeat =
        name == any::type_name::<Repeat>() || name == any::type_name::<&mut Repeat>();
    #[cfg(feature = "std")]
    let is_std_repeat =
        name == any::type_name::<io::Repeat>() || name == any::type_name::<&mut io::Repeat>();
    #[cfg(not(feature = "std"))]
    let is_std_repeat = false;
    is_core_repeat || is_std_repeat
}

#[cfg(feature = "alloc")]
struct IoBulkRead<'a, R> {
    count: &'a mut u64,
    reader: &'a mut R,
}

#[cfg(feature = "alloc")]
impl<'a, R> IoBulkRead<'a, R> {
    fn new(count: &'a mut u64, reader: &'a mut R, infinite: bool) -> IoResult<Self> {
        if infinite || looks_like_repeat::<R>() {
            return Err(IoError::from_kind(ErrorKind::OutOfMemory));
        }
        Ok(Self { count, reader })
    }
}

#[cfg(feature = "alloc")]
impl<R: traits::Read> traits::Read for IoBulkRead<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        counted_io_read(self.count, self.reader, buf)
    }
}

#[cfg(feature = "std")]
fn counted_read<R: io::Read>(count: &mut u64, reader: &mut R, buf: &mut [u8]) -> io::Result<usize> {
    if buf.is_empty() {
        let read = reader.read(buf)?;
        if read != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "inner reader reported non-zero bytes read into an empty buffer",
            ));
        }
        return Ok(0);
    }
    let remaining = u64::MAX - *count;
    if remaining == 0 {
        return Err(io::ErrorKind::OutOfMemory.into());
    }
    let allowed = match usize::try_from(remaining) {
        Ok(rem) => buf.len().min(rem),
        Err(_) => buf.len(),
    };
    let read = reader.read(&mut buf[..allowed])?;
    if read > allowed {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "inner reader reported more bytes than requested buffer slice",
        ));
    }
    *count += read as u64;
    Ok(read)
}

// Bound the work per call when a scalar fallback consumes just one slice.
// Skip leading empty descriptors first so a batch never signals a false EOF.
#[cfg(feature = "std")]
const VECTORED_BATCH_SIZE: usize = 64;

#[cfg(feature = "std")]
fn vectored_batch<T>(
    bufs: &[T],
    len: impl Fn(&T) -> usize,
) -> (core::ops::Range<usize>, Option<usize>) {
    let start = bufs
        .iter()
        .position(|buf| len(buf) != 0)
        .unwrap_or(bufs.len());
    let end = start + (bufs.len() - start).min(VECTORED_BATCH_SIZE);
    let total = bufs[start..end]
        .iter()
        .map(len)
        .try_fold(0, usize::checked_add);
    (start..end, total)
}

#[cfg(feature = "std")]
fn counted_read_vectored<R: io::Read>(
    count: &mut u64,
    reader: &mut R,
    bufs: &mut [io::IoSliceMut<'_>],
) -> io::Result<usize> {
    let (batch, total) = vectored_batch(bufs, |s| s.len());
    let bufs = &mut bufs[batch];
    if let Some(total) = total
        && (total as u64) <= u64::MAX - *count
    {
        let read = reader.read_vectored(bufs)?;
        if read > total {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "inner reader reported more bytes than vectored buffer capacity",
            ));
        }
        *count += read as u64;
        return Ok(read);
    }
    // Only a nonempty batch can exceed either limit.
    counted_read(count, reader, &mut bufs[0])
}

#[cfg(feature = "std")]
fn counted_fill_buf<R: io::BufRead>(count: u64, reader: &mut R) -> io::Result<&[u8]> {
    let remaining = u64::MAX - count;
    if remaining == 0 {
        return Err(io::ErrorKind::OutOfMemory.into());
    }
    let buf = reader.fill_buf()?;
    let allowed = match usize::try_from(remaining) {
        Ok(rem) => buf.len().min(rem),
        Err(_) => buf.len(),
    };
    Ok(&buf[..allowed])
}

#[cfg(feature = "std")]
#[inline]
fn counted_consume<R: io::BufRead>(count: &mut u64, reader: &mut R, amt: usize) {
    let remaining = u64::MAX - *count;
    let amt = match usize::try_from(remaining) {
        Ok(rem) => amt.min(rem),
        Err(_) => amt,
    };
    *count += amt as u64;
    reader.consume(amt);
}

#[cfg(feature = "std")]
fn counted_write<W: io::Write>(count: &mut u64, writer: &mut W, buf: &[u8]) -> io::Result<usize> {
    if buf.is_empty() {
        let written = writer.write(buf)?;
        if written != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "inner writer reported non-zero bytes written from an empty buffer",
            ));
        }
        return Ok(0);
    }
    let remaining = u64::MAX - *count;
    if remaining == 0 {
        return Err(io::ErrorKind::OutOfMemory.into());
    }
    let allowed = match usize::try_from(remaining) {
        Ok(rem) => buf.len().min(rem),
        Err(_) => buf.len(),
    };
    let written = writer.write(&buf[..allowed])?;
    if written > allowed {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "inner writer reported more bytes than provided buffer slice",
        ));
    }
    *count += written as u64;
    Ok(written)
}

#[cfg(feature = "std")]
fn counted_write_vectored<W: io::Write>(
    count: &mut u64,
    writer: &mut W,
    bufs: &[io::IoSlice<'_>],
) -> io::Result<usize> {
    let (batch, total) = vectored_batch(bufs, |s| s.len());
    let bufs = &bufs[batch];
    if let Some(total) = total
        && (total as u64) <= u64::MAX - *count
    {
        let written = writer.write_vectored(bufs)?;
        if written > total {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "inner writer reported more bytes than vectored buffer length",
            ));
        }
        *count += written as u64;
        return Ok(written);
    }
    // Only a nonempty batch can exceed either limit.
    counted_write(count, writer, &bufs[0])
}

// Use the standard bulk-read loops over our checked scalar reads. Delegating
// directly to the inner reader would lose partial counts on error and could
// consume bytes beyond the counter's remaining range.
#[cfg(feature = "std")]
struct BulkRead<'a, R> {
    count: &'a mut u64,
    reader: &'a mut R,
}

#[cfg(feature = "std")]
impl<'a, R> BulkRead<'a, R> {
    fn new(count: &'a mut u64, reader: &'a mut R, infinite: bool) -> io::Result<Self> {
        if infinite || looks_like_repeat::<R>() {
            return Err(io::ErrorKind::OutOfMemory.into());
        }
        Ok(Self { count, reader })
    }
}

#[cfg(feature = "std")]
impl<R: io::Read> io::Read for BulkRead<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        counted_read(self.count, self.reader, buf)
    }
}

/// Counts the exact number of bytes read through [`traits::Read`] and
/// [`traits::BufRead`] (as well as `std::io::Read` and `std::io::BufRead` under
/// `std`).
///
/// Wraps any reader `R`, defaulting to [`NullIo`]. Short reads advance the
/// counter only by the number of bytes actually transferred, failed reads leave
/// the counter unchanged, and arithmetic overflow of [`u64`] is reported as
/// [`ErrorKind::OutOfMemory`] rather than panicking or wrapping.
///
/// [`Self::repeat`] and [`Self::zeros`] reject unbounded bulk reads. Generic
/// constructors also check for a directly wrapped [`Repeat`] (or
/// `std::io::Repeat`) by diagnostic type name as a best effort. Names can
/// collide and a reader behind another adapter may still be infinite. Use
/// [`traits::Read::take`] to limit bulk reads from arbitrary streams. Vectored
/// reads process up to 64 slices per call after skipping leading empty slices.
///
/// # Examples
///
/// ```
/// use amplify_io::traits::Read;
/// use amplify_io::{Cursor, ReadCounter};
///
/// let mut counter = ReadCounter::with(Cursor::new(b"amplify"));
/// let mut buf = [0u8; 4];
/// counter.read_exact(&mut buf).unwrap();
/// assert_eq!(&buf, b"ampl");
/// assert_eq!(counter.count(), 4);
/// # #[cfg(feature = "alloc")]
/// # {
/// let mut rest = amplify_io::alloc::vec::Vec::new();
/// counter.read_to_end(&mut rest).unwrap();
/// assert_eq!(counter.count(), 7);
/// # }
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct ReadCounter<R = NullIo> {
    count: u64,
    reader: R,
    infinite: bool,
}

impl ReadCounter<NullIo> {
    /// Creates an empty [`ReadCounter`] backed by [`NullIo`].
    #[inline]
    pub const fn new() -> Self {
        Self::with(NullIo)
    }
}

impl Default for ReadCounter<NullIo> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl ReadCounter<Repeat> {
    /// Creates a [`ReadCounter`] over an infinite stream of zero bytes
    /// with the same bulk-read protection as [`Self::repeat`].
    #[inline]
    pub const fn zeros() -> Self {
        Self::repeat(0)
    }

    /// Creates a [`ReadCounter`] over an infinite stream repeating `byte`.
    ///
    /// Like [`Repeat`], it rejects `read_to_end` and `read_to_string` with
    /// [`ErrorKind::OutOfMemory`] before reading. To read a finite prefix, wrap
    /// the counter with [`traits::Read::take`].
    ///
    /// ```
    /// use amplify_io::ReadCounter;
    /// use amplify_io::traits::Read;
    ///
    /// let mut reader = ReadCounter::repeat(b'x');
    /// let mut buf = [0u8; 3];
    /// reader.read_exact(&mut buf).unwrap();
    /// assert_eq!(&buf, b"xxx");
    /// assert_eq!(reader.count(), 3);
    /// ```
    #[inline]
    pub const fn repeat(byte: u8) -> Self {
        Self::repeat_with_count(byte, 0)
    }

    /// Creates a repeating reader with an initial count and the same
    /// bulk-read protection as [`Self::repeat`].
    #[inline]
    pub const fn repeat_with_count(byte: u8, count: u64) -> Self {
        Self {
            count,
            reader: Repeat(byte),
            infinite: true,
        }
    }
}

impl<R> ReadCounter<R> {
    /// Wraps `reader` with the byte counter initialized to `0`.
    ///
    /// Bulk reads use counted scalar reads. For [`Repeat`], prefer
    /// [`ReadCounter::repeat`] so unbounded bulk reads fail immediately.
    #[inline]
    pub const fn with(reader: R) -> Self {
        Self::with_count(reader, 0)
    }

    /// Wraps `reader` with the byte counter initialized to `count`.
    ///
    /// For [`Repeat`], use [`ReadCounter::repeat_with_count`] to retain
    /// protection against unbounded bulk reads.
    #[inline]
    pub const fn with_count(reader: R, count: u64) -> Self {
        Self {
            count,
            reader,
            infinite: false,
        }
    }

    /// Returns the number of bytes read through this counter so far.
    #[inline]
    pub const fn count(&self) -> u64 {
        self.count
    }

    /// Returns `true` if zero bytes have been read so far.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Resets the byte count to `0`, returning the previous count.
    #[inline]
    pub fn reset(&mut self) -> u64 {
        mem::replace(&mut self.count, 0)
    }

    /// Returns a shared reference to the underlying reader.
    ///
    /// Reads through a shared handle such as `&File` bypass this counter.
    #[inline]
    pub const fn as_reader(&self) -> &R {
        &self.reader
    }

    /// Returns a mutable reference to the underlying reader.
    ///
    /// Reading directly from the returned reference bypasses this counter.
    #[inline]
    pub fn as_reader_mut(&mut self) -> &mut R {
        &mut self.reader
    }

    /// Unwraps this counter, returning the underlying reader.
    #[inline]
    pub fn into_reader(self) -> R {
        self.reader
    }

    /// Consumes this counter, returning `(count, reader)`.
    #[inline]
    pub fn into_parts(self) -> (u64, R) {
        (self.count, self.reader)
    }
}

impl<R> From<R> for ReadCounter<R> {
    #[inline]
    fn from(reader: R) -> Self {
        Self::with(reader)
    }
}

impl<R> AsRef<R> for ReadCounter<R> {
    #[inline]
    fn as_ref(&self) -> &R {
        &self.reader
    }
}

impl<R: traits::Read> traits::Read for ReadCounter<R> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        counted_io_read(&mut self.count, &mut self.reader, buf)
    }

    #[cfg(feature = "alloc")]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        IoBulkRead::new(&mut self.count, &mut self.reader, self.infinite)?.read_to_end(buf)
    }

    #[cfg(feature = "alloc")]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        IoBulkRead::new(&mut self.count, &mut self.reader, self.infinite)?.read_to_string(buf)
    }
}

impl<R: traits::BufRead> traits::BufRead for ReadCounter<R> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        counted_io_fill_buf(self.count, &mut self.reader)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        counted_io_consume(&mut self.count, &mut self.reader, amt);
    }
}

#[cfg(feature = "std")]
impl<R: io::Read> io::Read for ReadCounter<R> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        counted_read(&mut self.count, &mut self.reader, buf)
    }

    #[inline]
    fn read_vectored(&mut self, bufs: &mut [io::IoSliceMut<'_>]) -> io::Result<usize> {
        counted_read_vectored(&mut self.count, &mut self.reader, bufs)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> io::Result<usize> {
        BulkRead::new(&mut self.count, &mut self.reader, self.infinite)?.read_to_end(buf)
    }

    fn read_to_string(&mut self, buf: &mut String) -> io::Result<usize> {
        BulkRead::new(&mut self.count, &mut self.reader, self.infinite)?.read_to_string(buf)
    }
}

#[cfg(feature = "std")]
impl<R: io::BufRead> io::BufRead for ReadCounter<R> {
    #[inline]
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        counted_fill_buf(self.count, &mut self.reader)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        counted_consume(&mut self.count, &mut self.reader, amt);
    }
}

#[cfg(all(feature = "std", any(unix, target_os = "wasi")))]
impl<R: AsFd> AsFd for ReadCounter<R> {
    #[inline]
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.reader.as_fd()
    }
}

#[cfg(all(feature = "std", any(unix, target_os = "wasi")))]
impl<R: AsRawFd> AsRawFd for ReadCounter<R> {
    #[inline]
    fn as_raw_fd(&self) -> RawFd {
        self.reader.as_raw_fd()
    }
}

#[cfg(all(feature = "std", windows))]
impl<R: AsSocket> AsSocket for ReadCounter<R> {
    #[inline]
    fn as_socket(&self) -> BorrowedSocket<'_> {
        self.reader.as_socket()
    }
}

#[cfg(all(feature = "std", windows))]
impl<R: AsRawSocket> AsRawSocket for ReadCounter<R> {
    #[inline]
    fn as_raw_socket(&self) -> RawSocket {
        self.reader.as_raw_socket()
    }
}

/// Counts the exact number of bytes written through [`traits::Write`] (and
/// `std::io::Write` under `std`).
///
/// By default (`W = `[`NullIo`]), `WriteCounter` discards written bytes while
/// recording their length, making [`WriteCounter::new`] /
/// [`WriteCounter::default`] a zero-allocation sizing sink. It can also wrap
/// any writer `W` via [`WriteCounter::with`] or [`From`], advancing the counter
/// only by the bytes actually accepted by `W`. Arithmetic overflow of [`u64`]
/// is reported as [`ErrorKind::OutOfMemory`] rather than panicking or wrapping.
///
/// Vectored writes process up to 64 slices per call after skipping leading
/// empty slices. Retry with the unwritten suffix after a short write.
///
/// # Examples
///
/// ```
/// use amplify_io::WriteCounter;
/// use amplify_io::traits::Write;
///
/// // Standalone sizing sink:
/// let mut sink_counter = WriteCounter::default();
/// sink_counter.write_all(b"hello").unwrap();
/// assert_eq!(sink_counter.count(), 5);
/// # #[cfg(feature = "alloc")]
/// # {
/// // Wrapping an actual writer:
/// let mut buf_counter = WriteCounter::with(amplify_io::alloc::vec::Vec::new());
/// buf_counter.write_all(b"world").unwrap();
/// assert_eq!(buf_counter.count(), 5);
/// assert_eq!(buf_counter.into_writer(), b"world");
/// # }
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct WriteCounter<W = NullIo> {
    count: u64,
    writer: W,
}

impl WriteCounter<NullIo> {
    /// Creates a standalone byte-counting sink backed by [`NullIo`].
    #[inline]
    pub const fn new() -> Self {
        Self {
            count: 0,
            writer: NullIo,
        }
    }
}

impl Default for WriteCounter<NullIo> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<W> WriteCounter<W> {
    /// Wraps `writer` with the byte counter initialized to `0`.
    #[inline]
    pub const fn with(writer: W) -> Self {
        Self { count: 0, writer }
    }

    /// Wraps `writer` with the byte counter initialized to `count`.
    #[inline]
    pub const fn with_count(writer: W, count: u64) -> Self {
        Self { count, writer }
    }

    /// Returns the number of bytes written through this counter so far.
    #[inline]
    pub const fn count(&self) -> u64 {
        self.count
    }

    /// Returns `true` if zero bytes have been written so far.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Resets the byte count to `0`, returning the previous count.
    #[inline]
    pub fn reset(&mut self) -> u64 {
        mem::replace(&mut self.count, 0)
    }

    /// Returns a shared reference to the underlying writer.
    ///
    /// Writes through a shared handle such as `&File` bypass this counter.
    #[inline]
    pub const fn as_writer(&self) -> &W {
        &self.writer
    }

    /// Returns a mutable reference to the underlying writer.
    ///
    /// Writing directly to the returned reference bypasses this counter.
    #[inline]
    pub fn as_writer_mut(&mut self) -> &mut W {
        &mut self.writer
    }

    /// Unwraps this counter, returning the underlying writer.
    #[inline]
    pub fn into_writer(self) -> W {
        self.writer
    }

    /// Consumes this counter, returning `(count, writer)`.
    #[inline]
    pub fn into_parts(self) -> (u64, W) {
        (self.count, self.writer)
    }
}

impl<W> From<W> for WriteCounter<W> {
    #[inline]
    fn from(writer: W) -> Self {
        Self::with(writer)
    }
}

impl<W> AsRef<W> for WriteCounter<W> {
    #[inline]
    fn as_ref(&self) -> &W {
        &self.writer
    }
}

impl<W: traits::Write> traits::Write for WriteCounter<W> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        counted_io_write(&mut self.count, &mut self.writer, buf)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        self.writer.flush()
    }
}

#[cfg(feature = "std")]
impl<W: io::Write> io::Write for WriteCounter<W> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        counted_write(&mut self.count, &mut self.writer, buf)
    }

    #[inline]
    fn write_vectored(&mut self, bufs: &[io::IoSlice<'_>]) -> io::Result<usize> {
        counted_write_vectored(&mut self.count, &mut self.writer, bufs)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

#[cfg(all(feature = "std", any(unix, target_os = "wasi")))]
impl<W: AsFd> AsFd for WriteCounter<W> {
    #[inline]
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.writer.as_fd()
    }
}

#[cfg(all(feature = "std", any(unix, target_os = "wasi")))]
impl<W: AsRawFd> AsRawFd for WriteCounter<W> {
    #[inline]
    fn as_raw_fd(&self) -> RawFd {
        self.writer.as_raw_fd()
    }
}

#[cfg(all(feature = "std", windows))]
impl<W: AsSocket> AsSocket for WriteCounter<W> {
    #[inline]
    fn as_socket(&self) -> BorrowedSocket<'_> {
        self.writer.as_socket()
    }
}

#[cfg(all(feature = "std", windows))]
impl<W: AsRawSocket> AsRawSocket for WriteCounter<W> {
    #[inline]
    fn as_raw_socket(&self) -> RawSocket {
        self.writer.as_raw_socket()
    }
}

/// Combined bidirectional byte counter tracking both read and write byte totals
/// across a stream `S`.
///
/// Only transfers through the adapter are counted. Shared references,
/// [`AsRef`] and descriptor or socket access can all permit uncounted I/O.
/// Keep aliases private when enforcing a byte limit.
///
/// Arithmetic overflow of either [`u64`] counter is reported as
/// [`ErrorKind::OutOfMemory`] rather than panicking or wrapping.
///
/// Under `std`, when `S` implements `SplitIo` (such as `std::net::TcpStream`,
/// `UnixStream`, [`IoPair`], or `(R, W)`), `IoCounter<S>` also implements
/// `SplitIo` with
/// [`ReadCounter<S::Reader>`] and [`WriteCounter<S::Writer>`] as its halves,
/// preserving accumulated byte counts across splits and reuniting them on
/// `SplitIo::try_join` / `SplitIo::join`.
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "std")]
/// # {
/// use std::io::{Read, Write};
///
/// use amplify_io::{IoCounter, IoPair, SplitIo};
///
/// let (pipe_r, pipe_w) = std::io::pipe().unwrap();
/// let mut stream = IoCounter::from_pair(pipe_r, pipe_w);
///
/// stream.write_all(b"hi").unwrap();
/// let (mut reader, mut writer) = stream.split().unwrap();
/// writer.write_all(b"!").unwrap();
///
/// let mut buf = [0u8; 3];
/// reader.read_exact(&mut buf).unwrap();
/// assert_eq!(&buf, b"hi!");
///
/// let reunited = IoCounter::<IoPair<_, _>>::join(reader, writer);
/// assert_eq!(reunited.read_count(), 3);
/// assert_eq!(reunited.write_count(), 3);
/// # }
/// ```
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
pub struct IoCounter<S = NullIo> {
    read_count: u64,
    write_count: u64,
    stream: S,
    infinite: bool,
}

impl IoCounter<NullIo> {
    /// Creates a bidirectional byte counter backed by [`NullIo`].
    #[inline]
    pub const fn new() -> Self {
        Self::with(NullIo)
    }
}

impl Default for IoCounter<NullIo> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<R, W> IoCounter<IoPair<R, W>> {
    /// Wraps an independent `reader` and `writer` as a counted [`IoPair`].
    #[inline]
    pub const fn from_pair(reader: R, writer: W) -> Self {
        Self::with(IoPair::new(reader, writer))
    }

    /// Combines an existing [`ReadCounter`] and [`WriteCounter`] into a single
    /// [`IoCounter`] over [`IoPair`], preserving both counts.
    #[inline]
    pub fn from_counters(reader: ReadCounter<R>, writer: WriteCounter<W>) -> Self {
        #[cfg(any(feature = "alloc", feature = "std"))]
        let infinite = reader.infinite || looks_like_repeat::<R>();
        #[cfg(not(any(feature = "alloc", feature = "std")))]
        let infinite = reader.infinite;
        let (read_count, reader) = reader.into_parts();
        let (write_count, writer) = writer.into_parts();
        Self {
            stream: IoPair::new(reader, writer),
            read_count,
            write_count,
            infinite,
        }
    }

    /// Separates this [`IoCounter`] into its constituent [`ReadCounter`] and
    /// [`WriteCounter`] halves.
    #[inline]
    pub fn into_counters(self) -> (ReadCounter<R>, WriteCounter<W>) {
        let infinite = self.infinite;
        let (read_count, write_count, pair) = self.into_parts();
        let (reader, writer) = pair.into_parts();
        (
            ReadCounter {
                reader,
                count: read_count,
                infinite,
            },
            WriteCounter::with_count(writer, write_count),
        )
    }
}

impl<S> IoCounter<S> {
    /// Wraps `stream` with both read and write counters initialized to `0`.
    #[inline]
    pub const fn with(stream: S) -> Self {
        Self::with_counts(stream, 0, 0)
    }

    /// Wraps `stream` with explicit initial `read_count` and `write_count`.
    #[inline]
    pub const fn with_counts(stream: S, read_count: u64, write_count: u64) -> Self {
        Self {
            read_count,
            write_count,
            stream,
            infinite: false,
        }
    }

    /// Returns the number of bytes read through this stream so far.
    #[inline]
    pub const fn read_count(&self) -> u64 {
        self.read_count
    }

    /// Returns the number of bytes written through this stream so far.
    #[inline]
    pub const fn write_count(&self) -> u64 {
        self.write_count
    }

    /// Returns `(read_count, write_count)`.
    #[inline]
    pub const fn counts(&self) -> (u64, u64) {
        (self.read_count, self.write_count)
    }

    /// Returns `true` if neither reads nor writes have transferred any bytes.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.read_count == 0 && self.write_count == 0
    }

    /// Resets both counters to `0`, returning the previous
    /// `(read_count, write_count)`.
    #[inline]
    pub fn reset(&mut self) -> (u64, u64) {
        (
            mem::replace(&mut self.read_count, 0),
            mem::replace(&mut self.write_count, 0),
        )
    }

    /// Resets only the read counter to `0`, returning its previous value.
    #[inline]
    pub fn reset_read(&mut self) -> u64 {
        mem::replace(&mut self.read_count, 0)
    }

    /// Resets only the write counter to `0`, returning its previous value.
    #[inline]
    pub fn reset_write(&mut self) -> u64 {
        mem::replace(&mut self.write_count, 0)
    }

    /// Returns a shared reference to the underlying stream.
    ///
    /// I/O through a shared handle such as `&TcpStream` bypasses both counters.
    #[inline]
    pub const fn as_stream(&self) -> &S {
        &self.stream
    }

    /// Returns a mutable reference to the underlying stream.
    ///
    /// Performing I/O directly on the returned reference bypasses the counters.
    #[inline]
    pub fn as_stream_mut(&mut self) -> &mut S {
        &mut self.stream
    }

    /// Unwraps this counter, returning the underlying stream.
    #[inline]
    pub fn into_stream(self) -> S {
        self.stream
    }

    /// Consumes this counter, returning `(read_count, write_count, stream)`.
    #[inline]
    pub fn into_parts(self) -> (u64, u64, S) {
        (self.read_count, self.write_count, self.stream)
    }
}

impl<S> From<S> for IoCounter<S> {
    #[inline]
    fn from(stream: S) -> Self {
        Self::with(stream)
    }
}

impl<R, W> From<IoCounter<IoPair<R, W>>> for IoPair<ReadCounter<R>, WriteCounter<W>> {
    #[inline]
    fn from(counter: IoCounter<IoPair<R, W>>) -> Self {
        let (r, w) = counter.into_counters();
        IoPair::new(r, w)
    }
}

impl<S> AsRef<S> for IoCounter<S> {
    #[inline]
    fn as_ref(&self) -> &S {
        &self.stream
    }
}

impl<S: traits::Read> traits::Read for IoCounter<S> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        counted_io_read(&mut self.read_count, &mut self.stream, buf)
    }

    #[cfg(feature = "alloc")]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        IoBulkRead::new(&mut self.read_count, &mut self.stream, self.infinite)?.read_to_end(buf)
    }

    #[cfg(feature = "alloc")]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        IoBulkRead::new(&mut self.read_count, &mut self.stream, self.infinite)?.read_to_string(buf)
    }
}

impl<S: traits::BufRead> traits::BufRead for IoCounter<S> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        counted_io_fill_buf(self.read_count, &mut self.stream)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        counted_io_consume(&mut self.read_count, &mut self.stream, amt);
    }
}

impl<S: traits::Write> traits::Write for IoCounter<S> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        counted_io_write(&mut self.write_count, &mut self.stream, buf)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        self.stream.flush()
    }
}

#[cfg(feature = "std")]
impl<S: io::Read> io::Read for IoCounter<S> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        counted_read(&mut self.read_count, &mut self.stream, buf)
    }

    #[inline]
    fn read_vectored(&mut self, bufs: &mut [io::IoSliceMut<'_>]) -> io::Result<usize> {
        counted_read_vectored(&mut self.read_count, &mut self.stream, bufs)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> io::Result<usize> {
        BulkRead::new(&mut self.read_count, &mut self.stream, self.infinite)?.read_to_end(buf)
    }

    fn read_to_string(&mut self, buf: &mut String) -> io::Result<usize> {
        BulkRead::new(&mut self.read_count, &mut self.stream, self.infinite)?.read_to_string(buf)
    }
}

#[cfg(feature = "std")]
impl<S: io::BufRead> io::BufRead for IoCounter<S> {
    #[inline]
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        counted_fill_buf(self.read_count, &mut self.stream)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        counted_consume(&mut self.read_count, &mut self.stream, amt);
    }
}

#[cfg(feature = "std")]
impl<S: io::Write> io::Write for IoCounter<S> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        counted_write(&mut self.write_count, &mut self.stream, buf)
    }

    #[inline]
    fn write_vectored(&mut self, bufs: &[io::IoSlice<'_>]) -> io::Result<usize> {
        counted_write_vectored(&mut self.write_count, &mut self.stream, bufs)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

#[cfg(feature = "std")]
impl<S: SplitIo> SplitIo for IoCounter<S> {
    type Reader = ReadCounter<S::Reader>;
    type Writer = WriteCounter<S::Writer>;

    fn split(self) -> Result<(Self::Reader, Self::Writer), SplitIoError<Self>> {
        let read_count = self.read_count;
        let write_count = self.write_count;
        let infinite = self.infinite;
        match self.stream.split() {
            Ok((reader, writer)) => Ok((
                ReadCounter {
                    reader,
                    count: read_count,
                    infinite,
                },
                WriteCounter::with_count(writer, write_count),
            )),
            Err(SplitIoError { original, error }) => Err(SplitIoError {
                original: Self {
                    stream: original,
                    read_count,
                    write_count,
                    infinite,
                },
                error,
            }),
        }
    }

    fn try_join(
        reader: Self::Reader,
        writer: Self::Writer,
    ) -> Result<Self, JoinIoError<Self::Reader, Self::Writer>> {
        let infinite = reader.infinite || looks_like_repeat::<S::Reader>();
        let (read_count, inner_reader) = reader.into_parts();
        let (write_count, inner_writer) = writer.into_parts();
        match S::try_join(inner_reader, inner_writer) {
            Ok(stream) => Ok(Self {
                stream,
                read_count,
                write_count,
                infinite,
            }),
            Err(JoinIoError {
                reader: inner_reader,
                writer: inner_writer,
            }) => Err(JoinIoError {
                reader: ReadCounter {
                    reader: inner_reader,
                    count: read_count,
                    infinite,
                },
                writer: WriteCounter::with_count(inner_writer, write_count),
            }),
        }
    }
}

#[cfg(all(feature = "std", any(unix, target_os = "wasi")))]
impl<S: AsFd> AsFd for IoCounter<S> {
    #[inline]
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.stream.as_fd()
    }
}

#[cfg(all(feature = "std", any(unix, target_os = "wasi")))]
impl<S: AsRawFd> AsRawFd for IoCounter<S> {
    #[inline]
    fn as_raw_fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }
}

#[cfg(all(feature = "std", windows))]
impl<S: AsSocket> AsSocket for IoCounter<S> {
    #[inline]
    fn as_socket(&self) -> BorrowedSocket<'_> {
        self.stream.as_socket()
    }
}

#[cfg(all(feature = "std", windows))]
impl<S: AsRawSocket> AsRawSocket for IoCounter<S> {
    #[inline]
    fn as_raw_socket(&self) -> RawSocket {
        self.stream.as_raw_socket()
    }
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use std::collections::HashSet;
    use std::io::{
        BufRead as _, Cursor, IoSlice, IoSliceMut, Read as StdRead, Seek as _, SeekFrom,
        Write as StdWrite,
    };
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    use super::*;

    struct ShortIo {
        data: Vec<u8>,
        read_pos: usize,
        written: Vec<u8>,
        fail_next: bool,
    }

    impl ShortIo {
        fn new(data: &[u8]) -> Self {
            Self {
                data: data.to_vec(),
                read_pos: 0,
                written: Vec::new(),
                fail_next: false,
            }
        }
    }

    impl StdRead for ShortIo {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.fail_next {
                self.fail_next = false;
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            if buf.is_empty() || self.read_pos >= self.data.len() {
                return Ok(0);
            }
            let n = buf.len().min(2).min(self.data.len() - self.read_pos);
            buf[..n].copy_from_slice(&self.data[self.read_pos..self.read_pos + n]);
            self.read_pos += n;
            Ok(n)
        }
    }

    impl StdWrite for ShortIo {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.fail_next {
                self.fail_next = false;
                return Err(io::Error::from(io::ErrorKind::WouldBlock));
            }
            if buf.is_empty() {
                return Ok(0);
            }
            let n = buf.len().min(2);
            self.written.extend_from_slice(&buf[..n]);
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn null_io_semantics_and_split() {
        fn make_default<T: Default>() -> T {
            T::default()
        }
        let mut null: NullIo = make_default();
        let mut buf = [1u8; 4];
        assert_eq!(null.read(&mut buf).unwrap(), 0);
        assert_eq!(
            null.read_vectored(&mut [IoSliceMut::new(&mut buf)])
                .unwrap(),
            0
        );
        let mut empty_vec = Vec::new();
        assert_eq!(null.read_to_end(&mut empty_vec).unwrap(), 0);
        assert_eq!(empty_vec.capacity(), 0);
        let mut empty_str = String::new();
        assert_eq!(null.read_to_string(&mut empty_str).unwrap(), 0);
        assert_eq!(empty_str.capacity(), 0);
        assert_eq!(null.fill_buf().unwrap(), b"");
        null.consume(0);
        assert_eq!(null.write(b"abcd").unwrap(), 4);
        assert_eq!(
            null.write_vectored(&[IoSlice::new(b"ab"), IoSlice::new(b"cde")])
                .unwrap(),
            5
        );
        null.flush().unwrap();
        assert_eq!(null.seek(SeekFrom::Start(10)).unwrap(), 0);
        assert_eq!(null.seek(SeekFrom::End(0)).unwrap(), 0);
        assert_eq!(null.stream_position().unwrap(), 0);
        assert!(null.seek(SeekFrom::Current(-1)).is_err());
        assert!(null.seek(SeekFrom::End(-1)).is_err());

        let (r, w) = SplitIo::split(null).unwrap();
        assert_eq!(NullIo::try_join(r, w).unwrap(), NullIo);
        assert_eq!(NullIo::join(r, w), NullIo);
    }

    #[test]
    fn write_counter_sink_and_wrapped_writer() {
        let mut counter = WriteCounter::default();
        assert!(counter.is_empty());
        counter.write_all(b"abc").unwrap();
        assert_eq!(counter.count, 3);
        assert_eq!(counter.count(), 3);
        assert!(!counter.is_empty());
        assert_eq!(counter.reset(), 3);
        assert_eq!(counter.count(), 0);

        let mut wrapped = WriteCounter::from(ShortIo::new(b""));
        assert_eq!(wrapped.write(b"").unwrap(), 0);
        assert_eq!(wrapped.write(b"hello").unwrap(), 2);
        assert_eq!(wrapped.count(), 2);
        assert_eq!(wrapped.as_writer().written, b"he");
        assert_eq!(wrapped.as_ref().written, b"he");
        wrapped.as_writer_mut().fail_next = true;
        assert_eq!(
            wrapped.write(b"llo").unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(wrapped.count(), 2);
        wrapped.write_all(b"llo").unwrap();
        wrapped.flush().unwrap();
        assert_eq!(wrapped.count(), 5);
        assert_eq!(wrapped.into_writer().written, b"hello");
    }

    #[test]
    fn read_counter_empty_repeat_short_reads_and_bufread() {
        let mut empty = ReadCounter::default();
        let mut buf = [0u8; 4];
        assert_eq!(empty.read(&mut buf).unwrap(), 0);
        assert_eq!(empty.count(), 0);

        let mut zeros = ReadCounter::zeros();
        zeros.read_exact(&mut buf).unwrap();
        assert_eq!(buf, [0u8; 4]);
        assert_eq!(zeros.count(), 4);

        let mut short = ReadCounter::with(ShortIo::new(b"abcdef"));
        assert_eq!(short.read(&mut buf).unwrap(), 2);
        assert_eq!(short.count(), 2);
        short.as_reader_mut().fail_next = true;
        assert_eq!(
            short.read(&mut buf).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        assert_eq!(short.count(), 2);
        let mut rest = Vec::new();
        short.read_to_end(&mut rest).unwrap();
        assert_eq!(rest, b"cdef");
        assert_eq!(short.count(), 6);

        let mut buffered = ReadCounter::with(Cursor::new(b"first\nsecond".to_vec()));
        let mut line = String::new();
        buffered.read_line(&mut line).unwrap();
        assert_eq!(line, "first\n");
        assert_eq!(buffered.count(), 6);
    }

    #[test]
    fn repeat_bulk_reads_fail_before_consuming_or_allocating() {
        fn rejects_bulk_reads(reader: &mut dyn StdRead) {
            let mut bytes = b"keep".to_vec();
            let mut text = String::from("keep");
            let capacities = (bytes.capacity(), text.capacity());
            assert_eq!(
                reader.read_to_end(&mut bytes).unwrap_err().kind(),
                io::ErrorKind::OutOfMemory
            );
            assert_eq!(
                reader.read_to_string(&mut text).unwrap_err().kind(),
                io::ErrorKind::OutOfMemory
            );
            assert_eq!(bytes, b"keep");
            assert_eq!(text, "keep");
            assert_eq!((bytes.capacity(), text.capacity()), capacities);
        }

        for mut reader in [
            ReadCounter::zeros(),
            ReadCounter::repeat(b'x'),
            ReadCounter::repeat_with_count(b'x', u64::MAX - 64),
            ReadCounter::with(repeat(b'x')),
            ReadCounter::with_count(repeat(b'x'), u64::MAX - 64),
        ] {
            // Keep this test bounded even if the bulk-read guard regresses.
            let start = u64::MAX - 64;
            reader.count = start;
            rejects_bulk_reads(&mut reader);
            assert_eq!(reader.count(), start);
            let mut pair = IoCounter::from_counters(reader, WriteCounter::new());
            rejects_bulk_reads(&mut pair);
            let (mut reader, writer) = pair.split().unwrap();
            rejects_bulk_reads(&mut reader);
            let rejoined = IoCounter::<IoPair<_, _>>::join(reader, writer);
            let (mut reader, _) = rejoined.into_counters();
            rejects_bulk_reads(&mut reader);
            assert_eq!(reader.reset(), start);
            let mut prefix = String::new();
            StdRead::by_ref(&mut reader)
                .take(4)
                .read_to_string(&mut prefix)
                .unwrap();
            assert!(prefix == "xxxx" || prefix == "\0\0\0\0");
            assert_eq!(reader.count(), 4);
        }
        for mut std_reader in [
            ReadCounter::with(io::repeat(b'x')),
            ReadCounter::with_count(io::repeat(b'x'), u64::MAX - 64),
        ] {
            std_reader.count = u64::MAX - 64;
            rejects_bulk_reads(&mut std_reader);
            assert_eq!(std_reader.count(), u64::MAX - 64);
        }
        let mut core_inner = repeat(b'x');
        let mut core_borrowed = ReadCounter::with_count(&mut core_inner, u64::MAX - 64);
        rejects_bulk_reads(&mut core_borrowed);
        assert_eq!(core_borrowed.count(), u64::MAX - 64);

        let mut inner = io::repeat(b'x');
        let mut borrowed = ReadCounter::with_count(&mut inner, u64::MAX - 64);
        rejects_bulk_reads(&mut borrowed);
        assert_eq!(borrowed.count(), u64::MAX - 64);
    }

    #[test]
    fn bulk_reads_preserve_partial_counts_and_borrowed_readers() {
        let input = b"abcdef".to_vec();
        let mut slice = input.as_slice();
        let mut reader = ReadCounter::with_count(&mut slice, u64::MAX - 3);
        let mut bytes = b"pre".to_vec();
        assert_eq!(
            reader.read_to_end(&mut bytes).unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );
        assert_eq!(reader.count(), u64::MAX);
        assert_eq!(bytes, b"preabc");
        assert_eq!(slice, b"def");

        let mut reader = IoCounter::from_pair(&b"a\xff"[..], NullIo);
        let mut text = String::from("keep");
        assert_eq!(
            reader.read_to_string(&mut text).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(reader.counts(), (2, 0));
        assert_eq!(text, "keep");
    }

    #[test]
    fn vectored_and_overflow_checks_on_counters() {
        let mut r = ReadCounter::with_count(Cursor::new(b"abcd"), u64::MAX - 2);
        let mut a = [0u8; 2];
        let mut b = [0u8; 2];
        let n = r
            .read_vectored(&mut [IoSliceMut::new(&mut a), IoSliceMut::new(&mut b)])
            .unwrap();
        assert_eq!(n, 2);
        assert_eq!(&a, b"ab");
        assert_eq!(r.count(), u64::MAX);
        assert_eq!(r.read(&mut []).unwrap(), 0);
        assert_eq!(
            r.read(&mut a).unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );

        let mut w = WriteCounter::with_count(Vec::new(), u64::MAX - 2);
        let n = w
            .write_vectored(&[IoSlice::new(b"xy"), IoSlice::new(b"zw")])
            .unwrap();
        assert_eq!(n, 2);
        assert_eq!(w.count(), u64::MAX);
        assert_eq!(w.write(&[]).unwrap(), 0);
        assert_eq!(
            w.write(b"z").unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );
        assert_eq!(w.into_writer(), b"xy");

        // Counters exceed 4 GiB cleanly on both 32-bit and 64-bit targets.
        let above_4gib = u64::from(u32::MAX) + 10;
        let mut big_w = WriteCounter::with_count(NullIo, above_4gib);
        assert_eq!(big_w.write(b"hello").unwrap(), 5);
        assert_eq!(big_w.count(), above_4gib + 5);

        // Checked vectored slice sum does not saturate to usize::MAX.
        assert_eq!(vectored_batch(&[], |&n| n), (0..0, Some(0)));
        assert_eq!(vectored_batch(&[0, 0], |&n| n), (2..2, Some(0)));
        assert_eq!(vectored_batch(&[0, 3, 4], |&n| n), (1..3, Some(7)));
        assert_eq!(vectored_batch(&[0, usize::MAX, 1], |&n| n), (1..3, None));
    }

    #[test]
    fn vectored_counters_limit_scans_and_validate_only_the_forwarded_batch() {
        const N: usize = VECTORED_BATCH_SIZE;
        let mut lengths = [1; N + 1];
        lengths[N] = 0;
        assert_eq!(
            vectored_batch(&lengths, |&n| {
                assert_ne!(n, 0, "scanned beyond the first batch");
                n
            }),
            (0..N, Some(N))
        );

        let mut counter = IoCounter::with(FaultyIo::new(&[]));
        let mut src = vec![IoSlice::new(&[]); N + 1];
        src.extend([IoSlice::new(b"x"); N]);
        src.push(IoSlice::new(b"y"));
        counter.as_stream_mut().report_write = Some(N + 1);
        assert_eq!(
            counter.write_vectored(&src).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let mut pending = src.as_mut_slice();
        let written = counter.write_vectored(pending).unwrap();
        assert_eq!(written, N);
        IoSlice::advance_slices(&mut pending, written);
        assert_eq!(counter.write_vectored(pending).unwrap(), 1);

        let mut output = [0; N + 1];
        let mut dst: Vec<_> = (0..=N).map(|_| IoSliceMut::new(&mut [])).collect();
        dst.extend(output.chunks_mut(1).map(IoSliceMut::new));
        counter.as_stream_mut().report_read = Some(N + 1);
        assert_eq!(
            counter.read_vectored(&mut dst).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let mut pending = dst.as_mut_slice();
        let read = counter.read_vectored(pending).unwrap();
        assert_eq!(read, N);
        IoSliceMut::advance_slices(&mut pending, read);
        assert_eq!(counter.read_vectored(pending).unwrap(), 1);
        assert_eq!(&output[..N], &[b'x'; N]);
        assert_eq!(output[N], b'y');
        assert_eq!(counter.counts(), ((N + 1) as u64, (N + 1) as u64));
    }

    #[test]
    fn io_counter_tcp_split_rejoin_and_mismatched_join_preservation() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = TcpStream::connect(addr).unwrap();
        let (mut server, _) = listener.accept().unwrap();

        let mut counted = IoCounter::with(client);
        let server_thread = thread::spawn(move || {
            let mut req = [0u8; 7];
            server.read_exact(&mut req).unwrap();
            assert_eq!(&req, b"ab-ping");
            server.write_all(b"pong-xy").unwrap();
            server
        });

        counted.write_all(b"ab-").unwrap();
        assert_eq!(counted.write_count(), 3);

        let (mut reader, mut writer) = counted.split().unwrap();
        writer.write_all(b"ping").unwrap();
        writer.flush().unwrap();

        let mut resp = [0u8; 4];
        reader.read_exact(&mut resp).unwrap();
        assert_eq!(&resp, b"pong");

        let mut reunited = IoCounter::<TcpStream>::join(reader, writer);
        assert_eq!(reunited.read_count(), 4);
        assert_eq!(reunited.write_count(), 7);

        let mut tail = [0u8; 3];
        reunited.read_exact(&mut tail).unwrap();
        assert_eq!(&tail, b"-xy");
        assert_eq!(reunited.counts(), (7, 7));

        let _server = server_thread.join().unwrap();

        // Also test mismatched join preserves both counters!
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let c2 = TcpStream::connect(listener2.local_addr().unwrap()).unwrap();
        let (_s2, _) = listener2.accept().unwrap();

        let (r1, w1) = reunited.split().unwrap();
        let (r2, w2) = IoCounter::with_counts(c2, 11, 22).split().unwrap();

        let err = IoCounter::<TcpStream>::try_join(r1, w2).unwrap_err();
        assert_eq!(err.reader.count(), 7);
        assert_eq!(err.writer.count(), 22);

        let ok1 = IoCounter::<TcpStream>::join(err.reader, w1);
        let ok2 = IoCounter::<TcpStream>::join(r2, err.writer);
        assert_eq!(ok1.counts(), (7, 7));
        assert_eq!(ok2.counts(), (11, 22));
    }

    #[derive(Debug)]
    struct FaultyIo {
        buf: Vec<u8>,
        report_read: Option<usize>,
        report_write: Option<usize>,
        fail_kind: Option<io::ErrorKind>,
        fail_split: bool,
    }

    impl FaultyIo {
        fn new(data: &[u8]) -> Self {
            Self {
                buf: data.to_vec(),
                report_read: None,
                report_write: None,
                fail_kind: None,
                fail_split: false,
            }
        }
    }

    impl StdRead for FaultyIo {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if let Some(kind) = self.fail_kind.take() {
                return Err(io::Error::from(kind));
            }
            if let Some(n) = self.report_read.take() {
                return Ok(n);
            }
            let n = out.len().min(self.buf.len());
            out[..n].copy_from_slice(&self.buf[..n]);
            self.buf.drain(..n);
            Ok(n)
        }

        fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
            if let Some(kind) = self.fail_kind.take() {
                return Err(io::Error::from(kind));
            }
            if let Some(n) = self.report_read.take() {
                return Ok(n);
            }
            let mut total = 0;
            for slice in bufs {
                let n = slice.len().min(self.buf.len());
                slice[..n].copy_from_slice(&self.buf[..n]);
                self.buf.drain(..n);
                total += n;
            }
            Ok(total)
        }
    }

    impl io::BufRead for FaultyIo {
        fn fill_buf(&mut self) -> io::Result<&[u8]> {
            if let Some(kind) = self.fail_kind.take() {
                return Err(io::Error::from(kind));
            }
            Ok(&self.buf)
        }

        fn consume(&mut self, amt: usize) {
            let n = amt.min(self.buf.len());
            self.buf.drain(..n);
        }
    }

    impl StdWrite for FaultyIo {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if let Some(kind) = self.fail_kind.take() {
                return Err(io::Error::from(kind));
            }
            if let Some(n) = self.report_write.take() {
                return Ok(n);
            }
            self.buf.extend_from_slice(data);
            Ok(data.len())
        }

        fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
            if let Some(kind) = self.fail_kind.take() {
                return Err(io::Error::from(kind));
            }
            if let Some(n) = self.report_write.take() {
                return Ok(n);
            }
            let mut total = 0;
            for slice in bufs {
                self.buf.extend_from_slice(slice);
                total += slice.len();
            }
            Ok(total)
        }

        fn flush(&mut self) -> io::Result<()> {
            if let Some(kind) = self.fail_kind.take() {
                return Err(io::Error::from(kind));
            }
            Ok(())
        }
    }

    impl SplitIo for FaultyIo {
        type Reader = FaultyIo;
        type Writer = FaultyIo;

        fn split(self) -> Result<(Self::Reader, Self::Writer), SplitIoError<Self>> {
            if self.fail_split {
                return Err(SplitIoError {
                    original: self,
                    error: io::Error::from(io::ErrorKind::BrokenPipe),
                });
            }
            Ok((Self::new(&self.buf), Self::new(&[])))
        }

        fn try_join(
            reader: Self::Reader,
            writer: Self::Writer,
        ) -> Result<Self, JoinIoError<Self::Reader, Self::Writer>> {
            let mut merged = reader.buf;
            merged.extend_from_slice(&writer.buf);
            Ok(Self::new(&merged))
        }
    }

    #[test]
    fn read_and_write_counter_accessors_malformed_inner_and_vectored_edges() {
        let mut rc = ReadCounter::from(FaultyIo::new(b"abcdef"));
        assert!(rc.is_empty());
        assert_eq!(rc.as_reader().buf, b"abcdef");
        assert_eq!(rc.as_ref().buf, b"abcdef");

        // Empty read ok, error, and non-zero-on-empty-buffer violation on
        // ReadCounter<FaultyIo>.
        assert_eq!(rc.read(&mut []).unwrap(), 0);
        rc.as_reader_mut().fail_kind = Some(io::ErrorKind::Other);
        assert_eq!(rc.read(&mut []).unwrap_err().kind(), io::ErrorKind::Other);
        rc.as_reader_mut().report_read = Some(1);
        assert_eq!(
            rc.read(&mut []).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );

        // Over-reporting, error, overflow, and normal read + read_vectored on
        // ReadCounter<FaultyIo>.
        let mut two = [0u8; 2];
        rc.as_reader_mut().fail_kind = Some(io::ErrorKind::Interrupted);
        assert_eq!(
            rc.read(&mut two).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        rc.as_reader_mut().report_read = Some(5);
        assert_eq!(
            rc.read(&mut two).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(rc.read(&mut two).unwrap(), 2);
        assert_eq!(&two, b"ab");

        rc.as_reader_mut().report_read = Some(5);
        assert_eq!(
            rc.read_vectored(&mut [IoSliceMut::new(&mut two)])
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        rc.as_reader_mut().fail_kind = Some(io::ErrorKind::TimedOut);
        assert_eq!(
            rc.read_vectored(&mut [IoSliceMut::new(&mut two)])
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );

        // Normal vectored read, empty vectored read, and near-MAX fallback on
        // ReadCounter<FaultyIo>.
        assert_eq!(rc.read_vectored(&mut []).unwrap(), 0);
        rc.as_reader_mut().report_read = Some(1);
        assert_eq!(
            rc.read_vectored(&mut []).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let mut second = [0u8; 2];
        assert_eq!(
            rc.read_vectored(&mut [IoSliceMut::new(&mut two), IoSliceMut::new(&mut second)])
                .unwrap(),
            4
        );
        assert!(!rc.is_empty());
        assert_eq!(rc.reset(), 6);
        assert!(rc.is_empty());

        let mut rc_near = ReadCounter::with_count(FaultyIo::new(b"123"), u64::MAX - 1);
        assert_eq!(
            rc_near
                .read_vectored(&mut [IoSliceMut::new(&mut two)])
                .unwrap(),
            1
        );
        assert_eq!(
            rc_near.read(&mut two).unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );

        // BufRead: error, normal slice capping near u64::MAX, overflow without
        // consulting inner reader.
        let mut brc = ReadCounter::with_count(FaultyIo::new(b"xyz"), u64::MAX - 2);
        brc.as_reader_mut().fail_kind = Some(io::ErrorKind::Interrupted);
        assert_eq!(
            brc.fill_buf().unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        assert_eq!(brc.fill_buf().unwrap(), b"xy");
        brc.consume(5);
        assert_eq!(brc.count(), u64::MAX);
        brc.as_reader_mut().fail_kind = Some(io::ErrorKind::Interrupted);
        assert_eq!(
            brc.fill_buf().unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );
        // Inner reader was not consulted once the counter reached u64::MAX.
        assert_eq!(brc.as_reader().fail_kind, Some(io::ErrorKind::Interrupted));
        assert_eq!(
            brc.read_vectored(&mut [IoSliceMut::new(&mut two)])
                .unwrap_err()
                .kind(),
            io::ErrorKind::OutOfMemory
        );
        let inner = brc.into_reader();
        assert_eq!(inner.buf, b"z");

        let mut empty_brc = ReadCounter::with_count(FaultyIo::new(b""), u64::MAX);
        assert_eq!(
            empty_brc.fill_buf().unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );

        // WriteCounter: all branches on WriteCounter<FaultyIo>.
        let mut wc = WriteCounter::with(FaultyIo::new(b""));
        assert_eq!(wc.write(b"").unwrap(), 0);
        wc.as_writer_mut().fail_kind = Some(io::ErrorKind::Other);
        assert_eq!(wc.write(b"").unwrap_err().kind(), io::ErrorKind::Other);
        wc.as_writer_mut().report_write = Some(1);
        assert_eq!(
            wc.write(b"").unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        wc.as_writer_mut().fail_kind = Some(io::ErrorKind::WouldBlock);
        assert_eq!(
            wc.write(b"ab").unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        wc.as_writer_mut().report_write = Some(10);
        assert_eq!(
            wc.write(b"ab").unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(wc.write(b"x").unwrap(), 1);
        assert_eq!(wc.reset(), 1);
        wc.as_writer_mut().buf.clear();
        wc.as_writer_mut().report_write = Some(10);
        assert_eq!(
            wc.write_vectored(&[IoSlice::new(b"ab")])
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        wc.as_writer_mut().fail_kind = Some(io::ErrorKind::BrokenPipe);
        assert_eq!(
            wc.write_vectored(&[IoSlice::new(b"ab")])
                .unwrap_err()
                .kind(),
            io::ErrorKind::BrokenPipe
        );
        wc.as_writer_mut().fail_kind = Some(io::ErrorKind::Other);
        assert_eq!(wc.flush().unwrap_err().kind(), io::ErrorKind::Other);
        wc.flush().unwrap();

        assert_eq!(wc.write_vectored(&[]).unwrap(), 0);
        wc.as_writer_mut().report_write = Some(1);
        assert_eq!(
            wc.write_vectored(&[]).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            wc.write_vectored(&[IoSlice::new(b"ab"), IoSlice::new(b"cd")])
                .unwrap(),
            4
        );
        let (wcount, w_inner) = wc.into_parts();
        assert_eq!(wcount, 4);
        assert_eq!(w_inner.buf, b"abcd");

        let mut max_wc = WriteCounter::with_count(FaultyIo::new(b""), u64::MAX - 1);
        assert_eq!(max_wc.write_vectored(&[IoSlice::new(b"ab")]).unwrap(), 1);
        assert_eq!(
            max_wc.write(b"a").unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );
        assert_eq!(
            max_wc
                .write_vectored(&[IoSlice::new(b"a")])
                .unwrap_err()
                .kind(),
            io::ErrorKind::OutOfMemory
        );
    }

    #[test]
    fn io_counter_all_methods_bufread_split_error_and_fd_forwarding() {
        let mut noop = IoCounter::default();
        assert!(noop.is_empty());
        assert_eq!(noop.write(b"hi").unwrap(), 2);
        assert!(!noop.is_empty());
        assert_eq!(noop.reset_write(), 2);
        assert!(noop.is_empty());

        let r_part = ReadCounter::with_count(Cursor::new(b"hello\nworld".to_vec()), 3);
        let w_part = WriteCounter::with_count(Vec::<u8>::new(), 5);
        let mut combined = IoCounter::from_counters(r_part, w_part);
        assert_eq!(combined.counts(), (3, 5));
        assert!(!combined.is_empty());
        assert_eq!(combined.reset_read(), 3);
        assert_eq!(combined.counts(), (0, 5));
        assert_eq!(combined.reset(), (0, 5));
        assert!(combined.is_empty());

        let mut line = String::new();
        combined.read_line(&mut line).unwrap();
        assert_eq!(line, "hello\n");
        let mut v1 = [0u8; 2];
        let mut v2 = [0u8; 3];
        assert_eq!(
            combined
                .read_vectored(&mut [IoSliceMut::new(&mut v1), IoSliceMut::new(&mut v2)])
                .unwrap(),
            5
        );
        assert_eq!(&v1, b"wo");
        assert_eq!(&v2, b"rld");
        assert_eq!(combined.fill_buf().unwrap(), b"");

        assert_eq!(
            combined
                .write_vectored(&[IoSlice::new(b"aa"), IoSlice::new(b"bbb")])
                .unwrap(),
            5
        );
        combined.flush().unwrap();
        assert_eq!(combined.as_stream().as_writer(), b"aabbb");
        assert_eq!(combined.as_ref().as_writer(), b"aabbb");
        combined.as_stream_mut().as_writer_mut().push(b'!');

        let pair: IoPair<ReadCounter<_>, WriteCounter<_>> = combined.into();
        let (rc, wc) = pair.into_parts();
        assert_eq!(rc.count(), 11);
        assert_eq!(wc.count(), 5);
        let rebuilt = IoCounter::from_counters(rc, wc);
        let (rc2, wc2) = rebuilt.into_counters();
        assert_eq!(rc2.count(), 11);
        assert_eq!(wc2.into_writer(), b"aabbb!");

        // IoCounter BufRead overflow & error + split failure preservation.
        let mut faulty = IoCounter::with_counts(FaultyIo::new(b"abcd"), u64::MAX - 1, 9);
        faulty.as_stream_mut().fail_kind = Some(io::ErrorKind::Other);
        assert_eq!(faulty.fill_buf().unwrap_err().kind(), io::ErrorKind::Other);
        assert_eq!(faulty.fill_buf().unwrap(), b"a");
        faulty.consume(1);
        assert_eq!(faulty.read_count(), u64::MAX);
        faulty.as_stream_mut().fail_kind = Some(io::ErrorKind::Other);
        assert_eq!(
            faulty.fill_buf().unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );
        assert_eq!(faulty.as_stream().fail_kind, Some(io::ErrorKind::Other));
        faulty.as_stream_mut().fail_kind = None;

        faulty.as_stream_mut().fail_split = true;
        let split_err = SplitIo::split(faulty).unwrap_err();
        assert_eq!(split_err.error.kind(), io::ErrorKind::BrokenPipe);
        assert_eq!(split_err.original.counts(), (u64::MAX, 9));
        let mut recovered = split_err.original;
        recovered.as_stream_mut().buf.clear();
        assert_eq!(
            recovered.fill_buf().unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );
        recovered.as_stream_mut().buf.extend_from_slice(b"bcd");
        recovered.as_stream_mut().fail_split = false;
        let (sh_r, sh_w) = SplitIo::split(recovered).unwrap();
        let rejoined = IoCounter::<FaultyIo>::join(sh_r, sh_w);
        assert_eq!(rejoined.into_stream().buf, b"bcd");

        #[cfg(any(unix, target_os = "wasi"))]
        {
            let (pr, pw) = io::pipe().unwrap();
            let rc_fd = ReadCounter::with(pr);
            let wc_fd = WriteCounter::with(pw);
            assert!(rc_fd.as_fd().as_raw_fd() >= 0);
            assert_eq!(rc_fd.as_raw_fd(), rc_fd.as_fd().as_raw_fd());
            assert!(wc_fd.as_fd().as_raw_fd() >= 0);
            assert_eq!(wc_fd.as_raw_fd(), wc_fd.as_fd().as_raw_fd());
        }
        #[cfg(unix)]
        {
            let (u1, _u2) = std::os::unix::net::UnixStream::pair().unwrap();
            let ic_fd = IoCounter::with(u1);
            assert!(ic_fd.as_fd().as_raw_fd() >= 0);
            assert_eq!(ic_fd.as_raw_fd(), ic_fd.as_fd().as_raw_fd());
        }

        // Exercise derived Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug
        // on all counter types.
        let n1 = NullIo;
        let n2 = n1;
        assert_eq!(n1, n2);
        assert_eq!(n1.cmp(&n2), core::cmp::Ordering::Equal);
        assert_eq!(n1.partial_cmp(&n2), Some(core::cmp::Ordering::Equal));
        assert!(!format!("{n1:?}").is_empty());
        let mut nset = HashSet::new();
        assert!(nset.insert(n1));

        let r1 = ReadCounter::with_count(vec![10u8], 1);
        let r2 = r1.clone();
        let r3 = ReadCounter::with_count(vec![10u8], 2);
        let r4 = ReadCounter::with_count(vec![20u8], 1);
        assert_eq!(r1, r2);
        assert_ne!(r1, r3);
        assert_ne!(r1, r4);
        assert!(r1 < r3);
        assert!(r1 < r4);
        assert_eq!(r1.cmp(&r2), core::cmp::Ordering::Equal);
        assert!(!format!("{r1:?}").is_empty());
        let mut rset = HashSet::new();
        assert!(rset.insert(r1));

        let w1 = WriteCounter::with_count(vec![10u8], 1);
        let w2 = w1.clone();
        let w3 = WriteCounter::with_count(vec![10u8], 2);
        let w4 = WriteCounter::with_count(vec![20u8], 1);
        assert_eq!(w1, w2);
        assert_ne!(w1, w3);
        assert_ne!(w1, w4);
        assert!(w1 < w3);
        assert!(w1 < w4);
        assert_eq!(w1.cmp(&w2), core::cmp::Ordering::Equal);
        assert!(!format!("{w1:?}").is_empty());
        let mut wset = HashSet::new();
        assert!(wset.insert(w1));

        let i1 = IoCounter::with_counts(vec![10u8], 1, 2);
        let i2 = i1.clone();
        let i3 = IoCounter::with_counts(vec![10u8], 2, 2);
        let i4 = IoCounter::with_counts(vec![10u8], 1, 3);
        let i5 = IoCounter::with_counts(vec![20u8], 1, 2);
        assert_eq!(i1, i2);
        assert_ne!(i1, i3);
        assert_ne!(i1, i4);
        assert_ne!(i1, i5);
        assert!(i1 < i3);
        assert!(i1 < i4);
        assert!(i1 < i5);
        assert_eq!(i1.cmp(&i2), core::cmp::Ordering::Equal);
        assert!(!format!("{i1:?}").is_empty());
        let mut iset = HashSet::new();
        assert!(iset.insert(i1));
    }
}
