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

//! The map of the agents: who asks whom, read from the Cargo.toml of every crate. A new arrow
//! starts here, on purpose, and never against the ones there are.

use std::collections::{BTreeMap, BTreeSet};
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

/// The policy engine and store, and the macros: used by several agents, they are of none.
const SHARED: [&str; 4] = [
    "policy-core",
    "policy-engine",
    "policy-store",
    "extensions-macros",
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
            _ if SHARED.contains(&name) => Some(Self::Shared),
            _ if manifest.contains("/crates/spi/") => Some(Self::Spi),
            _ if manifest.contains("/crates/common/") => Some(Self::Common),
            _ if manifest.contains("/extensions/") => Some(Self::Extension),
            _ => None,
        }
    }
}

/// Every crate of the workspace, with those of the workspace it depends on, tests included.
struct Workspace(BTreeMap<String, (Part, BTreeSet<String>)>);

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
            let part = Part::of(&name, &text(&package["manifest_path"]));
            let part =
                part.unwrap_or_else(|| panic!("{name}: which agent is it of? add it to the map"));
            let needs = package["dependencies"].as_array().unwrap();
            let needs = needs.iter().map(|d| text(&d["name"]));
            let needs = needs.filter(|d| names.contains(d) && *d != name).collect();
            (name, (part, needs))
        });
        Self(crates.collect())
    }

    /// Every dependency between two crates of the workspace.
    fn dependencies(&self) -> impl Iterator<Item = (&str, Part, &str, Part)> {
        self.0.iter().flat_map(move |(name, (part, needs))| {
            needs
                .iter()
                .map(move |need| (name.as_str(), *part, need.as_str(), self.0[need].0))
        })
    }
}

/// The agents ask each other what the map says, no more and no less.
#[test]
fn the_agents_ask_who_the_map_says() {
    let workspace = Workspace::read();
    let mut asked = BTreeSet::new();
    for (_, from, _, to) in workspace.dependencies() {
        if let (Part::Agent(from), Part::Api(to)) = (from, to) {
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
    for (name, from, need, to) in workspace.dependencies() {
        if let Part::Agent(_) = to {
            let allowed = from == to || from == Part::Monolith;
            assert!(allowed, "{name} uses the inside of {need}; ask its `-api`");
        }
    }
}

/// What is offered drags nobody in: contracts, plugs and common know no agent, and common knows
/// no contract but the one of auth, which its doors ask.
#[test]
fn the_contracts_stand_alone() {
    let workspace = Workspace::read();
    for (name, from, need, to) in workspace.dependencies() {
        let allowed = match from {
            Part::Api(_) => to == Part::Common,
            Part::Common => matches!(to, Part::Common | Part::Shared) || need == "auth-api",
            Part::Spi => matches!(to, Part::Common | Part::Shared | Part::Api(_)),
            Part::Extension => matches!(to, Part::Common | Part::Spi | Part::Shared),
            _ => true,
        };
        assert!(allowed, "{name} must not depend on {need}");
    }
}
