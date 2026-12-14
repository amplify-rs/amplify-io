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

use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::rc::Rc;
#[cfg(target_has_atomic = "ptr")]
use alloc::sync::Arc;
use core::cell::{Ref, RefMut};
#[cfg(feature = "std")]
use std::sync::{MutexGuard, RwLockReadGuard, RwLockWriteGuard};

/// A trait for types that can provide a reference to a [`VecDeque`].
pub trait AsDequeRef<T> {
    /// Returns a reference to the underlying [`VecDeque`].
    fn as_deque_ref(&self) -> &VecDeque<T>;
}

/// A trait for types that can provide a mutable reference to a [`VecDeque`].
///
/// Note that implementations for Copy-on-Write / shared smart pointers
/// ([`Rc`], `Arc`, and [`Cow`]) may clone the entire underlying [`VecDeque`]
/// when [`AsDequeMut::as_deque_mut`] is called while the buffer is shared or
/// borrowed.
pub trait AsDequeMut<T>: AsDequeRef<T> {
    /// Returns a mutable reference to the underlying [`VecDeque`].
    ///
    /// For [`Rc`], `Arc`, and [`Cow`], this performs Copy-on-Write cloning
    /// via [`Rc::make_mut`], `Arc::make_mut`, or [`Cow::to_mut`] if the
    /// buffer is not uniquely owned.
    fn as_deque_mut(&mut self) -> &mut VecDeque<T>;
}

impl<T> AsDequeRef<T> for VecDeque<T> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self
    }
}

impl<T> AsDequeMut<T> for VecDeque<T> {
    #[inline]
    fn as_deque_mut(&mut self) -> &mut VecDeque<T> {
        self
    }
}

impl<T, D> AsDequeRef<T> for &D
where
    D: AsDequeRef<T> + ?Sized,
{
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        (**self).as_deque_ref()
    }
}

impl<T, D> AsDequeRef<T> for &mut D
where
    D: AsDequeRef<T> + ?Sized,
{
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        (**self).as_deque_ref()
    }
}

impl<T, D> AsDequeMut<T> for &mut D
where
    D: AsDequeMut<T> + ?Sized,
{
    #[inline]
    fn as_deque_mut(&mut self) -> &mut VecDeque<T> {
        (**self).as_deque_mut()
    }
}

impl<T> AsDequeRef<T> for Box<VecDeque<T>> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self.as_ref()
    }
}

impl<T> AsDequeMut<T> for Box<VecDeque<T>> {
    #[inline]
    fn as_deque_mut(&mut self) -> &mut VecDeque<T> {
        self.as_mut()
    }
}

impl<T> AsDequeRef<T> for Rc<VecDeque<T>> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self.as_ref()
    }
}

/// Calls [`Rc::make_mut`], cloning the entire [`VecDeque`] if shared.
impl<T: Clone> AsDequeMut<T> for Rc<VecDeque<T>> {
    #[inline]
    fn as_deque_mut(&mut self) -> &mut VecDeque<T> {
        Rc::make_mut(self)
    }
}

#[cfg(target_has_atomic = "ptr")]
impl<T> AsDequeRef<T> for Arc<VecDeque<T>> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self.as_ref()
    }
}

/// Calls [`Arc::make_mut`], cloning the entire [`VecDeque`] if shared.
#[cfg(target_has_atomic = "ptr")]
impl<T: Clone> AsDequeMut<T> for Arc<VecDeque<T>> {
    #[inline]
    fn as_deque_mut(&mut self) -> &mut VecDeque<T> {
        Arc::make_mut(self)
    }
}

impl<T: Clone> AsDequeRef<T> for Cow<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self.as_ref()
    }
}

/// Calls [`Cow::to_mut`], cloning the entire [`VecDeque`] if borrowed.
impl<T: Clone> AsDequeMut<T> for Cow<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_mut(&mut self) -> &mut VecDeque<T> {
        self.to_mut()
    }
}

impl<T> AsDequeRef<T> for Ref<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self
    }
}

impl<T> AsDequeRef<T> for RefMut<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self
    }
}

impl<T> AsDequeMut<T> for RefMut<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_mut(&mut self) -> &mut VecDeque<T> {
        self
    }
}

#[cfg(feature = "std")]
impl<T> AsDequeRef<T> for MutexGuard<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self
    }
}

#[cfg(feature = "std")]
impl<T> AsDequeMut<T> for MutexGuard<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_mut(&mut self) -> &mut VecDeque<T> {
        self
    }
}

#[cfg(feature = "std")]
impl<T> AsDequeRef<T> for RwLockReadGuard<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self
    }
}

#[cfg(feature = "std")]
impl<T> AsDequeRef<T> for RwLockWriteGuard<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_ref(&self) -> &VecDeque<T> {
        self
    }
}

#[cfg(feature = "std")]
impl<T> AsDequeMut<T> for RwLockWriteGuard<'_, VecDeque<T>> {
    #[inline]
    fn as_deque_mut(&mut self) -> &mut VecDeque<T> {
        self
    }
}
