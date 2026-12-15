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

//! `policy.action`: actions and which action includes them (`read` is included in `use`).

use common::extensions::linkme::distributed_slice;
use common::extensions::NativeDecl;

/// An action such as `odrl:read`; tag its impl with `#[action("odrl:read", included_in = ..)]`.
pub trait ActionTrait: Send + Sync {
    fn included_in(&self) -> Option<&'static str>;
}

pub type ActionDecl = NativeDecl<dyn ActionTrait>;

#[distributed_slice]
pub static ACTIONS: [ActionDecl];
