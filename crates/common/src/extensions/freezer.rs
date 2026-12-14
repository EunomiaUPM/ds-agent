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

//! Turns declarations into frozen tables: resolves `replaces`, builds pieces, keeps findings.

use std::collections::BTreeMap;

use ymir_core::errors::{Errors, Outcome};

use crate::extensions::catalogue::{Catalogue, CatalogueEntry};
use crate::extensions::config::ExtensionsConfig;
use crate::extensions::context::ExtensionContext;
use crate::extensions::findings::{Finding, FindingCode};
use crate::extensions::table::{Entry, Table};
use crate::extensions::{DeclMeta, DeclTrait, Origin};

/// One per freeze: every point goes through it, then `finish` says whether the pod may start.
pub struct Freezer {
    cx: ExtensionContext,
    config: ExtensionsConfig,
    findings: Vec<Finding>,
    catalogue: Catalogue,
}

impl Freezer {
    pub fn new(cx: ExtensionContext, config: ExtensionsConfig) -> Self {
        Self {
            cx,
            config,
            findings: Vec::new(),
            catalogue: Catalogue::default(),
        }
    }

    pub fn context(&self) -> &ExtensionContext {
        &self.cx
    }

    pub fn config(&self) -> &ExtensionsConfig {
        &self.config
    }

    /// The table of `point` from its declarations; problems become findings, never panics.
    pub fn table<'a, T: ?Sized + 'a, D: DeclTrait<T> + 'a>(
        &mut self,
        point: &'static str,
        decls: impl IntoIterator<Item = &'a D>,
    ) -> Table<T> {
        self.table_with(point, decls, Vec::new())
    }

    /// Like `table`, plus entries that come from no tag (gRPC services from the configuration).
    pub fn table_with<'a, T: ?Sized + 'a, D: DeclTrait<T> + 'a>(
        &mut self,
        point: &'static str,
        decls: impl IntoIterator<Item = &'a D>,
        extra: Vec<Box<dyn DeclTrait<T>>>,
    ) -> Table<T> {
        let mut by_key: BTreeMap<String, Vec<(DeclMeta, &dyn DeclTrait<T>)>> = BTreeMap::new();
        for decl in decls {
            let decl: &dyn DeclTrait<T> = decl;
            by_key
                .entry(decl.meta().key)
                .or_default()
                .push((decl.meta(), decl));
        }
        for decl in &extra {
            by_key
                .entry(decl.meta().key)
                .or_default()
                .push((decl.meta(), decl.as_ref()));
        }
        let mut table = Table::new(point);
        for (key, group) in by_key {
            if let Some((meta, decl, replaced)) = self.choose(point, &key, group) {
                self.build(point, &mut table, meta, decl, replaced);
            }
        }
        table
    }

    /// Adds a finding about entries of several points, such as a rule against its checkpoint.
    pub fn finding(&mut self, finding: Finding) {
        self.findings.push(finding);
    }

    /// Every error at once, or the catalogue with the notices.
    pub fn finish(mut self) -> Result<Catalogue, Vec<Finding>> {
        if self.findings.iter().any(Finding::is_error) {
            return Err(self.findings);
        }
        self.catalogue.findings.append(&mut self.findings);
        Ok(self.catalogue)
    }

    /// The findings of a failed freeze as the boot error.
    pub fn into_boot_error(findings: Vec<Finding>) -> Errors {
        let lines: Vec<String> = findings.iter().map(Finding::to_string).collect();
        Errors::crazy(format!(
            "extension registry did not freeze:\n  {}",
            lines.join("\n  ")
        ))
    }

    /// The one piece a key keeps: the plain one, or the one that explicitly replaces it.
    fn choose<'d, T: ?Sized>(
        &mut self,
        point: &'static str,
        key: &str,
        group: Vec<(DeclMeta, &'d dyn DeclTrait<T>)>,
    ) -> Option<(DeclMeta, &'d dyn DeclTrait<T>, Option<Origin>)> {
        let (replacers, plain): (Vec<_>, Vec<_>) =
            group.into_iter().partition(|(meta, _)| meta.replaces);
        if plain.len() > 1 {
            let who: Vec<String> = plain
                .iter()
                .map(|(m, _)| format!("{}@{}", m.crate_name, m.crate_version))
                .collect();
            self.findings.push(Finding::error(
                FindingCode::DuplicateKey,
                point,
                key,
                format!("in {}", who.join(" and ")),
            ));
            return None;
        }
        if replacers.len() > 1 {
            let who: Vec<&str> = replacers.iter().map(|(m, _)| m.crate_name).collect();
            self.findings.push(Finding::error(
                FindingCode::DoubleReplace,
                point,
                key,
                format!("replaced by {}", who.join(" and ")),
            ));
            return None;
        }
        match (plain.into_iter().next(), replacers.into_iter().next()) {
            (Some((meta, decl)), None) => Some((meta, decl, None)),
            (Some((old, _)), Some((meta, decl))) => {
                let replaced = Origin::of(old.crate_name, old.crate_version);
                if replaced != Origin::Core {
                    self.findings.push(Finding::error(
                        FindingCode::ReplacesNothing,
                        point,
                        key,
                        "only core pieces can be replaced",
                    ));
                    return None;
                }
                self.findings.push(Finding::notice(
                    FindingCode::CoreReplaced,
                    point,
                    key,
                    format!("by {}@{}", meta.crate_name, meta.crate_version),
                ));
                Some((meta, decl, Some(replaced)))
            }
            (None, Some(_)) => {
                self.findings.push(Finding::error(
                    FindingCode::ReplacesNothing,
                    point,
                    key,
                    "says replaces, but there is no core piece with this key",
                ));
                None
            }
            (None, None) => None,
        }
    }

    fn build<T: ?Sized>(
        &mut self,
        point: &'static str,
        table: &mut Table<T>,
        meta: DeclMeta,
        decl: &dyn DeclTrait<T>,
        replaces: Option<Origin>,
    ) {
        let piece: Outcome<_> = decl.build(&self.cx);
        match piece {
            Ok(piece) => {
                let entry = CatalogueEntry {
                    point,
                    key: meta.key,
                    origin: Origin::of(meta.crate_name, meta.crate_version),
                    modality: meta.modality,
                    replaces,
                    description: meta.description.to_string(),
                    details: meta.details,
                };
                self.catalogue.push(entry.clone());
                table.insert(Entry { meta: entry, piece });
            }
            Err(e) => self.findings.push(Finding::error(
                FindingCode::BuildFailed,
                point,
                &meta.key,
                e.to_string(),
            )),
        }
    }
}
