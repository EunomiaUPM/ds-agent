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

//! The declaration a tag writes for a native piece: plain data, so it fits in a `linkme` list.

use std::sync::Arc;

use serde_json::Value;
use ymir_core::errors::Outcome;

use crate::extensions::context::ExtensionContext;
use crate::extensions::{DeclMeta, DeclTrait, Modality};

/// A native piece of a point whose pieces are `T`, as `#[operator]` and its siblings write it.
pub struct NativeDecl<T: ?Sized + 'static> {
    pub key: &'static str,
    pub crate_name: &'static str,
    pub crate_version: &'static str,
    pub replaces: bool,
    pub description: &'static str,
    pub details: fn() -> Value,
    pub build: fn(&ExtensionContext) -> Outcome<Arc<T>>,
}

impl<T: ?Sized + 'static> DeclTrait<T> for NativeDecl<T> {
    fn meta(&self) -> DeclMeta {
        DeclMeta {
            key: self.key.to_string(),
            crate_name: self.crate_name,
            crate_version: self.crate_version,
            modality: Modality::Native,
            replaces: self.replaces,
            description: self.description,
            details: (self.details)(),
        }
    }

    fn build(&self, cx: &ExtensionContext) -> Outcome<Arc<T>> {
        (self.build)(cx)
    }
}
