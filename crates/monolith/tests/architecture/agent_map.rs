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

//! The map of the agents: who asks whom, read from the Cargo.toml of every crate, and that no
//! contract says what another already says. A new arrow starts here, on purpose, and never against
//! the ones there are.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// Who asks whom, always through what the other offers in `crates/api`.
const ARROWS: [(&str, &str); 7] = [
    ("catalog", "auth"),
    ("gateway", "auth"),
    ("negotiation", "auth"),
    ("negotiation", "catalog"),
    ("transfer", "auth"),
    ("transfer", "catalog"),
    ("transfer", "negotiation"),
];

/// The crates each agent is made of, and what it offers to the others.
const AGENTS: [(&str, &[&str], &[&str]); 5] = [
    (
        "catalog",
        &["catalog_agent", "connector"],
        &["catalog-api", "connector-api"],
    ),
    (
        "negotiation",
        &["negotiation_agent", "agreement_agent"],
        &["agreement-api"],
    ),
    (
        "transfer",
        &["transfer_agent", "dataplane", "dataplane-remote"],
        &[],
    ),
    ("auth", &["auth"], &["auth-api"]),
    ("gateway", &["bff"], &[]),
];

/// What several agents use to decide policies: it is of none.
const SHARED: [&str; 3] = ["policy-core", "policy-engine", "policy-store"];

/// The tags, which write code and know nobody.
const MACROS: &str = "extensions-macros";

/// The only contracts that others know besides the agents: every door asks auth who calls, and a
/// data plane is given the connector instance to serve.
const KNOWN: [(&str, &str); 3] = [
    ("common-access", "auth-api"),
    ("common-web", "auth-api"),
    ("dataplane-spi", "connector-api"),
];

/// What a crate is for the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Inside this agent.
    Agent(&'static str),
    /// What this agent offers to the others.
    Api(&'static str),
    Spi,
    Common,
    Shared,
    Macros,
    Extension,
    /// The process that mounts them all.
    Monolith,
}

impl Part {
    fn of(name: &str, manifest: &str) -> Option<Self> {
        for (agent, inside, offers) in AGENTS {
            if inside.contains(&name) {
                return Some(Self::Agent(agent));
            }
            if offers.contains(&name) {
                return Some(Self::Api(agent));
            }
        }
        match name {
            "monolith" => Some(Self::Monolith),
            MACROS => Some(Self::Macros),
            _ if SHARED.contains(&name) => Some(Self::Shared),
            _ if manifest.contains("/crates/spi/") => Some(Self::Spi),
            _ if manifest.contains("/crates/common/") => Some(Self::Common),
            _ if manifest.contains("/extensions/") => Some(Self::Extension),
            _ => None,
        }
    }
}

/// One crate of the workspace.
struct Member {
    part: Part,
    home: PathBuf,
    /// The crates of the workspace it depends on, and whether only its tests do.
    needs: BTreeMap<String, bool>,
}

/// One crate of the workspace that depends on another.
struct Need<'a> {
    name: &'a str,
    from: Part,
    need: &'a str,
    to: Part,
    only_tests: bool,
}

struct Workspace(BTreeMap<String, Member>);

impl Workspace {
    fn read() -> Self {
        let output = Command::new(env!("CARGO"))
            .args(["metadata", "--no-deps", "--offline", "--format-version=1"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
        let packages = metadata["packages"].as_array().unwrap();
        let text = |v: &Value| v.as_str().unwrap().to_string();
        let names: BTreeSet<String> = packages.iter().map(|p| text(&p["name"])).collect();
        let crates = packages.iter().map(|package| {
            let name = text(&package["name"]);
            let manifest = text(&package["manifest_path"]);
            let part = Part::of(&name, &manifest)
                .unwrap_or_else(|| panic!("{name}: which agent is it of? add it to the map"));
            let mut needs = BTreeMap::new();
            for need in package["dependencies"].as_array().unwrap() {
                let (need, dev) = (text(&need["name"]), need["kind"] == "dev");
                if names.contains(&need) && need != name {
                    *needs.entry(need).or_insert(true) &= dev;
                }
            }
            let home = Path::new(&manifest).parent().unwrap().to_path_buf();
            (name, Member { part, home, needs })
        });
        Self(crates.collect())
    }

    /// Every dependency between two crates of the workspace.
    fn dependencies(&self) -> impl Iterator<Item = Need<'_>> {
        self.0.iter().flat_map(move |(name, member)| {
            member.needs.iter().map(move |(need, only_tests)| Need {
                name,
                from: member.part,
                need,
                to: self.0[need].part,
                only_tests: *only_tests,
            })
        })
    }

    /// The public types each crate declares in its code, without tests, tables or migrations.
    fn types(&self) -> BTreeMap<String, BTreeSet<&str>> {
        let mut declared: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for (name, member) in &self.0 {
            let mut left = vec![member.home.join("src")];
            while let Some(path) = left.pop() {
                if path.is_dir() {
                    left.extend(fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                    continue;
                }
                let file = path.to_string_lossy();
                if !file.ends_with(".rs") || file.contains("migration") || file.contains("tests") {
                    continue;
                }
                for ty in fs::read_to_string(&path)
                    .unwrap()
                    .lines()
                    .filter_map(Self::public)
                {
                    declared.entry(ty.to_string()).or_default().insert(name);
                }
            }
        }
        declared
    }

    /// The type a line declares; those sea-orm asks every table for are not told apart by name.
    fn public(line: &str) -> Option<&str> {
        let rest = line.trim_start().strip_prefix("pub ")?;
        let rest = ["struct ", "enum ", "trait ", "type "]
            .iter()
            .find_map(|kind| rest.strip_prefix(kind))?;
        let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_');
        let name = &rest[..end.unwrap_or(rest.len())];
        (!matches!(name, "Model" | "Relation")).then_some(name)
    }
}

/// The agents ask each other what the map says, no more and no less.
#[test]
fn the_agents_ask_who_the_map_says() {
    let workspace = Workspace::read();
    let mut asked = BTreeSet::new();
    for need in workspace.dependencies() {
        if let (Part::Agent(from), Part::Api(to)) = (need.from, need.to) {
            if from != to {
                asked.insert((from, to));
            }
        }
    }
    assert_eq!(asked, BTreeSet::from(ARROWS));
}

/// No arrow has another against it, however many steps it takes.
#[test]
fn nobody_is_asked_by_who_it_asks() {
    let mut order: Vec<&str> = Vec::new();
    let mut left: BTreeSet<&str> = AGENTS.iter().map(|(agent, ..)| *agent).collect();
    while !left.is_empty() {
        let free = left.iter().copied().find(|agent| {
            let asks = ARROWS.iter().filter(|(from, _)| from == agent);
            asks.clone().all(|(_, to)| order.contains(to))
        });
        let free = free.unwrap_or_else(|| panic!("a circle among {left:?}"));
        left.remove(free);
        order.push(free);
    }
}

/// The inside of an agent is only for itself and for the monolith that mounts it.
#[test]
fn nobody_enters_another_agent() {
    let workspace = Workspace::read();
    for Need {
        name,
        from,
        need,
        to,
        ..
    } in workspace.dependencies()
    {
        if let Part::Agent(_) = to {
            let allowed = from == to || from == Part::Monolith;
            assert!(allowed, "{name} uses the inside of {need}; ask its `-api`");
        }
    }
}

/// What is offered drags nobody in: contracts and plugs know no agent and not each other, and
/// common knows no contract, but for the ones in `KNOWN`.
#[test]
fn the_contracts_stand_alone() {
    let workspace = Workspace::read();
    for need in workspace.dependencies() {
        let allowed = match need.from {
            Part::Api(_) => need.to == Part::Common,
            Part::Common | Part::Spi => matches!(need.to, Part::Common | Part::Macros),
            Part::Macros => false,
            Part::Shared => !matches!(need.to, Part::Agent(_) | Part::Extension),
            _ => true,
        };
        let allowed = allowed || KNOWN.contains(&(need.name, need.need));
        assert!(allowed, "{} must not depend on {}", need.name, need.need);
    }
}

/// A package is written against the plugs alone; only its tests may bring the engine.
#[test]
fn a_package_only_needs_the_plugs() {
    let workspace = Workspace::read();
    for need in workspace.dependencies() {
        if need.from == Part::Extension {
            let tests = need.only_tests && matches!(need.to, Part::Common | Part::Shared);
            let allowed = need.to == Part::Spi || tests;
            assert!(allowed, "{} must not depend on {}", need.name, need.need);
        }
    }
}

/// Each thing is said once: no type of a contract or a plug is declared again by another, by who
/// implements it or by who uses it.
#[test]
fn no_contract_is_declared_twice() {
    let workspace = Workspace::read();
    let offered = |name: &str| {
        let part = workspace.0[name].part;
        matches!(part, Part::Api(_) | Part::Spi) || name == "policy-core"
    };
    let types = workspace.types();
    assert!(types.contains_key("CatalogFacadeTrait"), "nothing was read");
    let twice: Vec<_> = types
        .iter()
        .filter(|(_, crates)| crates.len() > 1 && crates.iter().any(|c| offered(c)))
        .collect();
    assert!(twice.is_empty(), "declared more than once: {twice:#?}");
}
