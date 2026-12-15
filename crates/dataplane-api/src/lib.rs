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

//! The contract between transfer and whoever moves its data: the ten hooks, what they get, the
//! signals a data plane sends back and the `transfer.dataplane` extension point.
//!
//! A package that brings its own data plane depends only on this crate, as a policy package
//! depends only on `policy-api`.

// The tag names this crate as `::dataplane_api`, also from inside it.
extern crate self as dataplane_api;

pub mod entities;
pub mod extensions;
pub mod hooks;

/// The tag of the `transfer.dataplane` point.
pub use extensions_macros::dataplane;

/// What the tag expands to; not for direct use.
#[doc(hidden)]
pub mod __private {
    pub use async_trait::async_trait;
    pub use common::extensions::NativeDecl;
    pub use linkme;
    pub use serde_json;
}
