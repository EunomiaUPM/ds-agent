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

//! The flow runner and idempotent flows, split by behaviour.

use common_validation::registry::{Origin, RegistryKey};
use common_validation::{Stage, ValidationRegistry, Validator};

mod checkpoint;
mod error;
mod idempotency;
mod runner;

/// Test shorthand: adds a core rule for `key` (`ValidationRegistry::with` is only visible inside
/// common-validation's own tests).
trait WithRule<K, S> {
    fn with(self, key: K, stage: Stage, validator: Validator<S>) -> Self;
}

impl<K: RegistryKey, S: 'static> WithRule<K, S> for ValidationRegistry<K, S> {
    fn with(self, key: K, stage: Stage, validator: Validator<S>) -> Self {
        self.register(key, stage, validator, Origin::Core);
        self
    }
}
