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

//! Zero-dependency I/O traits, error wrappers, cursors, byte counters, and
//! stream splitting helpers for `no_std` and `std` environments.
//!
//! - **Core (`default-features = false`)**: [`traits::Read`],
//!   [`traits::BufRead`], [`traits::Write`], [`traits::Seek`],
//!   [`traits::SeekFrom`], [`traits::Take`], [`ErrorKind`], [`StaticIoError`],
//!   [`IoError`], [`IoResult`], [`Cursor`], [`NullIo`], [`Repeat`], [`repeat`],
//!   [`ReadCounter`], [`WriteCounter`], [`IoCounter`], [`IoPair`], and
//!   [`JoinIoError`].
//! - **`alloc` feature**: adds `AsDequeRef`, `AsDequeMut`, `CursorDeque`,
//!   growable [`Cursor`] / `Vec<u8>` / `VecDeque<u8>` writers, custom
//!   `IoError::new` payloads, and bulk read helpers (`read_to_end`,
//!   `read_to_string`, `read_until`, `read_line`).
//! - **`std` feature (default)**: adds `std::io` trait and error conversions,
//!   `StdIo`, `SplitIo`, `SplitIoError`, `StreamReader`, and `StreamWriter`.
//!
//! The `no_std` byte-stream traits live in [`traits`] rather than at the crate
//! root so glob-importing `amplify_io::*` alongside `std::io::{Read, Write}`
//! never causes trait-method ambiguity.

#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Re-export of `alloc` for `no_std` callers.
#[cfg(feature = "alloc")]
pub extern crate alloc;

mod counter;
mod cursor;
mod error;
mod split;
/// `no_std`-compatible byte-stream traits (`Read`, `BufRead`, `Write`, `Seek`,
/// `SeekFrom`, `Take`) and `StdIo` adapter.
pub mod traits;

#[cfg(feature = "alloc")]
mod cursor_deque;
#[cfg(feature = "alloc")]
mod deques;

pub use counter::{IoCounter, NullIo, ReadCounter, Repeat, WriteCounter, repeat};
pub use cursor::Cursor;
#[cfg(feature = "alloc")]
pub use cursor_deque::CursorDeque;
#[cfg(feature = "alloc")]
pub use deques::{AsDequeMut, AsDequeRef};
pub use error::{ErrorKind, IoError, IoResult, StaticIoError};
pub use split::{IoPair, JoinIoError};
#[cfg(feature = "std")]
pub use split::{SplitIo, SplitIoError, StreamReader, StreamWriter};
#[cfg(feature = "std")]
pub use traits::StdIo;
