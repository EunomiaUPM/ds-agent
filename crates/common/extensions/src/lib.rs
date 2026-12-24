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

//! The registry of interchangeable code pieces: declared by each owning crate, contributed by
//! tags (`extensions-macros`), frozen once at boot and read-only afterwards.
//!
//! It knows nothing about operators or rules. Each owning crate freezes its own typed points with
//! a [`Freezer`], which applies `replaces`, builds the pieces and gathers every [`Finding`]; a
//! finding of severity error stops the boot. Tests build tables by hand with [`Table::of`].
//!
//! ```rust,ignore
//! let mut freezer = Freezer::new(ExtensionContext::new(root, sections), config.extensions);
//! let operators: Table<dyn OperatorTrait> = freezer.table("policy.operator", OPERATORS.iter());
//! let catalogue = freezer.finish()?;   // every finding at once
//! ```

pub mod catalogue;
pub mod config;
pub mod context;
pub mod findings;
pub mod freezer;
pub mod http;
pub mod native;
pub mod setup;
pub mod table;

use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use ymir_core::errors::Outcome;

pub use catalogue::{Catalogue, CatalogueEntry, Package};
pub use config::{DataPlaneConfig, DataPlaneModality, ExtensionsConfig, GrpcExtensionConfig};
pub use context::ExtensionContext;
pub use findings::{Finding, FindingCode, Severity};
pub use freezer::Freezer;
pub use native::NativeDecl;
pub use setup::ExtensionsModule;
pub use table::{Entry, Table};

/// The distributed slices the tags write into.
pub use linkme;

/// The tags of the flow points; the policy tags come from `policy-spi`.
pub use extensions_macros::{checkpoint, rule, rules};

/// The crates of ds-agent itself: what they register is core, always on.
const CORE_CRATES: &[&str] = &[
    "common-extensions",
    "common-flow",
    "policy-spi",
    "policy-core",
    "policy-engine",
    "catalog_agent",
    "negotiation_agent",
    "transfer_agent",
    "dataplane",
    "monolith",
    "connector",
    "auth",
    "keystore",
    "bff",
];

/// Who brings a piece: ds-agent itself or a package linked into the image.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Origin {
    Core,
    Package { name: String, version: String },
}

impl Origin {
    /// Core for a ds-agent crate, a package otherwise.
    pub fn of(crate_name: &str, crate_version: &str) -> Self {
        if CORE_CRATES.contains(&crate_name) {
            Self::Core
        } else {
            Self::Package {
                name: crate_name.to_string(),
                version: crate_version.to_string(),
            }
        }
    }
}

impl Display for Origin {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Core => f.write_str("core"),
            Self::Package { name, version } => write!(f, "{name}@{version}"),
        }
    }
}

/// How a piece is made; for whoever uses it there is no difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Modality {
    Native,
    Grpc,
    Dps,
}

/// What a declaration says about itself before it is built.
#[derive(Debug, Clone)]
pub struct DeclMeta {
    pub key: String,
    pub crate_name: &'static str,
    pub crate_version: &'static str,
    pub modality: Modality,
    /// Takes the place of the core piece with the same key.
    pub replaces: bool,
    pub description: &'static str,
    /// Point-specific facts for the catalogue: needs, accepts, stage, phase...
    pub details: Value,
}

/// One declaration of a piece for a point whose pieces are `T`.
pub trait DeclTrait<T: ?Sized>: Send + Sync {
    fn meta(&self) -> DeclMeta;

    /// Builds the piece once, at freeze time.
    fn build(&self, cx: &ExtensionContext) -> Outcome<Arc<T>>;
}

#[cfg(test)]
mod tests;
