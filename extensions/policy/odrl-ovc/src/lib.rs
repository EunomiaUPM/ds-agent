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

//! Extension package: Gaia-X's OVC profile. A rule may ask for a claim of a credential the
//! assignee holds (`ovc:constraint`, `ovc:refinement`); linked into the image, it is on.

pub mod claims;
pub mod forms;

policy_api::vocabulary!(
    "ovc",
    include_str!("../profile.yaml"),
    "Conditions on the claims of verifiable credentials (Gaia-X ODRL VC profile)."
);
