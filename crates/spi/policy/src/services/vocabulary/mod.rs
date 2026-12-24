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

//! Where the vocabulary in force comes from. Without a Hub it is the core vocabulary; the Hub's
//! edge client will implement this port and swap versions as it syncs.

pub mod service;

use std::sync::Arc;

use crate::entities::Vocabulary;

#[mockall::automock]
pub trait VocabularySourceTrait: Send + Sync {
    /// The vocabulary new policies compile against.
    fn current(&self) -> Arc<Vocabulary>;
}
