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

//! RDF profile and shared engine for eunomia messages and management resources.

use std::sync::LazyLock;

use crate::eunomia::contexts::{EMBEDDED_CONTEXTS, EUNOMIA_NS};
use crate::rdf::engine::RdfEngine;
use crate::rdf::loader::RdfContextLoader;
use crate::rdf::profile::RdfProfile;

static EUNOMIA_ENGINE: LazyLock<RdfEngine> = LazyLock::new(EunomiaProfile::engine);

/// RDF profile of eunomia messages and management resources; the contexts are embedded, so they
/// are never fetched.
#[derive(Clone, Copy, Debug, Default)]
pub struct EunomiaProfile;

impl RdfProfile for EunomiaProfile {
    fn configure_loader(loader: &mut RdfContextLoader) {
        for &(url, doc) in EMBEDDED_CONTEXTS {
            loader
                .register_asset(url, doc)
                .expect("embedded context is valid JSON-LD");
        }
    }
}

impl EunomiaProfile {
    /// Creates an [`RdfEngine`] pre-configured with the embedded eunomia contexts.
    pub fn engine() -> RdfEngine {
        RdfEngine::with_profile::<Self>()
    }

    /// Process-wide eunomia engine.
    pub fn shared() -> &'static RdfEngine {
        &EUNOMIA_ENGINE
    }

    /// The full IRI a eunomia term expands to.
    pub fn term(term: &str) -> String {
        format!("{EUNOMIA_NS}{term}")
    }
}
