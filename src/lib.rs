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
//! Enable `alloc` for deque access or `std` (the default) for the full API.
//! With both features disabled this crate exports no items.

#![cfg_attr(
    feature = "alloc",
    doc = "
[`AsDequeRef`] and [`AsDequeMut`] provide shared and mutable access to
[`alloc::collections::VecDeque`] buffers.
"
)]
#![cfg_attr(
    feature = "std",
    doc = "
- [`IoError`] wraps [`std::io::Error`] with cloning, comparison and hashing.
- [`SplitIo`] splits streams into [`StreamReader`] and [`StreamWriter`] handles.
  [`SplitIoError`] and [`JoinIoError`] preserve handles on failure. [`IoPair`]
  combines independent handles.
- [`ReadCounter`], [`WriteCounter`] and [`IoCounter`] count transfers through
  the adapter. [`NullIo`] provides a no-op endpoint.
- [`CursorDeque`] provides a seekable cursor over a deque. Use
  [`CursorDeque::with_write_limit`] when input determines the write position.
"
)]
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
pub use error::IoError;
#[cfg(feature = "std")]
pub use split::{IoPair, JoinIoError, SplitIo, SplitIoError, StreamReader, StreamWriter};
