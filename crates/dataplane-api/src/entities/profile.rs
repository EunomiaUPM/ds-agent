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

//! Transfer profiles: what kind of transfer a data plane can serve.

use std::fmt::{Display, Formatter};

/// A kind of transfer, such as `http-pull`; a data plane declares the ones it serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TransferProfile(&'static str);

impl TransferProfile {
    pub const HTTP_PULL: Self = Self("http-pull");
    pub const HTTP_PUSH: Self = Self("http-push");
    pub const KAFKA_PUSH: Self = Self("kafka-push");

    /// The profile a DSP \`format\` asks for, such as \`HttpData-PULL\` for \`http-pull\`.
    pub fn of_format(format: &str) -> Option<Self> {
        let (kind, mode) = format.rsplit_once('-')?;
        let kind = kind.to_ascii_lowercase();
        match (
            mode.to_ascii_uppercase().as_str(),
            kind.starts_with("kafka"),
        ) {
            ("PULL", false) if kind.starts_with("http") => Some(Self::HTTP_PULL),
            ("PUSH", false) if kind.starts_with("http") => Some(Self::HTTP_PUSH),
            ("PUSH", true) => Some(Self::KAFKA_PUSH),
            _ => None,
        }
    }
}

impl Display for TransferProfile {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
