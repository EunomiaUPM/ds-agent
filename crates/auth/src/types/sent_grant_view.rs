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

use serde::Serialize;
use ymir_gnap::entities::sent_grant;
use ymir_gnap::grant_request::access::ResourceAccess;

/// A grant sent to a peer with what the peer granted, as the lists show it.
#[derive(Serialize, Debug, Clone)]
pub struct SentGrantView {
    #[serde(flatten)]
    pub grant: sent_grant::Model,
    pub granted: Option<Vec<ResourceAccess>>,
}
