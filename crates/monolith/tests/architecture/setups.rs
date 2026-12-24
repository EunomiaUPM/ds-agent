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

//! Every `setup/` reads the same: one file per question, each says which, and what is mounted is
//! asked for in the same order.

use std::fs;
use std::path::{Path, PathBuf};

/// The files of the recipe; the doors are the `*_module`.
const RECIPE: [&str; 6] = [
    "mod",
    "boot",
    "extensions",
    "ports",
    "context",
    "composition",
];

/// What only one crate has: the wires between transfer and its dataplane, and what the monolith
/// shares and mounts.
const OWN: [(&str, &str); 4] = [
    ("transfer-agent", "dataplane_links"),
    ("monolith", "agents"),
    ("monolith", "own_auth"),
    ("monolith", "shared"),
];

/// The order of the arguments of `compose`; each piece asks only for what it needs.
const ARGUMENTS: [&str; 7] = [
    "settings",
    "app",
    "root",
    "events",
    "ports",
    "extensions",
    "links",
];

/// Other names of `settings`: a whole config, or the only part of it a piece needs.
const SETTINGS: [&str; 3] = ["config", "cache", "configured"];

/// Its setup is its owner's, and does not follow the recipe yet.
const APART: &str = "auth";

struct Setup {
    /// The folder of the crate, such as `transfer-agent`.
    owner: String,
    file: PathBuf,
    text: String,
}

impl Setup {
    /// Every file of every `setup/`, the one of the agent and the one of its DSP plane.
    fn all() -> Vec<Self> {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("inside crates/");
        let mut found = Vec::new();
        for folder in fs::read_dir(crates).expect("crates/").flatten() {
            let owner = folder.file_name().to_string_lossy().into_owned();
            if owner == APART {
                continue;
            }
            for setup in ["src/setup", "src/protocols/dsp/setup"] {
                let Ok(files) = fs::read_dir(folder.path().join(setup)) else {
                    continue;
                };
                found.extend(files.flatten().map(|entry| Self {
                    owner: owner.clone(),
                    text: fs::read_to_string(entry.path()).expect("a file, not a folder"),
                    file: entry.path(),
                }));
            }
        }
        assert!(found.len() > 40, "the setups are not where they were");
        found
    }

    fn name(&self) -> String {
        let stem = self.file.file_stem().expect("a file name");
        stem.to_string_lossy().into_owned()
    }

    /// The arguments of `compose`, by name and in order.
    fn compose_arguments(&self) -> Option<Vec<String>> {
        let (_, after) = self.text.split_once("fn compose(")?;
        let (arguments, _) = after.split_once(") ->")?;
        let names = arguments
            .split(',')
            .filter_map(|argument| argument.split_once(':'))
            .map(|(name, _)| name.trim().to_string());
        Some(names.collect())
    }
}

/// A setup has the files of the recipe and its doors, nothing else: the rest goes in its layer.
#[test]
fn a_setup_only_has_the_files_of_the_recipe() {
    let strange: Vec<_> = Setup::all()
        .into_iter()
        .filter(|setup| {
            let name = setup.name();
            !RECIPE.contains(&name.as_str())
                && !name.ends_with("_module")
                && !OWN.contains(&(setup.owner.as_str(), name.as_str()))
        })
        .map(|setup| setup.file)
        .collect();
    assert!(strange.is_empty(), "not in the recipe: {strange:#?}");
}

/// Each file opens saying which question it answers.
#[test]
fn every_file_of_a_setup_says_what_it_is_for() {
    let silent: Vec<_> = Setup::all()
        .into_iter()
        .filter(|setup| {
            let code = setup.text.split_once("*/").map_or("", |(_, code)| code);
            !code.trim_start().starts_with("//!")
        })
        .map(|setup| setup.file)
        .collect();
    assert!(silent.is_empty(), "without a header: {silent:#?}");
}

/// `compose` always asks for things in the same order, whatever it mounts.
#[test]
fn compose_asks_in_the_same_order() {
    for setup in Setup::all() {
        let Some(arguments) = setup.compose_arguments() else {
            continue;
        };
        let places: Vec<_> = arguments
            .iter()
            .map(|name| match SETTINGS.contains(&name.as_str()) {
                true => 0,
                false => ARGUMENTS
                    .iter()
                    .position(|known| known == name)
                    .unwrap_or_else(|| panic!("{:?} asks for `{name}`", setup.file)),
            })
            .collect();
        assert!(
            places.is_sorted(),
            "{:?} asks for {arguments:?}",
            setup.file
        );
    }
}
