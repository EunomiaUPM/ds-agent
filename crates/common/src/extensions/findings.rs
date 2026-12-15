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

//! What freezing found, with stable codes: errors stop the boot, notices are only shown.

use std::fmt::{self, Display, Formatter};

use serde::Serialize;

/// Stable code of a finding; its name never changes once published.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FindingCode {
    /// Two pieces with one key and no `replaces`.
    #[serde(rename = "EXT_DUPLICATE_KEY")]
    DuplicateKey,
    /// Two pieces replace the same key.
    #[serde(rename = "EXT_DOUBLE_REPLACE")]
    DoubleReplace,
    /// A piece says `replaces` but there is no core piece with its key.
    #[serde(rename = "EXT_REPLACES_NOTHING")]
    ReplacesNothing,
    /// A package piece took the place of a core one.
    #[serde(rename = "EXT_CORE_REPLACED")]
    CoreReplaced,
    /// A piece could not be built.
    #[serde(rename = "EXT_BUILD_FAILED")]
    BuildFailed,
    /// A piece needs a context part nobody provides.
    #[serde(rename = "EXT_UNKNOWN_NEED")]
    UnknownNeed,
    /// A rule's subject does not fit its checkpoint's flow.
    #[serde(rename = "EXT_RULE_SUBJECT")]
    RuleSubject,
    /// A rule names a checkpoint nobody declared.
    #[serde(rename = "EXT_UNKNOWN_CHECKPOINT")]
    UnknownCheckpoint,
    /// A declaration is not valid on its own (an unknown phase, a bad value).
    #[serde(rename = "EXT_BAD_DECLARATION")]
    BadDeclaration,
    /// Two data planes serve one profile and no label tells them apart.
    #[serde(rename = "EXT_DATAPLANE_AMBIGUOUS")]
    DataplaneAmbiguous,
    /// The vocabulary admits a term no piece of this release evaluates.
    #[serde(rename = "EXT_TERM_NOT_COVERED")]
    TermNotCovered,
}

impl FindingCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DuplicateKey => "EXT_DUPLICATE_KEY",
            Self::DoubleReplace => "EXT_DOUBLE_REPLACE",
            Self::ReplacesNothing => "EXT_REPLACES_NOTHING",
            Self::CoreReplaced => "EXT_CORE_REPLACED",
            Self::BuildFailed => "EXT_BUILD_FAILED",
            Self::UnknownNeed => "EXT_UNKNOWN_NEED",
            Self::RuleSubject => "EXT_RULE_SUBJECT",
            Self::UnknownCheckpoint => "EXT_UNKNOWN_CHECKPOINT",
            Self::BadDeclaration => "EXT_BAD_DECLARATION",
            Self::DataplaneAmbiguous => "EXT_DATAPLANE_AMBIGUOUS",
            Self::TermNotCovered => "EXT_TERM_NOT_COVERED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// The pod does not start.
    Error,
    /// Shown in the log and the viewer; nothing stops.
    Notice,
}

/// One thing freezing found, about one entry (`point[key]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub code: FindingCode,
    pub severity: Severity,
    pub entry: String,
    pub message: String,
}

impl Finding {
    pub fn error(code: FindingCode, point: &str, key: &str, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Error, point, key, message)
    }

    pub fn notice(code: FindingCode, point: &str, key: &str, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Notice, point, key, message)
    }

    fn new(
        code: FindingCode,
        severity: Severity,
        point: &str,
        key: &str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            severity,
            entry: format!("{point}[{key}]"),
            message: message.into(),
        }
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl Display for Finding {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:<22} {} {}",
            self.code.as_str(),
            self.entry,
            self.message
        )
    }
}
