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

use common_access::facades::auth::grants::VerifiedPeer;
use ymir_gnap::entities::received_grant;
use ymir_gnap::grant_request::access::ResourceAccess;

use crate::services::gate_token::types::CachedAccess;

/// Validated GNAP tokens for a short while, by token hash; a grant that changes drops its entry.
#[mockall::automock]
pub trait TokenCacheTrait: Send + Sync + 'static {
    fn get_peer(&self, token_hash: &str) -> Option<VerifiedPeer>;
    /// Only once what the token grants is known.
    fn get_authorized(&self, token_hash: &str) -> Option<CachedAccess>;
    /// Keeps what it grants if it was already known.
    fn put_peer(&self, token_hash: String, grant: &received_grant::Model, peer: &VerifiedPeer);
    fn put_authorized(
        &self,
        token_hash: String,
        grant: &received_grant::Model,
        peer: VerifiedPeer,
        granted: Vec<ResourceAccess>,
    );
    fn invalidate_grant(&self, grant_id: &str);
}
