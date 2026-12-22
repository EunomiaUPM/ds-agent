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

//! How the DSP TCK authenticates in TCK mode: its fixed participant id is also its token.

/// Environment variable naming the TCK mapping file; set, it turns TCK mode on.
pub const TCK_MAPPING_ENV: &str = "DSP_TCK_MAPPING";

/// The TCK as a peer. It always calls itself `TCK_PARTICIPANT` and cannot hold a GNAP grant,
/// so in TCK mode [`crate::TckGrants`] takes that id as its token, both ways.
pub struct TckPeer;

impl TckPeer {
    pub const PARTICIPANT_ID: &'static str = "TCK_PARTICIPANT";

    /// TCK mode is on when `DSP_TCK_MAPPING` is set.
    fn enabled() -> bool {
        std::env::var_os(TCK_MAPPING_ENV).is_some()
    }

    /// TCK mode is forbidden in production deployments (`is_prod == true`) even if the env var is set.
    pub fn enabled_for(is_prod: bool) -> bool {
        if is_prod {
            if Self::enabled() {
                tracing::warn!(
                    "Ignoring {} because connection.is_prod is true",
                    TCK_MAPPING_ENV
                );
            }
            return false;
        }
        Self::enabled()
    }
}
