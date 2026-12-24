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

//! Workers that own what they consume, such as the receiving end of a queue.

use std::sync::Mutex;

use ymir_module_loader::BackgroundWorker;

/// What a module runs in the background.
pub type Workers = Vec<Box<dyn BackgroundWorker>>;

/// Handed over at the first `take`; a module publishes them from `&self`.
pub struct WorkersOnce(Mutex<Workers>);

impl WorkersOnce {
    pub fn new(workers: Workers) -> Self {
        Self(Mutex::new(workers))
    }

    /// Every worker the first time, none after.
    pub fn take(&self) -> Workers {
        std::mem::take(
            &mut *self
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}
