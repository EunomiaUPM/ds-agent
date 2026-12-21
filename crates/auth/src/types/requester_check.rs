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

use serde::Serialize;

/// Who asks for a presentation, as far as it could be checked against the peer of the grant.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RequesterCheck {
    /// Signed by the DID of the peer.
    Verified {
        did: String,
    },
    /// Signed by `did`, with no peer to check it against (a Gaia-X Dispatcher).
    Signed {
        did: String,
    },
    /// Signed by another DID: never presented to.
    Mismatch {
        did: String,
    },
    /// Unsigned, but answered to the host the grant was sent to.
    SameOrigin,
    Unsigned,
    /// Its signature is not valid: never presented to.
    Untrusted {
        reason: String,
    },
}

impl RequesterCheck {
    pub fn blocks(&self) -> bool {
        matches!(
            self,
            Self::Mismatch { .. } | Self::Untrusted { .. } | Self::Unsigned
        )
    }

    pub fn same_host(a: &str, b: &str) -> bool {
        let origin = |raw: &str| {
            url::Url::parse(raw).ok().and_then(|u| {
                u.host_str().map(|h| {
                    (
                        u.scheme().to_ascii_lowercase(),
                        h.to_ascii_lowercase(),
                        u.port_or_known_default(),
                    )
                })
            })
        };
        match (origin(a), origin(b)) {
            (Some(oa), Some(ob)) => oa == ob,
            _ => false,
        }
    }
}
