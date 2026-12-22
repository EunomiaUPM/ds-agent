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

//! Core actions. Contract: `use` covers everything and `read` is included in it. Governance:
//! `negotiate` includes `discover`, so granting negotiation also lets the peer see the resource.

use policy_api::action;
use policy_api::extensions::ActionTrait;

/// Any use of the asset.
#[derive(Default)]
pub struct Use;

#[action("odrl:use")]
impl ActionTrait for Use {}

/// Reading the data of the asset.
#[derive(Default)]
pub struct Read;

#[action("odrl:read", included_in = "odrl:use")]
impl ActionTrait for Read {}

/// Seeing the asset in a catalog.
#[derive(Default)]
pub struct Discover;

#[action(
    "eunomia:discover",
    included_in = "eunomia:negotiate",
    family = "governance"
)]
impl ActionTrait for Discover {}

/// Asking for an agreement over the asset.
#[derive(Default)]
pub struct Negotiate;

#[action("eunomia:negotiate", family = "governance")]
impl ActionTrait for Negotiate {}
