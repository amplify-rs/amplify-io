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

//! Zero-dependency I/O adapters, byte counters, stream splitting, and
//! deque-backed cursor helpers.
//!
//! With the `alloc` feature enabled, [`AsDequeRef`] and [`AsDequeMut`] provide
//! generic access to [`alloc::collections::VecDeque`] buffers.
//!
//! With the default `std` feature enabled, the crate additionally provides:
//!
//! - [`IoError`]: cloneable, comparable, hashable wrapper around
//!   [`std::io::Error`].
//! - [`SplitIo`], [`SplitIoError`], [`JoinIoError`], [`StreamReader`],
//!   [`StreamWriter`], and [`IoPair`]: splitting and rejoining bidirectional
//!   streams and pairing independent reader/writer handles.
//! - [`NullIo`], [`ReadCounter`], [`WriteCounter`], and [`IoCounter`]: no-op
//!   and byte-counting I/O adapters.
//! - [`CursorDeque`]: [`std::io::Cursor`]-like wrapper over any
//!   [`AsDequeRef<u8>`] / [`AsDequeMut<u8>`] buffer.

#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Re-export of `alloc` for `no_std` callers.
#[cfg(feature = "alloc")]
pub extern crate alloc;

#[cfg(feature = "alloc")]
mod deques;
#[cfg(feature = "alloc")]
pub use deques::{AsDequeMut, AsDequeRef};

#[cfg(feature = "std")]
mod counter;
#[cfg(feature = "std")]
mod cursor_deque;
#[cfg(feature = "std")]
mod split;
#[cfg(feature = "std")]
mod error;

#[cfg(feature = "std")]
pub use counter::{IoCounter, NullIo, ReadCounter, WriteCounter};
#[cfg(feature = "std")]
pub use cursor_deque::CursorDeque;
#[cfg(feature = "std")]
pub use split::{IoPair, JoinIoError, SplitIo, SplitIoError, StreamReader, StreamWriter};
#[cfg(feature = "std")]
pub use error::IoError;
