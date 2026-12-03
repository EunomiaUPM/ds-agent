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

use ymir_config::traits::ConfigLoader;
use ymir_core::errors::Outcome;

use crate::config::ApplicationConfig;

/// Reads the whole ds-agent file, from which each agent takes its own section.
pub trait GlobalConfigLoader: ConfigLoader {
    fn global_load(env_file: &str) -> Outcome<ApplicationConfig> {
        ApplicationConfig::load(env_file)
    }
}

impl<T: ConfigLoader> GlobalConfigLoader for T {}
