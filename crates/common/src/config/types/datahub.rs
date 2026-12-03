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

use serde::{Deserialize, Serialize};
use ymir_config::types::HostConfig;

use crate::config::types::traits::DatahubConfigTrait;
use ymir_core::secret::Secret;

/// Datahub the catalog reads from when `is_datahub` is set.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DatahubConfig {
    pub host: HostConfig,
    pub token: Secret<String>,
}

impl DatahubConfigTrait for DatahubConfig {
    fn datahub(&self) -> &DatahubConfig {
        self
    }
}
