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

//! The terms a policy may use: what the Vocabulary Hub serves, or the profiles shipped in the
//! image. Read from alexandria `OdrlProfile`s; only actions and left operands are closed, ODRL
//! operators are always admitted.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use ymir_core::errors::{Errors, Outcome};

use crate::entities::ValueKind;

#[derive(Debug, Clone, PartialEq)]
pub struct Vocabulary {
    /// The profiles and their versions, as an agreement records them: `id@version`.
    version: String,
    title: Option<String>,
    /// Admits any term: for tests and for profiles whose rules are `open`.
    open: bool,
    namespaces: Vec<(String, String)>,
    terms: BTreeMap<String, VocabularyTerm>,
}

/// A term by its key (`odrl:use`, `eth:trainModel`), with what an editor shows of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyTerm {
    pub key: String,
    pub kind: TermKind,
    pub enforcement: Enforcement,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub included_in: Option<String>,
    /// Left operands: the kind of value they are compared with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_kind: Option<ValueKind>,
    /// Left operands: the operators they take; none said is any.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub operators: Vec<String>,
    /// Left operands: the values the profile proposes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TermKind {
    Action,
    LeftOperand,
    RightOperand,
    /// Other kinds of the profile language, which no policy names as an action or operand.
    #[serde(other)]
    Other,
}

/// Whether something checks the term. A piece in the image always makes it checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Enforcement {
    /// A piece evaluates it; with none in the image, policies may not use it.
    #[default]
    Technical,
    /// Published and signed, never evaluated: only obligations and prohibitions may use it.
    Declarative,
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
    #[serde(default)]
    title: BTreeMap<String, String>,
    /// The namespace of the profile's own terms, when it declares several.
    #[serde(default)]
    term_prefix: Option<String>,
}

#[derive(Deserialize, Default)]
struct Adopted {
    #[serde(default)]
    actions: Vec<AdoptedTerm>,
    #[serde(default)]
    left_operands: Vec<AdoptedTerm>,
}

/// A bare CURIE or one with its signature.
#[derive(Deserialize)]
#[serde(untagged)]
enum AdoptedTerm {
    Bare(String),
    Signed {
        term: String,
        #[serde(default)]
        signature: Signature,
        #[serde(default)]
        enforcement: Enforcement,
    },
}

#[derive(Deserialize, Default)]
struct Signature {
    #[serde(default)]
    operators: Vec<String>,
    datatype: Option<String>,
    value_kind: Option<String>,
    #[serde(default)]
    values: Vec<String>,
    scheme: Option<String>,
}

#[derive(Deserialize)]
struct Term {
    id: String,
    kind: TermKind,
    #[serde(default)]
    label: BTreeMap<String, String>,
    #[serde(default)]
    definition: BTreeMap<String, String>,
    included_in: Option<String>,
    #[serde(default)]
    signature: Signature,
    #[serde(default)]
    in_scheme: Vec<String>,
    #[serde(default)]
    enforcement: Enforcement,
}

impl Signature {
    /// The kind of value it asks for, from its datatype or its `value_kind`.
    fn kind(&self) -> Option<ValueKind> {
        let local = |t: &str| t.rsplit([':', '#', '/']).next().map(str::to_string);
        match self.datatype.as_deref().and_then(local).as_deref() {
            Some("boolean") => Some(ValueKind::Bool),
            Some("dateTime" | "date") => Some(ValueKind::DateTime),
            Some("duration") => Some(ValueKind::Duration),
            Some("integer" | "decimal" | "double" | "float") => Some(ValueKind::Number),
            Some(_) => Some(ValueKind::Text),
            None => (self.value_kind.as_deref() == Some("iri")).then_some(ValueKind::Concept),
        }
    }
}

impl VocabularyTerm {
    fn new(key: String, kind: TermKind, enforcement: Enforcement) -> Self {
        Self {
            key,
            kind,
            enforcement,
            label: None,
            definition: None,
            included_in: None,
            value_kind: None,
            operators: Vec::new(),
            values: Vec::new(),
        }
    }

    fn signed(mut self, signature: &Signature) -> Self {
        self.value_kind = signature.kind();
        self.operators = signature
            .operators
            .iter()
            .map(|o| match o.contains(':') {
                true => o.clone(),
                false => format!("odrl:{o}"),
            })
            .collect();
        self.values = signature.values.clone();
        self
    }

    /// Whether the profile lets it be compared with `operator`.
    pub fn takes(&self, operator: &str) -> bool {
        self.operators.is_empty() || self.operators.iter().any(|o| o == operator)
    }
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
            title: None,
            open: true,
            namespaces: Vec::new(),
            terms: BTreeMap::new(),
        }
    }

    /// The `OdrlProfile` of a profile source. Its terms keep the CURIE the profile gives them.
    pub fn read(yaml: &str) -> Outcome<Self> {
        let profile: Profile = serde_norway::from_str(yaml)
            .map_err(|e| Errors::parse(format!("vocabulary profile: {e}")))?;
        let prefix = profile
            .profile
            .term_prefix
            .clone()
            .or_else(|| profile.namespaces.keys().next().cloned())
            .unwrap_or_default();
        let own = |id: &str| format!("{prefix}:{id}");
        let adopted = |kind: TermKind, terms: &[AdoptedTerm]| -> Vec<VocabularyTerm> {
            terms
                .iter()
                .map(|t| match t {
                    AdoptedTerm::Bare(term) => {
                        VocabularyTerm::new(term.clone(), kind, Enforcement::Technical)
                    }
                    AdoptedTerm::Signed {
                        term,
                        signature,
                        enforcement,
                    } => VocabularyTerm::new(term.clone(), kind, *enforcement).signed(signature),
                })
                .collect()
        };
        let mut terms = adopted(TermKind::Action, &profile.adopted.actions);
        terms.extend(adopted(
            TermKind::LeftOperand,
            &profile.adopted.left_operands,
        ));
        for term in &profile.terms {
            let mut own_term = VocabularyTerm::new(own(&term.id), term.kind, term.enforcement)
                .signed(&term.signature);
            own_term.label = Self::text(&term.label);
            own_term.definition = Self::text(&term.definition);
            own_term.included_in = term.included_in.clone();
            if let Some(scheme) = &term.signature.scheme {
                own_term.values = profile
                    .terms
                    .iter()
                    .filter(|t| t.in_scheme.contains(scheme))
                    .map(|t| own(&t.id))
                    .collect();
            }
            terms.push(own_term);
        }
        Ok(Self {
            version: format!("{}@{}", profile.profile.id, profile.profile.version),
            title: Self::text(&profile.profile.title),
            open: false,
            namespaces: profile.namespaces.into_iter().collect(),
            terms: terms.into_iter().map(|t| (t.key.clone(), t)).collect(),
        })
    }

    /// The English text, or the only one there is.
    fn text(texts: &BTreeMap<String, String>) -> Option<String> {
        texts.get("en").or_else(|| texts.values().next()).cloned()
    }

    /// These terms and those of `other`; a term both have stays as it is here.
    pub fn with(mut self, other: &Self) -> Self {
        self.version = format!("{} {}", self.version, other.version);
        self.open |= other.open;
        self.namespaces.extend(other.namespaces.iter().cloned());
        for (key, term) in &other.terms {
            self.terms
                .entry(key.clone())
                .or_insert_with(|| term.clone());
        }
        self
    }

    /// Also admits these left operands: the ones configured gRPC services measure, until the
    /// Hub's vocabulary carries them.
    pub fn with_left_operands(mut self, keys: impl IntoIterator<Item = String>) -> Self {
        for key in keys {
            self.terms.entry(key.clone()).or_insert_with(|| {
                VocabularyTerm::new(key, TermKind::LeftOperand, Enforcement::Technical)
            });
        }
        self
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    /// Prefix and namespace of its terms.
    pub fn namespaces(&self) -> &Vec<(String, String)> {
        &self.namespaces
    }

    pub fn admits_action(&self, key: &str) -> bool {
        self.open || self.is(key, TermKind::Action)
    }

    pub fn admits_left_operand(&self, key: &str) -> bool {
        self.open || self.is(key, TermKind::LeftOperand)
    }

    pub fn term(&self, key: &str) -> Option<&VocabularyTerm> {
        self.terms.get(key)
    }

    /// Whether the profile says nothing checks this term.
    pub fn is_declarative(&self, key: &str) -> bool {
        self.term(key)
            .is_some_and(|t| t.enforcement == Enforcement::Declarative)
    }

    pub fn actions(&self) -> impl Iterator<Item = &String> {
        self.of(TermKind::Action)
    }

    pub fn left_operands(&self) -> impl Iterator<Item = &String> {
        self.of(TermKind::LeftOperand)
    }

    /// What the extensions catalogue tells an editor about this profile.
    pub fn describe(&self) -> Json {
        json!({
            "version": self.version,
            "title": self.title,
            "namespaces": self.namespaces.iter().cloned().collect::<BTreeMap<_, _>>(),
            "terms": self.terms.values().collect::<Vec<_>>(),
        })
    }

    fn is(&self, key: &str, kind: TermKind) -> bool {
        self.term(key).is_some_and(|t| t.kind == kind)
    }

    fn of(&self, kind: TermKind) -> impl Iterator<Item = &String> {
        self.terms
            .values()
            .filter(move |t| t.kind == kind)
            .map(|t| &t.key)
    }
}
