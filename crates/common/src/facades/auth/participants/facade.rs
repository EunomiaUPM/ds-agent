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

//! Participants known by the connector.

use async_trait::async_trait;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_dataspace::entities::participant;

/// Participants of the connector, as `user` sees them; tokens live in the grants facade.
#[mockall::automock]
#[async_trait]
pub trait ParticipantsFacadeTrait: Send + Sync {
    /// Participant `participant_id`, if `user` sees it; missing-resource error otherwise.
    async fn get_by_id(
        &self,
        user: &UserInfo,
        participant_id: String,
    ) -> Outcome<participant::Model>;
    /// The connector's own participant record, the same for every user.
    async fn myself(&self) -> Outcome<participant::Model>;
    /// Every participant `user` sees.
    async fn get_all(&self, user: &UserInfo) -> Outcome<Vec<participant::Model>>;
}
