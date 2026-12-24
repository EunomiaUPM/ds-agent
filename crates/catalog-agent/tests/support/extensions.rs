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

//! The extension points frozen as at boot, with our engine deciding.

use std::sync::Arc;

use chrono::TimeDelta;
use common_extensions::{ExtensionContext, ExtensionsConfig};
use policy_core::FrozenExtensions;
use policy_engine::PolicyEngine;

pub struct TestExtensions;

impl TestExtensions {
    pub fn frozen() -> FrozenExtensions {
        FrozenExtensions::freeze(
            ExtensionContext::bare(),
            ExtensionsConfig::default(),
            |tables| Arc::new(PolicyEngine::new(tables)),
        )
        .map(|frozen| frozen.with_max_duration(TimeDelta::days(365)))
        .expect("the linked pieces freeze")
    }
}
