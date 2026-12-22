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

//! The YAML files of the repository load as the monolith's config.

use monolith::DsAgentConfig;
use ymir_core::config::loader::ConfigLoader;
use ymir_module_loader::config::ConnectionConfigTrait;

const DEV: &str = "../../config/ds-agent.dev.yaml";

/// The file for running it from its code loads as the monolith's config.
#[test]
fn dev_config_passes_monolith_validation() {
    let config = DsAgentConfig::load(Some(DEV)).unwrap();

    assert!(!config.connection().is_prod);
    assert!(config.proxy().get().allow_private_egress);
}

/// The image's file and the demo's load as they are.
#[test]
fn docker_and_example_configs_load() {
    for path in [
        "../../config/ds-agent.yaml",
        "../../examples/config/consumer.yaml",
        "../../examples/config/provider.yaml",
    ] {
        DsAgentConfig::load(Some(path)).expect(path);
    }
}
