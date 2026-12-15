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

//! Freezing hand-written declarations: replaces, duplicates, build failures, all findings at once.

use std::sync::Arc;

use serde_json::Value;
use ymir_core::errors::{Errors, Outcome};

use crate::extensions::{
    DeclMeta, DeclTrait, ExtensionContext, ExtensionsConfig, FindingCode, Freezer, Modality,
    Origin, Severity, Table,
};

trait Piece: Send + Sync {
    fn by(&self) -> &'static str;
}

struct Named(&'static str);

impl Piece for Named {
    fn by(&self) -> &'static str {
        self.0
    }
}

/// A declaration as a tag would write it.
struct Decl {
    key: &'static str,
    crate_name: &'static str,
    replaces: bool,
    fails: bool,
}

impl Decl {
    fn core(key: &'static str) -> Self {
        Self {
            key,
            crate_name: "common",
            replaces: false,
            fails: false,
        }
    }

    fn package(key: &'static str, crate_name: &'static str, replaces: bool) -> Self {
        Self {
            key,
            crate_name,
            replaces,
            fails: false,
        }
    }
}

impl DeclTrait<dyn Piece> for Decl {
    fn meta(&self) -> DeclMeta {
        DeclMeta {
            key: self.key.to_string(),
            crate_name: self.crate_name,
            crate_version: "1.0.0",
            modality: Modality::Native,
            replaces: self.replaces,
            description: "",
            details: Value::Null,
        }
    }

    fn build(&self, _cx: &ExtensionContext) -> Outcome<Arc<dyn Piece>> {
        if self.fails {
            return Err(Errors::crazy("no database"));
        }
        Ok(Arc::new(Named(self.crate_name)))
    }
}

fn freezer() -> Freezer {
    Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default())
}

/// Plain pieces freeze by key, core or package by their crate.
#[test]
fn pieces_freeze_by_key_with_their_origin() {
    let decls = [
        Decl::core("odrl:lt"),
        Decl::package("ie:hasPaid", "billing", false),
    ];
    let mut f = freezer();
    let table: Table<dyn Piece> = f.table("policy.operator", decls.iter());
    assert_eq!(table.len(), 2);
    assert_eq!(table.entry("odrl:lt").unwrap().meta.origin, Origin::Core);
    assert_eq!(
        table.entry("ie:hasPaid").unwrap().meta.origin,
        Origin::Package {
            name: "billing".into(),
            version: "1.0.0".into()
        }
    );
    let catalogue = f.finish().unwrap();
    assert_eq!(catalogue.entries.len(), 2);
    assert_eq!(catalogue.packages.len(), 1);
}

/// A package replaces a core piece only when it says so; the replacement is a notice.
#[test]
fn explicit_replace_takes_the_core_place() {
    let decls = [
        Decl::core("odrl:dateTime"),
        Decl::package("odrl:dateTime", "certified-clock", true),
    ];
    let mut f = freezer();
    let table = f.table("policy.left_operand", decls.iter());
    assert_eq!(table.get("odrl:dateTime").unwrap().by(), "certified-clock");
    assert_eq!(
        table.entry("odrl:dateTime").unwrap().meta.replaces,
        Some(Origin::Core)
    );
    let catalogue = f.finish().unwrap();
    assert_eq!(catalogue.findings[0].code, FindingCode::CoreReplaced);
    assert_eq!(catalogue.findings[0].severity, Severity::Notice);
}

/// Duplicates, double replaces, empty replaces and build failures all come out together.
#[test]
fn every_error_comes_out_at_once() {
    let mut broken = Decl::package("x:broken", "pkg", false);
    broken.fails = true;
    let decls = [
        Decl::core("a"),
        Decl::package("a", "pkg-a", false),
        Decl::core("b"),
        Decl::package("b", "pkg-1", true),
        Decl::package("b", "pkg-2", true),
        Decl::package("c", "pkg", true),
        broken,
    ];
    let mut f = freezer();
    let table: Table<dyn Piece> = f.table("p", decls.iter());
    assert!(table.is_empty());
    let codes: Vec<FindingCode> = f.finish().unwrap_err().iter().map(|f| f.code).collect();
    assert_eq!(
        codes,
        vec![
            FindingCode::DuplicateKey,
            FindingCode::DoubleReplace,
            FindingCode::ReplacesNothing,
            FindingCode::BuildFailed,
        ]
    );
}

/// Entries that come from no tag join the same table and the same checks.
#[test]
fn extra_entries_join_the_table() {
    let tagged = [Decl::core("odrl:dateTime")];
    let extra: Vec<Box<dyn DeclTrait<dyn Piece>>> =
        vec![Box::new(Decl::package("ie:hasPaid", "billing", false))];
    let mut f = freezer();
    let table = f.table_with("policy.left_operand", tagged.iter(), extra);
    assert_eq!(table.len(), 2);
}

/// A finding names its entry as `point[key]`.
#[test]
fn findings_name_their_entry() {
    let decls = [Decl::core("k"), Decl::core("k")];
    let mut f = freezer();
    let _ = f.table::<dyn Piece, _>("policy.operator", decls.iter());
    let findings = f.finish().unwrap_err();
    assert_eq!(findings[0].entry, "policy.operator[k]");
}

/// A service handed to the extensions comes back by its type; a missing one is an error.
#[test]
fn services_come_back_by_type() {
    let cx = ExtensionContext::bare().with_service(Arc::new(String::from("manager")));
    assert_eq!(cx.service::<String>().unwrap().as_str(), "manager");
    assert!(cx.service::<u32>().is_err());
}
