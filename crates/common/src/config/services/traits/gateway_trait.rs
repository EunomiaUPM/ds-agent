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

use crate::config::types::min_known_config::MinKnownConfig;
use ymir_config::traits::{CommonConfigTrait, ConfigLoader};

/// What the gateway reads from its config: the address of every agent it proxies.
pub trait GatewayConfigTrait: ConfigLoader + CommonConfigTrait {
    fn ssi_auth(&self) -> &MinKnownConfig;
    fn transfer(&self) -> &MinKnownConfig;
    fn contracts(&self) -> &MinKnownConfig;
    fn catalog(&self) -> &MinKnownConfig;
    /// `is_production` flag of the gateway section; nothing reads it today.
    fn is_production(&self) -> bool;
    /// Whether the catalog is backed by a datahub.
    fn is_catalog_datahub(&self) -> bool;
    /// Whether discovery may fetch documents from loopback, private or reserved addresses.
    fn discovery_allow_private_egress(&self) -> bool;
}
