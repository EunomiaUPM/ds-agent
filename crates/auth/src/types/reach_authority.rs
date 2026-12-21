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
use ymir_gnap::grant_request::interact::InteractStart;
use ymir_vc::types::VcTypeConfig;

/// Credential request to an authority; `auto` (by default) skips the manual steps.
#[derive(Serialize, Deserialize, Debug)]
pub struct ReachAuthority {
    pub id: String,
    pub nick: String,
    pub url: String,
    pub vc_type: VcTypeConfig,
    pub method: InteractStart,
    #[serde(default = "default_true")]
    pub auto: bool,
}

/// What `auto` and `requested` are when the request leaves them out, as the console sends them.
fn default_true() -> bool {
    true
}
