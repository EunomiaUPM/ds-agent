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

//! An ordered set of rules over one subject, grouped into stages.
//!
//! A stage accumulates every failure; the next stage runs only if the previous
//! one passed, so a rule never sees state an earlier rule already rejected.

use std::borrow::Cow;

use crate::validation::rule::Rule;
use crate::validation::violation::{codes, violation, Path, Violations};

/// Rules over one subject, run in stages.
pub struct Validator<S> {
    stages: Vec<Vec<Box<dyn Rule<S> + Send + Sync>>>,
}

impl<S> Default for Validator<S> {
    fn default() -> Self {
        Self {
            stages: vec![Vec::new()],
        }
    }
}

impl<S> Rule<S> for Validator<S> {
    fn check(&self, subject: &S) -> Result<(), Violations> {
        self.validate(subject)
    }
}

impl<S> Validator<S> {
    /// Validator with one empty stage.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a rule to the current stage.
    pub fn rule(mut self, rule: impl Rule<S> + 'static) -> Self {
        self.stages
            .last_mut()
            .expect("a validator always has a stage")
            .push(Box::new(rule));
        self
    }

    /// Open a new stage: what follows runs only if everything so far passed.
    pub fn then(mut self) -> Self {
        self.stages.push(Vec::new());
        self
    }

    /// Assert a boolean condition over the subject in the current stage.
    pub fn ensure(
        self,
        path: impl Into<Path>,
        message: impl Into<Cow<'static, str>>,
        predicate: impl Fn(&S) -> bool + Send + Sync + 'static,
    ) -> Self {
        let p = path.into();
        let msg = message.into();
        self.rule(move |s: &S| {
            if predicate(s) {
                Ok(())
            } else {
                Err(violation(p.clone(), codes::NOT_ALLOWED, msg.clone()))
            }
        })
    }

    /// Ensure an extracted string is a valid URN (`urn:…`).
    pub fn ensure_urn(
        self,
        path: impl Into<Path>,
        extractor: impl Fn(&S) -> Option<&str> + Send + Sync + 'static,
    ) -> Self {
        let p = path.into();
        self.rule(move |s: &S| match extractor(s) {
            Some(val) if val.starts_with("urn:") => Ok(()),
            Some(_) => Err(violation(
                p.clone(),
                codes::MALFORMED,
                "must be a valid URN",
            )),
            None => Err(violation(p.clone(), codes::MISSING, "field is required")),
        })
    }

    /// Ensure an extracted string field is present and not blank.
    pub fn ensure_not_empty(
        self,
        path: impl Into<Path>,
        extractor: impl Fn(&S) -> Option<&str> + Send + Sync + 'static,
    ) -> Self {
        let p = path.into();
        self.rule(move |s: &S| match extractor(s) {
            Some(val) if !val.trim().is_empty() => Ok(()),
            _ => Err(violation(p.clone(), codes::MISSING, "field is required")),
        })
    }

    /// Ensure an extracted string is a valid absolute HTTP or HTTPS URL.
    pub fn ensure_http_url(
        self,
        path: impl Into<Path>,
        extractor: impl Fn(&S) -> Option<&str> + Send + Sync + 'static,
    ) -> Self {
        let p = path.into();
        self.rule(move |s: &S| match extractor(s) {
            Some(val) if !val.trim().is_empty() => match url::Url::parse(val.trim()) {
                Ok(parsed)
                    if matches!(parsed.scheme(), "http" | "https") && parsed.host().is_some() =>
                {
                    Ok(())
                }
                _ => Err(violation(
                    p.clone(),
                    codes::MALFORMED,
                    "must be a valid HTTP or HTTPS URL",
                )),
            },
            _ => Err(violation(p.clone(), codes::MISSING, "field is required")),
        })
    }

    /// Conditionally run a rule when a predicate holds.
    pub fn when(
        self,
        predicate: impl Fn(&S) -> bool + Send + Sync + 'static,
        rule: impl Rule<S> + 'static,
    ) -> Self {
        self.rule(
            move |s: &S| {
                if predicate(s) {
                    rule.check(s)
                } else {
                    Ok(())
                }
            },
        )
    }

    /// Focus validation onto a nested subfield with a path prefix.
    pub fn field<T: 'static>(
        self,
        prefix: &'static str,
        extractor: impl Fn(&S) -> &T + Send + Sync + 'static,
        sub: Validator<T>,
    ) -> Self {
        self.rule(move |s: &S| {
            let target = extractor(s);
            sub.validate(target).map_err(|vs| vs.with_prefix(prefix))
        })
    }

    /// Focus validation onto an optional nested subfield if present.
    pub fn field_opt<T: 'static>(
        self,
        prefix: &'static str,
        extractor: impl Fn(&S) -> Option<&T> + Send + Sync + 'static,
        sub: Validator<T>,
    ) -> Self {
        self.rule(move |s: &S| {
            if let Some(target) = extractor(s) {
                sub.validate(target).map_err(|vs| vs.with_prefix(prefix))
            } else {
                Ok(())
            }
        })
    }

    /// Validate each element of a collection with an indexed path prefix.
    pub fn each<T: 'static>(
        self,
        prefix: &'static str,
        extractor: impl Fn(&S) -> &[T] + Send + Sync + 'static,
        item_validator: Validator<T>,
    ) -> Self {
        self.rule(move |s: &S| {
            let mut all = Violations::new();
            for (i, item) in extractor(s).iter().enumerate() {
                if let Err(vs) = item_validator.validate(item) {
                    let idx_prefix = format!("{prefix}[{i}]");
                    all.extend(vs.with_prefix(&idx_prefix));
                }
            }
            all.into_result()
        })
    }

    /// Merge stages from another validator into this one.
    pub fn merge(mut self, other: Validator<S>) -> Self {
        let max_len = std::cmp::max(self.stages.len(), other.stages.len());
        self.stages.resize_with(max_len, Vec::new);
        for (i, stage) in other.stages.into_iter().enumerate() {
            self.stages[i].extend(stage);
        }
        self
    }

    /// Runs every stage in order and stops at the first one that fails.
    pub fn validate(&self, subject: &S) -> Result<(), Violations> {
        for stage in &self.stages {
            let mut found = Violations::new();
            for rule in stage {
                if let Err(v) = rule.check(subject) {
                    found.extend(v);
                }
            }
            if !found.is_empty() {
                return Err(found);
            }
        }
        Ok(())
    }
}
