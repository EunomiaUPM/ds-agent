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

//! Secret values.
//!
//! A [`SecretString`] wraps a [`SecretSource`] that describes how a credential
//! value is supplied (`Plain` or `Base64`). Both variants accept
//! `{{__PARAM__}}` instance placeholders as well as `{{__RUNTIME_SECRET_{/key}__}}`
//! references resolved at runtime through the `keystore` service (which backs
//! secrets with HashiCorp Vault automatically when Vault is enabled).

use crate::TemplateString;
use serde::{Deserialize, Serialize};

/// Describes where a secret credential is stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "content")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SecretSource {
    /// Inline value or `{{__RUNTIME_SECRET_{/key}__}}` keystore reference.
    Plain(TemplateString),
    /// Base64-encoded value stored inline.
    Base64(TemplateString),
}

/// An opaque credential value.
///
/// The underlying [`SecretSource`] says how the value is written; the dataplane reads it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecretString {
    #[serde(flatten)]
    pub source: SecretSource,
}
