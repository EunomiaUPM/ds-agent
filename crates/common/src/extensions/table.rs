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

//! The frozen entries of one extension point, by key; read-only and lock-free.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;

use crate::extensions::catalogue::CatalogueEntry;
use crate::extensions::{Modality, Origin};

/// One frozen piece and what the catalogue says about it.
pub struct Entry<T: ?Sized> {
    pub meta: CatalogueEntry,
    pub piece: Arc<T>,
}

/// The frozen entries of one point, ordered by key (never by link order).
pub struct Table<T: ?Sized> {
    point: &'static str,
    entries: BTreeMap<String, Entry<T>>,
}

impl<T: ?Sized> Table<T> {
    pub(crate) fn new(point: &'static str) -> Self {
        Self {
            point,
            entries: BTreeMap::new(),
        }
    }

    pub(crate) fn insert(&mut self, entry: Entry<T>) {
        self.entries.insert(entry.meta.key.clone(), entry);
    }

    /// A table built by hand, as core native pieces; for tests and tools.
    pub fn of(point: &'static str, pieces: Vec<(&str, Arc<T>)>) -> Self {
        let mut table = Self::new(point);
        for (key, piece) in pieces {
            table.insert(Entry {
                meta: CatalogueEntry {
                    point,
                    key: key.to_string(),
                    origin: Origin::Core,
                    modality: Modality::Native,
                    replaces: None,
                    description: String::new(),
                    details: Value::Null,
                },
                piece,
            });
        }
        table
    }

    pub fn point(&self) -> &'static str {
        self.point
    }

    pub fn get(&self, key: &str) -> Option<&Arc<T>> {
        self.entries.get(key).map(|e| &e.piece)
    }

    pub fn entry(&self, key: &str) -> Option<&Entry<T>> {
        self.entries.get(key)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry<T>> {
        self.entries.values()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
