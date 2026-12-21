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

//! The JSONPath a claim is named with: members, indexes and wildcards. Prefixed names
//! (`$.credentialSubject.gx:vatID`), which RFC 9535 does not admit, are what the profile uses.

use std::fmt::{self, Display, Formatter};

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
enum Step {
    Member(String),
    Index(usize),
    All,
}

/// A path already checked; filters and recursive descent are refused.
#[derive(Debug, Clone, PartialEq)]
pub struct ClaimPath {
    written: String,
    steps: Vec<Step>,
}

impl ClaimPath {
    pub fn parse(written: &str) -> Result<Self, String> {
        let bad = |why: &str| format!("{written} is not a path to a claim: {why}");
        let mut rest = written
            .strip_prefix('$')
            .ok_or_else(|| bad("it starts with $"))?;
        let mut steps = Vec::new();
        while !rest.is_empty() {
            let (step, after) = if let Some(inside) = rest.strip_prefix('[') {
                let (inside, after) = inside.split_once(']').ok_or_else(|| bad("a [ has no ]"))?;
                (
                    Self::bracket(inside).ok_or_else(|| bad("only ['name'], [n] and [*]"))?,
                    after,
                )
            } else if let Some(name) = rest.strip_prefix('.') {
                let end = name.find(['.', '[']).unwrap_or(name.len());
                let (name, after) = name.split_at(end);
                match name {
                    "" => return Err(bad("a name is missing")),
                    "*" => (Step::All, after),
                    name => (Step::Member(name.to_string()), after),
                }
            } else {
                return Err(bad("a step starts with . or ["));
            };
            steps.push(step);
            rest = after;
        }
        if steps.is_empty() {
            return Err(bad("it names no claim"));
        }
        Ok(Self {
            written: written.to_string(),
            steps,
        })
    }

    fn bracket(inside: &str) -> Option<Step> {
        let quoted = ['\'', '"']
            .into_iter()
            .find_map(|q| inside.strip_prefix(q).and_then(|name| name.strip_suffix(q)));
        match quoted {
            Some(name) if !name.is_empty() => Some(Step::Member(name.to_string())),
            Some(_) => None,
            None if inside == "*" => Some(Step::All),
            None => inside.parse().ok().map(Step::Index),
        }
    }

    /// What the path names in `credential`. A member is looked for in each item of a list, and a
    /// claim with several values gives each of them.
    pub fn select<'a>(&self, credential: &'a Value) -> Vec<&'a Value> {
        let mut found = vec![credential];
        for step in &self.steps {
            found = found
                .into_iter()
                .flat_map(|at| Self::follow(step, at))
                .collect();
        }
        found.into_iter().flat_map(Self::items).collect()
    }

    fn follow<'a>(step: &Step, at: &'a Value) -> Vec<&'a Value> {
        match (step, at) {
            (Step::Member(name), at) => Self::items(at)
                .into_iter()
                .filter_map(|item| item.get(name))
                .collect(),
            (Step::Index(n), at) => at.get(*n).into_iter().collect(),
            (Step::All, Value::Object(members)) => members.values().collect(),
            (Step::All, at) => Self::items(at),
        }
    }

    fn items(value: &Value) -> Vec<&Value> {
        match value {
            Value::Array(items) => items.iter().collect(),
            Value::Null => Vec::new(),
            one => vec![one],
        }
    }
}

impl Display for ClaimPath {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.written)
    }
}
