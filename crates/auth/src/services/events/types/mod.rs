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

//! Event payloads of the auth flows, and `GrantChange`, what happened to a grant (they were `ymir_events::schemas::identity`); same topics and
//! payload types.

mod grant;
mod grant_change;
mod issuance;
mod verification;

pub use grant::{GrantAction, GrantDirection, IdentityGrantPayload};
pub use grant_change::GrantChange;
pub use issuance::{CredentialIssuancePayload, IssuanceAction};
pub use verification::{VerificationAction, VerificationDirection, VerificationPayload};
