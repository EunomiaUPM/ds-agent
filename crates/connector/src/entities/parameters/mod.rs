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

//! The parameters of a template: what it declares, what its placeholders name, and the pipeline
//! that validates the values of an instance and puts them in.

pub mod connector_template_walker;
pub mod instance_parameters_map;
pub mod instance_parameters_resolver;
pub mod instance_parameters_validator;
pub mod template_parameters_extractor;
pub mod template_parameters_validator;

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use std::sync::OnceLock;
use ymir_core::errors::Errors;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ParameterType {
    String,
    Int,
    Boolean,
    #[serde(rename = "VEC<STRING>")]
    VecString,
    #[serde(rename = "MAP<STRING,STRING>")]
    MapStringString,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SysParameterType {
    SysUrn,
    SysToken,
    SysTimestamp,
    SysIso8601,
    SysOwnUrl { host_docker_internal: bool },
}

impl FromStr for SysParameterType {
    type Err = Errors;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // SYS_OWN_URL and SYS_OWN_URL_DOCKER share a variant with different field values —
        // serde cannot represent these two aliases as a plain string, so they stay explicit.
        match s {
            "SYS_OWN_URL" => {
                return Ok(Self::SysOwnUrl {
                    host_docker_internal: false,
                })
            }
            "SYS_OWN_URL_DOCKER" => {
                return Ok(Self::SysOwnUrl {
                    host_docker_internal: true,
                })
            }
            _ => {}
        }
        // All unit variants delegate to serde so new variants don't require a FromStr update.
        serde_json::from_value(serde_json::Value::String(s.to_string()))
            .map_err(|_| Errors::validation(format!("{s} system parameter not valid")))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParameterDefinition {
    pub name: String,
    pub title: String,
    pub description: Option<String>,
    pub param_type: ParameterType,
    pub required: bool,
    pub default_value: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FoundParameterType {
    String,
    VecString,
    VecStringElement,
    MapString,
}

#[derive(Clone)]
pub struct FoundParameter {
    pub name: String,
    pub content_type: FoundParameterType,
}

/// The `{{__NAME__}}` placeholders filled when an instance is made.
pub struct TemplatePlaceholders;

impl TemplatePlaceholders {
    /// Any placeholder; captures its name.
    pub fn any() -> &'static Regex {
        static REGEX: OnceLock<Regex> = OnceLock::new();
        REGEX.get_or_init(|| Regex::new(r"\{\{\s*__(.*?)__\s*\}\}").expect("Invalid Regex"))
    }

    /// Only the ones the system fills (`SYS_*`).
    pub fn system() -> &'static Regex {
        static REGEX: OnceLock<Regex> = OnceLock::new();
        REGEX.get_or_init(|| Regex::new(r"\{\{\s*__(SYS.*?)__\s*\}\}").expect("Invalid Regex"))
    }
}
