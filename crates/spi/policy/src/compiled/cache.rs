/*
 * Copyright (C) 2026 - Universidad Politécnica de Madrid - UPM
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <https://www.gnu.org/licenses/>.
 */

//! Compiled policies by kind, id and version, so a policy is not read and compiled per request.
//! Bounded: past its capacity the least recently used entry goes.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use crate::compiled::policy::CompiledPolicy;

/// What identifies a compiled policy; an agreement never changes, so its version is fixed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub kind: &'static str,
    pub id: String,
    pub version: String,
}

/// The entries and their order of use, oldest first.
type Entries<T> = (HashMap<CacheKey, Arc<T>>, VecDeque<CacheKey>);

/// Contracts by default; the catalog keeps its compiled governance in one of its own.
pub struct CompiledCache<T = CompiledPolicy> {
    capacity: usize,
    inner: Mutex<Entries<T>>,
}

impl<T> CompiledCache<T> {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            inner: Mutex::new((HashMap::new(), VecDeque::new())),
        }
    }

    pub fn get(&self, key: &CacheKey) -> Option<Arc<T>> {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let found = inner.0.get(key).cloned()?;
        Self::touch(&mut inner.1, key);
        Some(found)
    }

    pub fn insert(&self, key: CacheKey, policy: Arc<T>) {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        if inner.0.insert(key.clone(), policy).is_some() {
            Self::touch(&mut inner.1, &key);
            return;
        }
        inner.1.push_back(key);
        while inner.1.len() > self.capacity {
            if let Some(oldest) = inner.1.pop_front() {
                inner.0.remove(&oldest);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.inner.lock().unwrap_or_else(|p| p.into_inner()).0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn touch(order: &mut VecDeque<CacheKey>, key: &CacheKey) {
        if let Some(at) = order.iter().position(|k| k == key) {
            if let Some(k) = order.remove(at) {
                order.push_back(k);
            }
        }
    }
}
