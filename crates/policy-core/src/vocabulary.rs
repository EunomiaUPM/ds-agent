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

//! The core vocabulary as the source: fixed for the life of the process.

use std::sync::Arc;

use policy_spi::entities::Vocabulary;
use policy_spi::services::vocabulary::VocabularySourceTrait;

pub struct CoreVocabulary {
    vocabulary: Arc<Vocabulary>,
}

impl CoreVocabulary {
    pub fn new(vocabulary: Vocabulary) -> Self {
        Self {
            vocabulary: Arc::new(vocabulary),
        }
    }
}

impl VocabularySourceTrait for CoreVocabulary {
    fn current(&self) -> Arc<Vocabulary> {
        self.vocabulary.clone()
    }
}
