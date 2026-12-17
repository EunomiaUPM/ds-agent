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

//! `policy.vocabulary`: the ODRL profiles of the image, the core one and those of its packages.
//! A package brings its terms as a profile in YAML and registers it with `vocabulary!`.

use std::sync::LazyLock;

use common::extensions::linkme::{self, distributed_slice};
use common::extensions::{DeclTrait, ExtensionContext, NativeDecl};

use crate::entities::Vocabulary;

pub type VocabularyDecl = NativeDecl<Vocabulary>;

#[distributed_slice]
pub static VOCABULARIES: [VocabularyDecl];

#[distributed_slice(VOCABULARIES)]
#[linkme(crate = linkme)]
static CORE: VocabularyDecl = NativeDecl {
    key: "eunomia",
    crate_name: env!("CARGO_PKG_NAME"),
    crate_version: env!("CARGO_PKG_VERSION"),
    replaces: false,
    description: "The terms ds-agent evaluates and those it only publishes.",
    details: || Vocabulary::core().describe(),
    build: |_| Ok(std::sync::Arc::new(Vocabulary::core())),
};

/// Registers the profile of a package: `vocabulary!("eth", include_str!("../profile.yaml"), "..")`.
#[macro_export]
macro_rules! vocabulary {
    ($key:literal, $yaml:expr, $description:literal) => {
        #[::policy_api::__private::linkme::distributed_slice(
            ::policy_api::extensions::VOCABULARIES
        )]
        #[linkme(crate = ::policy_api::__private::linkme)]
        static PACKAGE_VOCABULARY: ::policy_api::extensions::VocabularyDecl =
            ::policy_api::__private::NativeDecl {
                key: $key,
                crate_name: ::core::env!("CARGO_PKG_NAME"),
                crate_version: ::core::env!("CARGO_PKG_VERSION"),
                replaces: false,
                description: $description,
                details: || {
                    ::policy_api::entities::Vocabulary::read($yaml)
                        .map(|v| v.describe())
                        .unwrap_or_default()
                },
                build: |_| {
                    ::policy_api::entities::Vocabulary::read($yaml).map(::std::sync::Arc::new)
                },
            };
    };
}

/// Prefix and namespace of every profile of the image: how a key is written short.
static NAMESPACES: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    VOCABULARIES
        .iter()
        .filter_map(|decl| decl.build(&ExtensionContext::bare()).ok())
        .flat_map(|v| v.namespaces().clone())
        .collect()
});

/// The namespaces the linked profiles declare.
pub struct LinkedNamespaces;

impl LinkedNamespaces {
    pub fn all() -> &'static [(String, String)] {
        &NAMESPACES
    }
}
