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
use alloc::collections::VecDeque;
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::{cmp, fmt, mem};
#[cfg(feature = "std")]
use std::io;

use crate::error::static_io_err;
use crate::{ErrorKind, IoError, IoResult};

/// Enumeration of possible methods to seek within an I/O object.
///
/// Mirrors `std::io::SeekFrom` for `no_std` and `std` environments.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Hash)]
pub enum SeekFrom {
    /// Sets the offset to the provided number of bytes.
    Start(u64),
    /// Sets the offset to the size of this object plus the specified number of
    /// bytes.
    End(i64),
    /// Sets the offset to the current position plus the specified number of
    /// bytes.
    Current(i64),
}

#[cfg(feature = "std")]
impl From<io::SeekFrom> for SeekFrom {
    #[inline]
    fn from(pos: io::SeekFrom) -> Self {
        match pos {
            io::SeekFrom::Start(n) => Self::Start(n),
            io::SeekFrom::End(n) => Self::End(n),
            io::SeekFrom::Current(n) => Self::Current(n),
        }
    }
}

#[cfg(feature = "std")]
impl From<SeekFrom> for io::SeekFrom {
    #[inline]
    fn from(pos: SeekFrom) -> Self {
        match pos {
            SeekFrom::Start(n) => Self::Start(n),
            SeekFrom::End(n) => Self::End(n),
            SeekFrom::Current(n) => Self::Current(n),
        }
    }
}

#[inline]
pub(crate) fn checked_seek_pos(pos: &mut u64, len: u64, style: SeekFrom) -> IoResult<u64> {
    let (base_pos, offset) = match style {
        SeekFrom::Start(n) => {
            *pos = n;
            return Ok(n);
        }
        SeekFrom::End(n) => (len, n),
        SeekFrom::Current(n) => (*pos, n),
    };
    let new_pos = if offset >= 0 {
        base_pos.checked_add(offset.cast_unsigned())
    } else {
        base_pos.checked_sub(offset.wrapping_neg().cast_unsigned())
    };
    match new_pos {
        Some(n) => {
            *pos = n;
            Ok(*pos)
        }
        None => Err(static_io_err!(
            ErrorKind::InvalidInput,
            "invalid seek to a negative or overflowing position"
        )),
    }
}

#[cfg(feature = "alloc")]
struct RestoreStringGuard<'a> {
    dst: &'a mut String,
    raw: Option<Vec<u8>>,
    prefix_len: usize,
}

#[cfg(feature = "alloc")]
impl Drop for RestoreStringGuard<'_> {
    fn drop(&mut self) {
        if let Some(mut raw) = self.raw.take() {
            raw.truncate(self.prefix_len);
            *self.dst = String::from_utf8(raw).expect("original String prefix is valid UTF-8");
        }
    }
}

#[cfg(feature = "alloc")]
pub(crate) fn read_utf8_into<F>(buf: &mut String, read_fn: F) -> IoResult<usize>
where
    F: FnOnce(&mut Vec<u8>) -> IoResult<usize>,
{
    let prefix_len = buf.len();
    let raw = mem::take(buf).into_bytes();
    let mut guard = RestoreStringGuard {
        dst: buf,
        raw: Some(raw),
        prefix_len,
    };
    let res = read_fn(guard.raw.as_mut().expect("guard owns buffer"));
    let appended_utf8 =
        core::str::from_utf8(&guard.raw.as_ref().expect("guard owns buffer")[prefix_len..]);
    match appended_utf8 {
        Ok(_) => {
            let full = guard.raw.take().expect("guard owns buffer");
            *guard.dst =
                String::from_utf8(full).expect("prefix and appended slice are valid UTF-8");
            res
        }
        Err(_) => res.and_then(|_| {
            Err(static_io_err!(
                ErrorKind::InvalidData,
                "stream did not contain valid UTF-8"
            ))
        }),
    }
}

/// Byte-oriented input stream trait usable in `no_std` and `std` environments.
pub trait Read {
    /// Pulls some bytes from this source into `buf`, returning how many bytes
    /// were read.
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize>;

    /// Reads the exact number of bytes required to fill `buf`.
    fn read_exact(&mut self, mut buf: &mut [u8]) -> IoResult<()> {
        while !buf.is_empty() {
            match self.read(buf) {
                Ok(0) => {
                    return Err(static_io_err!(
                        ErrorKind::UnexpectedEof,
                        "failed to fill whole buffer"
                    ));
                }
                Ok(n) => {
                    if n > buf.len() {
                        return Err(static_io_err!(
                            ErrorKind::InvalidData,
                            "reader reported more bytes than requested buffer slice"
                        ));
                    }
                    buf = &mut buf[n..];
                }
                Err(ref e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Reads all bytes until EOF in this source, appending them to `buf`.
    #[cfg(feature = "alloc")]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        let mut appended = 0usize;
        let mut chunk = [0u8; 512];
        loop {
            match self.read(&mut chunk) {
                Ok(0) => return Ok(appended),
                Ok(n) => {
                    if n > chunk.len() {
                        return Err(static_io_err!(
                            ErrorKind::InvalidData,
                            "reader reported more bytes than requested buffer slice"
                        ));
                    }
                    buf.try_reserve(n)
                        .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
                    buf.extend_from_slice(&chunk[..n]);
                    appended = appended
                        .checked_add(n)
                        .ok_or_else(|| IoError::from_kind(ErrorKind::OutOfMemory))?;
                }
                Err(ref e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }

    /// Reads all bytes until EOF in this source, appending valid UTF-8 text to
    /// `buf`.
    ///
    /// Invalid UTF-8 leaves `buf` unchanged and returns
    /// [`ErrorKind::InvalidData`].
    #[cfg(feature = "alloc")]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        read_utf8_into(buf, |raw| self.read_to_end(raw))
    }

    /// Creates a "by reference" adapter for this instance of [`Read`].
    #[inline]
    fn by_ref(&mut self) -> &mut Self
    where
        Self: Sized,
    {
        self
    }

    /// Creates an adapter which reads at most `limit` bytes from this reader.
    #[inline]
    fn take(self, limit: u64) -> Take<Self>
    where
        Self: Sized,
    {
        Take { inner: self, limit }
    }
}

/// Reader adapter limiting the bytes read from an underlying reader.
///
/// Created by [`Read::take`].
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Take<T> {
    inner: T,
    limit: u64,
}

impl<T> Take<T> {
    /// Returns the number of bytes that can be read before this instance will
    /// return EOF.
    #[inline]
    pub const fn limit(&self) -> u64 {
        self.limit
    }

    /// Sets the number of bytes that can be read before this instance will
    /// return EOF.
    #[inline]
    pub fn set_limit(&mut self, limit: u64) {
        self.limit = limit;
    }

    /// Consumes the [`Take`], returning the wrapped reader.
    #[inline]
    pub fn into_inner(self) -> T {
        self.inner
    }

    /// Acquires an immutable reference to the underlying [`Read`] instance.
    #[inline]
    pub const fn get_ref(&self) -> &T {
        &self.inner
    }

    /// Acquires a mutable reference to the underlying [`Read`] instance.
    #[inline]
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.inner
    }
}

impl<T: Read> Read for Take<T> {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        if self.limit == 0 {
            return Ok(0);
        }
        let max = match usize::try_from(self.limit) {
            Ok(rem) => cmp::min(buf.len(), rem),
            Err(_) => buf.len(),
        };
        let n = self.inner.read(&mut buf[..max])?;
        if n > max {
            return Err(static_io_err!(
                ErrorKind::InvalidData,
                "inner reader reported more bytes than requested buffer slice"
            ));
        }
        self.limit -= n as u64;
        Ok(n)
    }
}

impl<T: BufRead> BufRead for Take<T> {
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        if self.limit == 0 {
            return Ok(&[]);
        }
        let buf = self.inner.fill_buf()?;
        let cap = match usize::try_from(self.limit) {
            Ok(rem) => cmp::min(buf.len(), rem),
            Err(_) => buf.len(),
        };
        Ok(&buf[..cap])
    }

    fn consume(&mut self, amt: usize) {
        let amt = match usize::try_from(self.limit) {
            Ok(rem) => cmp::min(amt, rem),
            Err(_) => amt,
        };
        self.limit -= amt as u64;
        self.inner.consume(amt);
    }
}

#[cfg(feature = "std")]
impl<T: io::Read> io::Read for Take<T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.limit == 0 {
            return Ok(0);
        }
        let max = match usize::try_from(self.limit) {
            Ok(rem) => cmp::min(buf.len(), rem),
            Err(_) => buf.len(),
        };
        let n = self.inner.read(&mut buf[..max])?;
        if n > max {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "inner reader reported more bytes than requested buffer slice",
            ));
        }
        self.limit -= n as u64;
        Ok(n)
    }
}

#[cfg(feature = "std")]
impl<T: io::BufRead> io::BufRead for Take<T> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.limit == 0 {
            return Ok(&[]);
        }
        let buf = self.inner.fill_buf()?;
        let cap = match usize::try_from(self.limit) {
            Ok(rem) => cmp::min(buf.len(), rem),
            Err(_) => buf.len(),
        };
        Ok(&buf[..cap])
    }

    fn consume(&mut self, amt: usize) {
        let amt = match usize::try_from(self.limit) {
            Ok(rem) => cmp::min(amt, rem),
            Err(_) => amt,
        };
        self.limit -= amt as u64;
        self.inner.consume(amt);
    }
}

/// Buffered byte-oriented input stream trait usable in `no_std` and `std`
/// environments.
pub trait BufRead: Read {
    /// Returns the contents of the internal buffer, filling it with more data
    /// from the inner reader if it is empty.
    fn fill_buf(&mut self) -> IoResult<&[u8]>;

    /// Tells this buffer that `amt` bytes have been consumed from the buffer.
    fn consume(&mut self, amt: usize);

    /// Reads all bytes into `buf` until the delimiter `byte` or EOF is reached.
    #[cfg(feature = "alloc")]
    fn read_until(&mut self, byte: u8, buf: &mut Vec<u8>) -> IoResult<usize> {
        let mut total = 0usize;
        loop {
            let (done, used) = {
                let available = match self.fill_buf() {
                    Ok(n) => n,
                    Err(ref e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                };
                match available.iter().position(|&b| b == byte) {
                    Some(i) => {
                        let used = i + 1;
                        buf.try_reserve(used)
                            .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
                        buf.extend_from_slice(&available[..used]);
                        (true, used)
                    }
                    None => {
                        let used = available.len();
                        if used > 0 {
                            buf.try_reserve(used)
                                .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
                            buf.extend_from_slice(available);
                        }
                        (false, used)
                    }
                }
            };
            self.consume(used);
            total = total
                .checked_add(used)
                .ok_or_else(|| IoError::from_kind(ErrorKind::OutOfMemory))?;
            if done || used == 0 {
                return Ok(total);
            }
        }
    }

    /// Skips all bytes until the delimiter `byte` or EOF is reached.
    fn skip_until(&mut self, byte: u8) -> IoResult<usize> {
        let mut total = 0usize;
        loop {
            let (done, used) = {
                let available = match self.fill_buf() {
                    Ok(n) => n,
                    Err(ref e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                };
                match available.iter().position(|&b| b == byte) {
                    Some(i) => (true, i + 1),
                    None => (false, available.len()),
                }
            };
            self.consume(used);
            total = total
                .checked_add(used)
                .ok_or_else(|| IoError::from_kind(ErrorKind::OutOfMemory))?;
            if done || used == 0 {
                return Ok(total);
            }
        }
    }

    /// Reads all bytes until a newline (`0x0A`) or EOF is reached, appending
    /// them to `buf`.
    #[cfg(feature = "alloc")]
    fn read_line(&mut self, buf: &mut String) -> IoResult<usize> {
        read_utf8_into(buf, |raw| self.read_until(b'\n', raw))
    }
}

/// Byte-oriented output stream trait usable in `no_std` and `std` environments.
pub trait Write {
    /// Writes a buffer into this writer, returning how many bytes were written.
    fn write(&mut self, buf: &[u8]) -> IoResult<usize>;

    /// Flushes this output stream, ensuring that all intermediately buffered
    /// contents reach their destination.
    fn flush(&mut self) -> IoResult<()>;

    /// Attempts to write an entire buffer into this writer.
    fn write_all(&mut self, mut buf: &[u8]) -> IoResult<()> {
        while !buf.is_empty() {
            match self.write(buf) {
                Ok(0) => {
                    return Err(static_io_err!(
                        ErrorKind::WriteZero,
                        "failed to write whole buffer"
                    ));
                }
                Ok(n) => {
                    if n > buf.len() {
                        return Err(static_io_err!(
                            ErrorKind::InvalidData,
                            "writer reported more bytes than provided buffer"
                        ));
                    }
                    buf = &buf[n..];
                }
                Err(ref e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Writes a formatted string into this writer, returning any error
    /// encountered.
    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> IoResult<()> {
        struct Adapter<'a, T: ?Sized + 'a> {
            inner: &'a mut T,
            error: IoResult<()>,
        }

        impl<T: Write + ?Sized> fmt::Write for Adapter<'_, T> {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                match self.inner.write_all(s.as_bytes()) {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        self.error = Err(e);
                        Err(fmt::Error)
                    }
                }
            }
        }

        let mut output = Adapter {
            inner: self,
            error: Ok(()),
        };
        match fmt::write(&mut output, args) {
            Ok(()) => Ok(()),
            Err(..) => {
                if output.error.is_err() {
                    output.error
                } else {
                    Err(static_io_err!(ErrorKind::Other, "formatter error"))
                }
            }
        }
    }

    /// Creates a "by reference" adapter for this instance of [`Write`].
    #[inline]
    fn by_ref(&mut self) -> &mut Self
    where
        Self: Sized,
    {
        self
    }
}

/// Cursor movement trait within a stream of bytes usable in `no_std` and `std`
/// environments.
pub trait Seek {
    /// Seeks to an offset, in bytes, in a stream.
    fn seek(&mut self, pos: SeekFrom) -> IoResult<u64>;

    /// Rewinds to the beginning of a stream.
    #[inline]
    fn rewind(&mut self) -> IoResult<()> {
        self.seek(SeekFrom::Start(0))?;
        Ok(())
    }

    /// Returns the current seek position from the start of the stream.
    #[inline]
    fn stream_position(&mut self) -> IoResult<u64> {
        self.seek(SeekFrom::Current(0))
    }
}

impl<R: Read + ?Sized> Read for &mut R {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        (**self).read(buf)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        (**self).read_exact(buf)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        (**self).read_to_end(buf)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        (**self).read_to_string(buf)
    }
}

impl<B: BufRead + ?Sized> BufRead for &mut B {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        (**self).fill_buf()
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        (**self).consume(amt);
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_until(&mut self, byte: u8, buf: &mut Vec<u8>) -> IoResult<usize> {
        (**self).read_until(byte, buf)
    }

    #[inline]
    fn skip_until(&mut self, byte: u8) -> IoResult<usize> {
        (**self).skip_until(byte)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_line(&mut self, buf: &mut String) -> IoResult<usize> {
        (**self).read_line(buf)
    }
}

impl<W: Write + ?Sized> Write for &mut W {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        (**self).write(buf)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        (**self).flush()
    }

    #[inline]
    fn write_all(&mut self, buf: &[u8]) -> IoResult<()> {
        (**self).write_all(buf)
    }

    #[inline]
    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> IoResult<()> {
        (**self).write_fmt(args)
    }
}

impl<S: Seek + ?Sized> Seek for &mut S {
    #[inline]
    fn seek(&mut self, pos: SeekFrom) -> IoResult<u64> {
        (**self).seek(pos)
    }

    #[inline]
    fn rewind(&mut self) -> IoResult<()> {
        (**self).rewind()
    }

    #[inline]
    fn stream_position(&mut self) -> IoResult<u64> {
        (**self).stream_position()
    }
}

#[cfg(feature = "alloc")]
impl<R: Read + ?Sized> Read for Box<R> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        (**self).read(buf)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        (**self).read_exact(buf)
    }

    #[inline]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        (**self).read_to_end(buf)
    }

    #[inline]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        (**self).read_to_string(buf)
    }
}

#[cfg(feature = "alloc")]
impl<B: BufRead + ?Sized> BufRead for Box<B> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        (**self).fill_buf()
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        (**self).consume(amt);
    }

    #[inline]
    fn read_until(&mut self, byte: u8, buf: &mut Vec<u8>) -> IoResult<usize> {
        (**self).read_until(byte, buf)
    }

    #[inline]
    fn skip_until(&mut self, byte: u8) -> IoResult<usize> {
        (**self).skip_until(byte)
    }

    #[inline]
    fn read_line(&mut self, buf: &mut String) -> IoResult<usize> {
        (**self).read_line(buf)
    }
}

#[cfg(feature = "alloc")]
impl<W: Write + ?Sized> Write for Box<W> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        (**self).write(buf)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        (**self).flush()
    }

    #[inline]
    fn write_all(&mut self, buf: &[u8]) -> IoResult<()> {
        (**self).write_all(buf)
    }

    #[inline]
    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> IoResult<()> {
        (**self).write_fmt(args)
    }
}

#[cfg(feature = "alloc")]
impl<S: Seek + ?Sized> Seek for Box<S> {
    #[inline]
    fn seek(&mut self, pos: SeekFrom) -> IoResult<u64> {
        (**self).seek(pos)
    }

    #[inline]
    fn rewind(&mut self) -> IoResult<()> {
        (**self).rewind()
    }

    #[inline]
    fn stream_position(&mut self) -> IoResult<u64> {
        (**self).stream_position()
    }
}

impl Read for &[u8] {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        let amt = cmp::min(buf.len(), self.len());
        let (a, b) = self.split_at(amt);
        buf[..amt].copy_from_slice(a);
        *self = b;
        Ok(amt)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        if buf.len() > self.len() {
            *self = &[];
            return Err(static_io_err!(
                ErrorKind::UnexpectedEof,
                "failed to fill whole buffer"
            ));
        }
        let (a, b) = self.split_at(buf.len());
        buf.copy_from_slice(a);
        *self = b;
        Ok(())
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        let len = self.len();
        if len > 0 {
            buf.try_reserve(len)
                .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
            buf.extend_from_slice(self);
            *self = &[];
        }
        Ok(len)
    }
}

impl BufRead for &[u8] {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        Ok(*self)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        *self = &self[cmp::min(amt, self.len())..];
    }
}

impl Write for &mut [u8] {
    #[inline]
    fn write(&mut self, data: &[u8]) -> IoResult<usize> {
        let amt = cmp::min(data.len(), self.len());
        let (a, b) = mem::take(self).split_at_mut(amt);
        a.copy_from_slice(&data[..amt]);
        *self = b;
        Ok(amt)
    }

    #[inline]
    fn write_all(&mut self, data: &[u8]) -> IoResult<()> {
        if self.write(data)? == data.len() {
            Ok(())
        } else {
            Err(static_io_err!(
                ErrorKind::WriteZero,
                "failed to write whole buffer"
            ))
        }
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

#[cfg(feature = "alloc")]
impl Write for Vec<u8> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        if !buf.is_empty() {
            self.try_reserve(buf.len())
                .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
            self.extend_from_slice(buf);
        }
        Ok(buf.len())
    }

    #[inline]
    fn write_all(&mut self, buf: &[u8]) -> IoResult<()> {
        self.write(buf)?;
        Ok(())
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

#[cfg(feature = "alloc")]
impl Read for VecDeque<u8> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        let (front, _) = self.as_slices();
        let n = cmp::min(buf.len(), front.len());
        buf[..n].copy_from_slice(&front[..n]);
        self.drain(..n);
        Ok(n)
    }
}

#[cfg(feature = "alloc")]
impl BufRead for VecDeque<u8> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        let (front, _) = self.as_slices();
        Ok(front)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        let amt = cmp::min(amt, self.len());
        self.drain(..amt);
    }
}

#[cfg(feature = "alloc")]
impl Write for VecDeque<u8> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        if !buf.is_empty() {
            self.try_reserve(buf.len())
                .map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
            self.extend(buf);
        }
        Ok(buf.len())
    }

    #[inline]
    fn write_all(&mut self, buf: &[u8]) -> IoResult<()> {
        self.write(buf)?;
        Ok(())
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

/// Adapter bridging any [`std::io`] stream into [`amplify_io`](crate)'s
/// `no_std`-compatible [`Read`], [`BufRead`], [`Write`], and [`Seek`] traits.
#[cfg(feature = "std")]
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub struct StdIo<T>(pub T);

#[cfg(feature = "std")]
impl<T> StdIo<T> {
    /// Wraps a `std::io` handle so it can be used with `amplify_io` traits.
    #[inline]
    pub const fn new(inner: T) -> Self {
        Self(inner)
    }

    /// Consumes the adapter, returning the underlying handle.
    #[inline]
    pub fn into_inner(self) -> T {
        self.0
    }

    /// Returns a shared reference to the underlying handle.
    #[inline]
    pub const fn get_ref(&self) -> &T {
        &self.0
    }

    /// Returns a mutable reference to the underlying handle.
    #[inline]
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

#[cfg(feature = "std")]
impl<T> From<T> for StdIo<T> {
    #[inline]
    fn from(inner: T) -> Self {
        Self(inner)
    }
}

#[cfg(feature = "std")]
impl<T> AsRef<T> for StdIo<T> {
    #[inline]
    fn as_ref(&self) -> &T {
        &self.0
    }
}

#[cfg(feature = "std")]
impl<T> AsMut<T> for StdIo<T> {
    #[inline]
    fn as_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

#[cfg(feature = "std")]
impl<T: io::Read> Read for StdIo<T> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        self.0.read(buf).map_err(IoError::from)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        self.0.read_exact(buf).map_err(IoError::from)
    }

    #[inline]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        self.0.read_to_end(buf).map_err(IoError::from)
    }

    #[inline]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        self.0.read_to_string(buf).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<T: io::BufRead> BufRead for StdIo<T> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        self.0.fill_buf().map_err(IoError::from)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        self.0.consume(amt);
    }

    #[inline]
    fn read_until(&mut self, byte: u8, buf: &mut Vec<u8>) -> IoResult<usize> {
        self.0.read_until(byte, buf).map_err(IoError::from)
    }

    #[inline]
    fn skip_until(&mut self, byte: u8) -> IoResult<usize> {
        self.0.skip_until(byte).map_err(IoError::from)
    }

    #[inline]
    fn read_line(&mut self, buf: &mut String) -> IoResult<usize> {
        self.0.read_line(buf).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<T: io::Write> Write for StdIo<T> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        self.0.write(buf).map_err(IoError::from)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        self.0.flush().map_err(IoError::from)
    }

    #[inline]
    fn write_all(&mut self, buf: &[u8]) -> IoResult<()> {
        self.0.write_all(buf).map_err(IoError::from)
    }

    #[inline]
    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> IoResult<()> {
        self.0.write_fmt(args).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<T: io::Seek> Seek for StdIo<T> {
    #[inline]
    fn seek(&mut self, pos: SeekFrom) -> IoResult<u64> {
        self.0.seek(pos.into()).map_err(IoError::from)
    }

    #[inline]
    fn rewind(&mut self) -> IoResult<()> {
        self.0.rewind().map_err(IoError::from)
    }

    #[inline]
    fn stream_position(&mut self) -> IoResult<u64> {
        self.0.stream_position().map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<T: io::Read> io::Read for StdIo<T> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }

    #[inline]
    fn read_vectored(&mut self, bufs: &mut [io::IoSliceMut<'_>]) -> io::Result<usize> {
        self.0.read_vectored(bufs)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.0.read_exact(buf)
    }

    #[inline]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> io::Result<usize> {
        self.0.read_to_end(buf)
    }

    #[inline]
    fn read_to_string(&mut self, buf: &mut String) -> io::Result<usize> {
        self.0.read_to_string(buf)
    }
}

#[cfg(feature = "std")]
impl<T: io::BufRead> io::BufRead for StdIo<T> {
    #[inline]
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.0.fill_buf()
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        self.0.consume(amt);
    }
}

#[cfg(feature = "std")]
impl<T: io::Write> io::Write for StdIo<T> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    #[inline]
    fn write_vectored(&mut self, bufs: &[io::IoSlice<'_>]) -> io::Result<usize> {
        self.0.write_vectored(bufs)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }

    #[inline]
    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        self.0.write_all(buf)
    }

    #[inline]
    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> io::Result<()> {
        self.0.write_fmt(args)
    }
}

#[cfg(feature = "std")]
impl<T: io::Seek> io::Seek for StdIo<T> {
    #[inline]
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        self.0.seek(pos)
    }

    #[inline]
    fn rewind(&mut self) -> io::Result<()> {
        self.0.rewind()
    }

    #[inline]
    fn stream_position(&mut self) -> io::Result<u64> {
        self.0.stream_position()
    }
}

#[cfg(feature = "std")]
macro_rules! impl_read_via_std {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl Read for $ty {
                #[inline]
                fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
                    io::Read::read(self, buf).map_err(IoError::from)
                }

                #[inline]
                fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
                    io::Read::read_exact(self, buf).map_err(IoError::from)
                }

                #[inline]
                fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
                    io::Read::read_to_end(self, buf).map_err(IoError::from)
                }

                #[inline]
                fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
                    io::Read::read_to_string(self, buf).map_err(IoError::from)
                }
            }
        )+
    };
}

#[cfg(feature = "std")]
macro_rules! impl_write_via_std {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl Write for $ty {
                #[inline]
                fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
                    io::Write::write(self, buf).map_err(IoError::from)
                }

                #[inline]
                fn flush(&mut self) -> IoResult<()> {
                    io::Write::flush(self).map_err(IoError::from)
                }

                #[inline]
                fn write_all(&mut self, buf: &[u8]) -> IoResult<()> {
                    io::Write::write_all(self, buf).map_err(IoError::from)
                }

                #[inline]
                fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> IoResult<()> {
                    io::Write::write_fmt(self, args).map_err(IoError::from)
                }
            }
        )+
    };
}

#[cfg(feature = "std")]
macro_rules! impl_seek_via_std {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl Seek for $ty {
                #[inline]
                fn seek(&mut self, pos: SeekFrom) -> IoResult<u64> {
                    io::Seek::seek(self, pos.into()).map_err(IoError::from)
                }

                #[inline]
                fn rewind(&mut self) -> IoResult<()> {
                    io::Seek::rewind(self).map_err(IoError::from)
                }

                #[inline]
                fn stream_position(&mut self) -> IoResult<u64> {
                    io::Seek::stream_position(self).map_err(IoError::from)
                }
            }
        )+
    };
}

#[cfg(feature = "std")]
impl_read_via_std!(
    std::fs::File,
    &std::fs::File,
    std::net::TcpStream,
    &std::net::TcpStream,
    io::Empty,
    io::Repeat,
    io::Stdin,
    &io::Stdin,
    io::StdinLock<'_>,
    io::PipeReader,
    &io::PipeReader,
);

#[cfg(all(feature = "std", unix))]
impl_read_via_std!(
    std::os::unix::net::UnixStream,
    &std::os::unix::net::UnixStream
);

#[cfg(feature = "std")]
impl_write_via_std!(
    std::fs::File,
    &std::fs::File,
    std::net::TcpStream,
    &std::net::TcpStream,
    io::Sink,
    io::Stdout,
    &io::Stdout,
    io::StdoutLock<'_>,
    io::Stderr,
    &io::Stderr,
    io::StderrLock<'_>,
    io::PipeWriter,
    &io::PipeWriter,
);

#[cfg(all(feature = "std", unix))]
impl_write_via_std!(
    std::os::unix::net::UnixStream,
    &std::os::unix::net::UnixStream
);

#[cfg(feature = "std")]
impl_seek_via_std!(std::fs::File, &std::fs::File, io::Empty);

#[cfg(feature = "std")]
impl BufRead for io::Empty {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        Ok(&[])
    }

    #[inline]
    fn consume(&mut self, _amt: usize) {}
}

#[cfg(feature = "std")]
impl BufRead for io::StdinLock<'_> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        io::BufRead::fill_buf(self).map_err(IoError::from)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        io::BufRead::consume(self, amt);
    }
}

#[cfg(feature = "std")]
impl<T: AsRef<[u8]>> Read for io::Cursor<T> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        io::Read::read(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        io::Read::read_exact(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        io::Read::read_to_end(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        io::Read::read_to_string(self, buf).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<T: AsRef<[u8]>> BufRead for io::Cursor<T> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        io::BufRead::fill_buf(self).map_err(IoError::from)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        io::BufRead::consume(self, amt);
    }
}

#[cfg(feature = "std")]
impl<T: AsRef<[u8]>> Seek for io::Cursor<T> {
    #[inline]
    fn seek(&mut self, pos: SeekFrom) -> IoResult<u64> {
        io::Seek::seek(self, pos.into()).map_err(IoError::from)
    }

    #[inline]
    fn stream_position(&mut self) -> IoResult<u64> {
        io::Seek::stream_position(self).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl Write for io::Cursor<Vec<u8>> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        io::Write::write(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        io::Write::flush(self).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl Write for io::Cursor<&mut Vec<u8>> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        io::Write::write(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        io::Write::flush(self).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl Write for io::Cursor<&mut [u8]> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        io::Write::write(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        io::Write::flush(self).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl Write for io::Cursor<Box<[u8]>> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        io::Write::write(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        io::Write::flush(self).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<T: io::Read> Read for io::Take<T> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        io::Read::read(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        io::Read::read_exact(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        io::Read::read_to_end(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        io::Read::read_to_string(self, buf).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<T: io::BufRead> BufRead for io::Take<T> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        io::BufRead::fill_buf(self).map_err(IoError::from)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        io::BufRead::consume(self, amt);
    }
}

#[cfg(feature = "std")]
impl<R: io::Read + ?Sized> Read for io::BufReader<R> {
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        io::Read::read(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn read_exact(&mut self, buf: &mut [u8]) -> IoResult<()> {
        io::Read::read_exact(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> IoResult<usize> {
        io::Read::read_to_end(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn read_to_string(&mut self, buf: &mut String) -> IoResult<usize> {
        io::Read::read_to_string(self, buf).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<R: io::Read + ?Sized> BufRead for io::BufReader<R> {
    #[inline]
    fn fill_buf(&mut self) -> IoResult<&[u8]> {
        io::BufRead::fill_buf(self).map_err(IoError::from)
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        io::BufRead::consume(self, amt);
    }
}

#[cfg(feature = "std")]
impl<R: io::Seek + ?Sized> Seek for io::BufReader<R> {
    #[inline]
    fn seek(&mut self, pos: SeekFrom) -> IoResult<u64> {
        io::Seek::seek(self, pos.into()).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<W: io::Write + ?Sized> Write for io::BufWriter<W> {
    #[inline]
    fn write(&mut self, buf: &[u8]) -> IoResult<usize> {
        io::Write::write(self, buf).map_err(IoError::from)
    }

    #[inline]
    fn flush(&mut self) -> IoResult<()> {
        io::Write::flush(self).map_err(IoError::from)
    }

    #[inline]
    fn write_all(&mut self, buf: &[u8]) -> IoResult<()> {
        io::Write::write_all(self, buf).map_err(IoError::from)
    }
}

#[cfg(feature = "std")]
impl<W: io::Write + io::Seek + ?Sized> Seek for io::BufWriter<W> {
    #[inline]
    fn seek(&mut self, pos: SeekFrom) -> IoResult<u64> {
        io::Seek::seek(self, pos.into()).map_err(IoError::from)
    }
}
