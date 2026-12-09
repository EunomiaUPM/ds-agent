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

//! Cache of resolved JSON-LD contexts. Contexts are versioned documents that barely change, so
//! entries live long and a process fetches each one about once a day.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::RwLock;

use crate::rdf::loader::MetaVal;

/// Resolved contexts by URL, each valid for `ttl` after it was stored and bounded by `max_entries`.
#[derive(Clone, Debug)]
pub struct RdfContextCache {
    entries: Arc<RwLock<HashMap<String, (MetaVal, Instant)>>>,
    ttl: Duration,
    max_entries: usize,
}

impl Default for RdfContextCache {
    fn default() -> Self {
        Self::new(Self::DEFAULT_TTL)
    }
}

impl RdfContextCache {
    /// A day: long enough to fetch a context rarely, short enough to pick up a corrected one.
    pub const DEFAULT_TTL: Duration = Duration::from_secs(24 * 60 * 60);
    /// Hard cap on cached remote/local context documents to prevent unbounded memory growth.
    pub const DEFAULT_MAX_ENTRIES: usize = 256;

    pub fn new(ttl: Duration) -> Self {
        Self::with_capacity(ttl, Self::DEFAULT_MAX_ENTRIES)
    }

    pub fn with_capacity(ttl: Duration, max_entries: usize) -> Self {
        Self {
            entries: Arc::new(RwLock::new(HashMap::new())),
            ttl,
            max_entries: max_entries.max(1),
        }
    }

    /// The context for `url`, unless it was never stored or has expired.
    pub async fn get(&self, url: &str) -> Option<MetaVal> {
        let entries = self.entries.read().await;
        entries
            .get(url)
            .filter(|(_, stored_at)| stored_at.elapsed() < self.ttl)
            .map(|(doc, _)| doc.clone())
    }

    pub async fn put(&self, url: &str, doc: MetaVal) {
        let mut entries = self.entries.write().await;
        if !entries.contains_key(url) && entries.len() >= self.max_entries {
            let ttl = self.ttl;
            entries.retain(|_, (_, stored_at)| stored_at.elapsed() < ttl);
            if entries.len() >= self.max_entries {
                if let Some(oldest_key) = entries
                    .iter()
                    .min_by_key(|(_, (_, stored_at))| *stored_at)
                    .map(|(k, _)| k.clone())
                {
                    entries.remove(&oldest_key);
                }
            }
        }
        entries.insert(url.to_string(), (doc, Instant::now()));
    }

    pub async fn contains(&self, url: &str) -> bool {
        self.get(url).await.is_some()
    }
}
