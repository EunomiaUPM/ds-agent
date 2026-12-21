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

use super::GrantAction;

/// What happened to a grant, as its event tells it: the action and, when it says more, why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantChange {
    Requested,
    Approved,
    Rejected,
    ModificationRejected,
    Revoked,
    Disconnected,
    Finalized,
    Issued,
    Rotated,
    Modified,
    Modifying,
    Renewing,
}

impl GrantChange {
    pub fn action(&self) -> GrantAction {
        match self {
            Self::Requested => GrantAction::Created,
            Self::Approved => GrantAction::Approved,
            Self::Rejected | Self::ModificationRejected => GrantAction::Rejected,
            Self::Revoked | Self::Disconnected => GrantAction::Revoked,
            Self::Finalized | Self::Issued => GrantAction::Finalized,
            Self::Rotated | Self::Modified | Self::Modifying | Self::Renewing => {
                GrantAction::Updated
            }
        }
    }

    pub fn reason(&self) -> Option<&'static str> {
        match self {
            Self::ModificationRejected => Some("modification rejected"),
            Self::Disconnected => Some("disconnected"),
            Self::Issued => Some("credential issued"),
            Self::Rotated => Some("token rotated"),
            Self::Modified => Some("grant modified"),
            Self::Modifying => Some("modification pending"),
            Self::Renewing => Some("token renewing"),
            Self::Requested | Self::Approved | Self::Rejected | Self::Revoked | Self::Finalized => {
                None
            }
        }
    }
}
