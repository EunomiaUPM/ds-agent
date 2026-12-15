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

use crate::entities::TransferDirection;

/// A kind of transfer, such as `http-pull`; a data plane declares the ones it serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TransferProfile(&'static str);

impl TransferProfile {
    pub const HTTP_PULL: Self = Self("http-pull");
    pub const HTTP_PUSH: Self = Self("http-push");
    pub const KAFKA_PUSH: Self = Self("kafka-push");

    /// IRIs of the public profile registry of Data Plane Signaling.
    const IRI_BASE: &'static str = "https://w3id.org/dspace-sig/profile/";

    /// The profile named by a short key (`http-pull`) or a Data Plane Signaling IRI.
    pub fn of_name(name: &str) -> Option<Self> {
        let key = name.strip_prefix(Self::IRI_BASE).unwrap_or(name);
        [Self::HTTP_PULL, Self::HTTP_PUSH, Self::KAFKA_PUSH]
            .into_iter()
            .find(|p| p.0 == key)
    }

    /// Who moves the data in it.
    pub fn direction(&self) -> TransferDirection {
        match *self {
            Self::HTTP_PULL => TransferDirection::Pull,
            _ => TransferDirection::Push,
        }
    }

    /// The Data Plane Signaling IRI of the profile.
    pub fn iri(&self) -> String {
        format!("{}{}", Self::IRI_BASE, self.0)
    }

    /// The profile a DSP `format` asks for: `HttpData-PULL`, `http+pull` and `example:HTTP_PULL`
    /// are all `http-pull`.
    pub fn of_format(format: &str) -> Option<Self> {
        let format = format.to_ascii_lowercase();
        let parts: Vec<&str> = format.split(|c: char| !c.is_alphanumeric()).collect();
        let is = |kind: &str| parts.iter().any(|p| p.starts_with(kind));
        let mode = parts.iter().find(|p| matches!(**p, "pull" | "push"))?;
        match *mode {
            "push" if is("kafka") => Some(Self::KAFKA_PUSH),
            "push" if is("http") => Some(Self::HTTP_PUSH),
            "pull" if is("http") => Some(Self::HTTP_PULL),
            _ => None,
        }
    }
}

impl Display for TransferProfile {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
