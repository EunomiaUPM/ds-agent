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

use crate::services::{HasAddress, HasRepo};
use async_trait::async_trait;
use chrono::Utc;
use json_value_merge::Merge;
use ymir_core::config::address::Transport;
use ymir_core::config::address::{AddressConfigTrait, HostSetConfigTrait};
use ymir_core::entities::participant::{Model, Plan};
use ymir_core::entities::participant_relation;
use ymir_core::errors::Outcome;
use ymir_core::types::access::Visibility;
use ymir_core::types::access::{RoleTrait, UserInfo};
use ymir_core::types::ParticipantType;
use ymir_data::paginated_spec::{Cursor, Page, Paginated, Sort};
use ymir_data::repo::traits::shared::ParticipantFilter;
use ymir_data::BatchRequests;
use ymir_data::ListSort;
use ymir_wallet_client::HasWallet;

/// The participant registry: peers and authorities this connector knows, and itself. Every read
/// done for a user applies the visibility rules of the participant repository.
#[async_trait]
pub trait ParticipantModule: HasWallet + HasRepo + HasAddress + Send + Sync + 'static {
    /// Page of participants visible to `user`.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_all(
        &self,
        user: &UserInfo,
        filter: &ParticipantFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<Model>> {
        let list_page = page.list_page(sort)?;
        let list_filter = filter.list_filter(user);
        let listed = self
            .repo()
            .participant()
            .find_page(&list_filter, &list_page)
            .await?;
        let sort_field = list_page.sort;
        Ok(Paginated::from_page(
            listed.items,
            &page.clamped(),
            Some(listed.total),
            |last| {
                let ts = match sort_field {
                    ListSort::Created => last.saved_at,
                    ListSort::Updated => last.last_interaction,
                };
                Cursor::encode(&ts, &last.participant_id)
            },
        ))
    }

    /// The participant `id` if `user` sees it; missing-resource error otherwise.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_by_id(&self, user: &UserInfo, id: &str) -> Outcome<Model> {
        self.repo().participant().get_visible(user, id).await
    }

    /// Who added the participant `id`, as far as `user` may know: anonymous relations of others
    /// come without author. Missing-resource error if `user` does not see the participant.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_relations(
        &self,
        user: &UserInfo,
        id: &str,
    ) -> Outcome<Vec<participant_relation::Model>> {
        self.get_by_id(user, id).await?;
        self.repo()
            .participant_relation()
            .get_visible_by_participant(user, id)
            .await
    }

    /// This connector itself, derived from the wallet; never stored.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %_user.id()))]
    async fn get_myself(&self, _user: &UserInfo) -> Outcome<Model> {
        let identity = self.wallet().get_identity().get();
        let now = Utc::now();
        Ok(Model {
            participant_id: identity.did().id().to_string(),
            participant_nick: "Myself".to_string(),
            participant_type: ParticipantType::Agent,
            base_url: self.address().hosts().url(Transport::Http),
            saved_at: now,
            last_interaction: now,
            extra_fields: serde_json::json!({}),
        })
    }

    /// The participants among the requested ids that `user` sees.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_participant_batch(
        &self,
        user: &UserInfo,
        payload: BatchRequests<String>,
    ) -> Outcome<Vec<Model>> {
        self.repo()
            .participant()
            .get_visible_batch(user, &payload.ids)
            .await
    }

    /// Merges `extra_fields` into the participant's own. Root only: the participant is shared by
    /// the whole organization.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn update_extra_fields_by_id(
        &self,
        user: &UserInfo,
        id: &str,
        extra_fields: serde_json::Value,
    ) -> Outcome<Model> {
        user.require_root()?;
        let mut mate = self.get_by_id(user, id).await?;
        mate.extra_fields.merge(&extra_fields);
        self.repo().participant().update(mate).await
    }

    /// Adds the participant if new (an existing one is left as it is) and `user`'s relation with
    /// it, with `visibility`.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn create_participant(
        &self,
        user: &UserInfo,
        payload: Plan,
        visibility: Visibility,
    ) -> Outcome<Model> {
        let model = self.repo().participant().create_if_absent(payload).await?;
        let relation = participant_relation::Model {
            user_id: user.id().to_string(),
            participant_id: model.participant_id.clone(),
            username: user.username().map(ToString::to_string),
            role: user.role().clone(),
            visibility,
        };
        self.repo()
            .participant_relation()
            .force_update(relation)
            .await?;
        Ok(model)
    }
}
