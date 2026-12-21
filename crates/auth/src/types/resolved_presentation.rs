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
use ymir_oid4vc::verification::AuthorizationRequest;
use ymir_wallet_client::types::PresentationPreview;

use super::RequesterCheck;

/// A pending presentation request, resolved without answering it.
#[derive(Serialize, Debug)]
pub struct ResolvedPresentation {
    /// The `openid4vp://` request as the peer sent it.
    pub uri: String,
    pub request: Option<AuthorizationRequest>,
    pub verifier: RequesterCheck,
    /// What the wallet holds for it and presents by default, when the wallet can tell.
    pub preview: Option<PresentationPreview>,
}
