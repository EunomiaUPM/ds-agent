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

//! In-process adapter over the participant module.

use std::sync::Arc;

use async_trait::async_trait;
use common_access::facades::auth::participants::ParticipantsFacadeTrait;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_data::query::QuerySpec;
use ymir_data::repo::traits::shared::ParticipantFilter;
use ymir_dataspace::entities::participant;

use crate::modules::ParticipantModule;

/// Participants read straight from the participant module, as the given user sees them.
pub struct ParticipantsLocalFacade {
    participants: Arc<dyn ParticipantModule>,
}

impl ParticipantsLocalFacade {
    pub fn new(participants: Arc<dyn ParticipantModule>) -> Self {
        Self { participants }
    }
}

#[async_trait]
impl ParticipantsFacadeTrait for ParticipantsLocalFacade {
    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(peer.service = "auth", user = %user.id())
    )]
    async fn get_by_id(
        &self,
        user: &UserInfo,
        participant_id: String,
    ) -> Outcome<participant::Model> {
        self.participants.get_by_id(user, &participant_id).await
    }

    /// Read as the system user: the connector itself is the same for everyone.
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn myself(&self) -> Outcome<participant::Model> {
        self.participants.get_myself(&UserInfo::system()).await
    }

    /// First page with the default query, as `GET /mates/all` without parameters returns.
    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(peer.service = "auth", user = %user.id())
    )]
    async fn get_all(&self, user: &UserInfo) -> Outcome<Vec<participant::Model>> {
        let query = QuerySpec::<ParticipantFilter>::default();
        let page = self
            .participants
            .get_all(user, &query.filter, &query.page, &query.sort)
            .await?;
        Ok(page.items)
    }
}
