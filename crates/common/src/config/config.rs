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

use serde::{Deserialize, Serialize};
use tracing::debug;
use ymir_config::traits::ConnectionConfigTrait;
use ymir_config::types::ConnectionConfig;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::utils::read;

use crate::config::services::traits::CatalogConfigTrait;
use crate::config::services::{
    CatalogConfig, ContractsConfig, GatewayConfig, MonolithConfig, SsiAuthConfig, TransferConfig,
};
use crate::eunomia::EUNOMIA_KEYSTORE_CONTEXT_URL;
use crate::rdf::JsonLdType;
use ymir_config::traits::{CommonConfigTrait, ConfigLoader};
use ymir_config::types::CommonConfig;

/// The whole config file of the monolith: its own section plus one optional section per agent.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ApplicationConfig {
    monolith: MonolithConfig,
    transfer: Option<TransferConfig>,
    contracts: Option<ContractsConfig>,
    catalog: Option<CatalogConfig>,
    ssi_auth: Option<SsiAuthConfig>,
    gateway: Option<GatewayConfig>,
}

/// The keystore serves the config as JSON-LD, one `@json` literal per section.
impl JsonLdType for ApplicationConfig {
    const CONTEXT: &'static str = EUNOMIA_KEYSTORE_CONTEXT_URL;
    const TYPE: &'static str = "ApplicationConfig";
}

impl ApplicationConfig {
    /// Config with only the monolith section, for tests and tools.
    pub fn new(common_config: CommonConfig) -> Self {
        Self {
            monolith: MonolithConfig::new(common_config),
            transfer: None,
            contracts: None,
            catalog: None,
            ssi_auth: None,
            gateway: None,
        }
    }
}

impl ApplicationConfig {
    /// Whether the catalog is backed by a datahub.
    pub fn is_mono_catalog_datahub(&self) -> bool {
        self.catalog
            .as_ref()
            .map(|catalog| catalog.is_datahub())
            .unwrap_or(false)
    }
}

impl ApplicationConfig {
    pub fn ssi_auth(&self) -> Outcome<&SsiAuthConfig> {
        Self::section(self.ssi_auth.as_ref(), "ssi_auth")
    }
    pub fn transfer(&self) -> Outcome<&TransferConfig> {
        Self::section(self.transfer.as_ref(), "transfer")
    }
    pub fn contracts(&self) -> Outcome<&ContractsConfig> {
        Self::section(self.contracts.as_ref(), "contracts")
    }
    pub fn catalog(&self) -> Outcome<&CatalogConfig> {
        Self::section(self.catalog.as_ref(), "catalog")
    }
    pub fn gateway(&self) -> Outcome<&GatewayConfig> {
        Self::section(self.gateway.as_ref(), "gateway")
    }
    pub fn monolith(&self) -> &MonolithConfig {
        &self.monolith
    }

    /// Fails unless every agent section the monolith composes is present.
    pub fn validate_monolith(&self) -> Outcome<()> {
        let missing: Vec<&str> = [
            ("ssi_auth", self.ssi_auth.is_none()),
            ("transfer", self.transfer.is_none()),
            ("contracts", self.contracts.is_none()),
            ("catalog", self.catalog.is_none()),
            ("gateway", self.gateway.is_none()),
        ]
        .into_iter()
        .filter_map(|(name, absent)| absent.then_some(name))
        .collect();
        if missing.is_empty() {
            Ok(())
        } else {
            Err(Errors::parse(
                format!("config file lacks sections: {}", missing.join(", ")),
                None,
            ))
        }
    }

    fn section<'a, T>(section: Option<&'a T>, name: &str) -> Outcome<&'a T> {
        section
            .ok_or_else(|| Errors::parse(format!("config file lacks the `{name}` section"), None))
    }

    /// Reads, expands `${VAR}` / `${VAR:-default}` / `${VAR:?error}` placeholders, and parses the YAML file.
    pub fn load(env_file: &str) -> Outcome<Self> {
        debug!("Config file path: {}", env_file);
        let data = read(env_file)?;
        Self::from_yaml_str(&data)
    }

    /// Expands environment placeholders with `std::env::var` and parses the YAML text.
    pub fn from_yaml_str(raw: &str) -> Outcome<Self> {
        Self::from_yaml_with_env(raw, |key| std::env::var(key).ok())
    }

    /// Expands `${VAR}`, `${VAR:-default}`, and `${VAR:?reason}` using `lookup` and parses YAML.
    pub fn from_yaml_with_env<F>(raw: &str, lookup: F) -> Outcome<Self>
    where
        F: Fn(&str) -> Option<String>,
    {
        let expanded = Self::expand_env_vars_with(raw, lookup)?;
        serde_norway::from_str(&expanded)
            .map_err(|e| Errors::parse("Unable to parse config file", Some(Box::new(e))))
    }

    /// Expands `${UPPER_VAR}`, `${UPPER_VAR:-default}`, and `${UPPER_VAR:?reason}` outside `#` comments.
    fn expand_env_vars_with<F>(raw: &str, lookup: F) -> Outcome<String>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut out = String::with_capacity(raw.len());
        for (idx, line) in raw.split('\n').enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            if line.trim_start().starts_with('#') {
                out.push_str(line);
                continue;
            }
            let bytes = line.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'{') {
                    if let Some(rel_end) = line[i + 2..].find('}') {
                        let expr = &line[i + 2..i + 2 + rel_end];
                        let (var, op) = if let Some((v, msg)) = expr.split_once(":?") {
                            (v, Some((true, msg)))
                        } else if let Some((v, def)) = expr.split_once(":-") {
                            (v, Some((false, def)))
                        } else {
                            (expr, None)
                        };
                        let valid_name = !var.is_empty()
                            && var
                                .bytes()
                                .next()
                                .is_some_and(|b| b.is_ascii_uppercase() || b == b'_')
                            && var
                                .bytes()
                                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
                        if valid_name {
                            let val = lookup(var).filter(|v| !v.is_empty());
                            match (val, op) {
                                (Some(v), _) => out.push_str(&v),
                                (None, Some((true, msg))) => {
                                    return Err(Errors::parse(
                                        format!("missing required env var `{var}`: {msg}"),
                                        None,
                                    ));
                                }
                                (None, Some((false, def))) => out.push_str(def),
                                (None, None) => {
                                    return Err(Errors::parse(
                                        format!("missing required env var `{var}`"),
                                        None,
                                    ));
                                }
                            }
                            i += 2 + rel_end + 1;
                            continue;
                        }
                    }
                }
                let ch = line[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        Ok(out)
    }
}

impl ConnectionConfigTrait for ApplicationConfig {
    fn connection(&self) -> &ConnectionConfig {
        self.monolith().common().connection()
    }
}

/// The monolith composes every agent, so its config must carry every section.
impl ConfigLoader for ApplicationConfig {
    fn load(env_file: &str) -> Outcome<Self> {
        let config = ApplicationConfig::load(env_file)?;
        config.validate_monolith()?;
        Ok(config)
    }
}

/// The monolith's own common section drives process-wide concerns (ports, vault, DB).
impl CommonConfigTrait for ApplicationConfig {
    fn common(&self) -> &CommonConfig {
        self.monolith().common()
    }
}
