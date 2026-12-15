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

//! The terms a policy may use: what the Vocabulary Hub serves, or the core vocabulary shipped
//! with the connector. Read from an alexandria `OdrlProfile`; only actions and left operands are
//! closed, ODRL operators are always admitted.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use ymir_core::errors::{Errors, Outcome};

use crate::odrl::Vocab;

#[derive(Debug, Clone, PartialEq)]
pub struct Vocabulary {
    /// The profile and its version, as an agreement records it: `id@version`.
    version: String,
    /// Admits any term: for tests and for profiles whose rules are `open`.
    open: bool,
    actions: BTreeSet<String>,
    left_operands: BTreeSet<String>,
}

#[derive(Deserialize)]
struct Profile {
    profile: Header,
    #[serde(default)]
    namespaces: BTreeMap<String, String>,
    #[serde(default)]
    adopted: Adopted,
    #[serde(default)]
    terms: Vec<Term>,
}

#[derive(Deserialize)]
struct Header {
    id: String,
    version: String,
}

#[derive(Deserialize, Default)]
struct Adopted {
    #[serde(default)]
    actions: Vec<String>,
    #[serde(default)]
    left_operands: Vec<AdoptedOperand>,
}

/// A bare CURIE or one with its signature.
#[derive(Deserialize)]
#[serde(untagged)]
enum AdoptedOperand {
    Bare(String),
    Signed { term: String },
}

#[derive(Deserialize)]
struct Term {
    id: String,
    kind: String,
}

impl Vocabulary {
    /// The core vocabulary shipped in `common/assets/eunomia`.
    pub fn core() -> Self {
        Self::read(common::eunomia::EUNOMIA_ODRL_PROFILE).expect("the core vocabulary is valid")
    }

    /// Admits every term.
    pub fn open() -> Self {
        Self {
            version: "open".into(),
            open: true,
            actions: BTreeSet::new(),
            left_operands: BTreeSet::new(),
        }
    }

    /// The first `OdrlProfile` of a profile source.
    pub fn read(yaml: &str) -> Outcome<Self> {
        let profile: Profile = serde_norway::from_str(yaml)
            .map_err(|e| Errors::parse(format!("vocabulary profile: {e}")))?;
        let prefix = profile
            .namespaces
            .keys()
            .next()
            .cloned()
            .unwrap_or_default();
        let key = |curie: &str| Self::key(&profile.namespaces, curie);
        let own = |id: &str| key(&format!("{prefix}:{id}"));
        let mut actions: BTreeSet<String> =
            profile.adopted.actions.iter().map(|a| key(a)).collect();
        let mut left_operands: BTreeSet<String> = profile
            .adopted
            .left_operands
            .iter()
            .map(|o| match o {
                AdoptedOperand::Bare(term) | AdoptedOperand::Signed { term } => key(term),
            })
            .collect();
        for term in &profile.terms {
            match term.kind.as_str() {
                "action" => actions.insert(own(&term.id)),
                "left_operand" => left_operands.insert(own(&term.id)),
                _ => false,
            };
        }
        Ok(Self {
            version: format!("{}@{}", profile.profile.id, profile.profile.version),
            open: false,
            actions,
            left_operands,
        })
    }

    /// The compact key a CURIE of the profile has in the registry (`odrl:use`, `eunomia:x`).
    fn key(namespaces: &BTreeMap<String, String>, curie: &str) -> String {
        let iri = match curie.split_once(':') {
            Some(("odrl", local)) => format!("{}{local}", Vocab::ODRL),
            Some((prefix, local)) => namespaces
                .get(prefix)
                .map(|ns| format!("{ns}{local}"))
                .unwrap_or_else(|| curie.to_string()),
            None => curie.to_string(),
        };
        Vocab::key(&iri)
    }

    /// Also admits these left operands: the ones configured gRPC services measure, until the
    /// Hub's vocabulary carries them.
    pub fn with_left_operands(mut self, keys: impl IntoIterator<Item = String>) -> Self {
        self.left_operands.extend(keys);
        self
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn admits_action(&self, key: &str) -> bool {
        self.open || self.actions.contains(key)
    }

    pub fn admits_left_operand(&self, key: &str) -> bool {
        self.open || self.left_operands.contains(key)
    }

    pub fn actions(&self) -> impl Iterator<Item = &String> {
        self.actions.iter()
    }

    pub fn left_operands(&self) -> impl Iterator<Item = &String> {
        self.left_operands.iter()
    }
}
