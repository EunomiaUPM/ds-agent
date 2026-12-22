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

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use common_dsp::routes::auth::mates;
use serde::Deserialize;
use ymir_core::errors::AppResult;
use ymir_core::types::access::UserInfo;
use ymir_core::types::access::Visibility;
use ymir_data::paginated_spec::Paginated;
use ymir_data::query::{QueryFilter, QuerySpec};
use ymir_data::repo::traits::shared::ParticipantFilter;
use ymir_data::BatchRequests;
use ymir_dataspace::entities::participant::{Model, Plan};
use ymir_dataspace::entities::participant_relation;
use ymir_http::extract::Extract;
use ymir_http::extract::PathId;

use crate::modules::ParticipantModule;

pub type ParticipantQuery = QuerySpec<ParticipantFilter>;

/// Routes of the participant registry (`/mates`).
pub struct ParticipantRouter {
    manager: Arc<dyn ParticipantModule>,
}

impl ParticipantRouter {
    // ==========================================================================================
    // Sub-routers
    // ==========================================================================================

    pub fn new(participants: Arc<dyn ParticipantModule>) -> ParticipantRouter {
        ParticipantRouter {
            manager: participants,
        }
    }

    /// Participant routes; mounted behind the OAuth guard.
    pub fn internal(&self) -> Router {
        Router::new()
            .route(mates::ALL, get(Self::get_all))
            .route(mates::MYSELF, get(Self::get_myself))
            .route(mates::BY_ID, get(Self::get_by_id).put(Self::update_by_id))
            .route(mates::RELATIONS, get(Self::get_relations))
            .route(mates::BATCH, post(Self::get_batch))
            .route(mates::ROOT, post(Self::create))
            .with_state(self.manager.clone())
    }

    // ==========================================================================================
    // Internal requests: users, behind the OAuth guard (queries)
    // ==========================================================================================

    async fn get_all(
        State(manager): State<Arc<dyn ParticipantModule>>,
        user: UserInfo,
        Query(query): Query<ParticipantQuery>,
    ) -> AppResult<Json<Paginated<Model>>> {
        query.filter.validate()?;
        Ok(Json(
            manager
                .get_all(&user, &query.filter, &query.page, &query.sort)
                .await?,
        ))
    }

    /// `id` comes in base64url (see `ymir_http::extract::PathId`).
    async fn get_by_id(
        State(manager): State<Arc<dyn ParticipantModule>>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> AppResult<Json<Model>> {
        let id = PathId::decode(&id)?;
        Ok(Json(manager.get_by_id(&user, &id).await?))
    }

    async fn get_relations(
        State(manager): State<Arc<dyn ParticipantModule>>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> AppResult<Json<Vec<participant_relation::Model>>> {
        let id = PathId::decode(&id)?;
        Ok(Json(manager.get_relations(&user, &id).await?))
    }

    async fn get_myself(
        State(manager): State<Arc<dyn ParticipantModule>>,
        user: UserInfo,
    ) -> AppResult<Json<Model>> {
        Ok(Json(manager.get_myself(&user).await?))
    }

    async fn get_batch(
        State(manager): State<Arc<dyn ParticipantModule>>,
        user: UserInfo,
        payload: Result<Json<BatchRequests<String>>, JsonRejection>,
    ) -> AppResult<Json<Vec<Model>>> {
        let payload = Extract::payload(payload)?;
        Ok(Json(manager.get_participant_batch(&user, payload).await?))
    }

    // ==========================================================================================
    // Internal requests: users, behind the OAuth guard (actions)
    // ==========================================================================================

    /// `id` comes in base64url (see `ymir_http::extract::PathId`).
    async fn update_by_id(
        State(manager): State<Arc<dyn ParticipantModule>>,
        user: UserInfo,
        Path(id): Path<String>,
        payload: Result<Json<serde_json::Value>, JsonRejection>,
    ) -> AppResult<Json<Model>> {
        let id = PathId::decode(&id)?;
        let payload = Extract::payload(payload)?;
        Ok(Json(
            manager
                .update_extra_fields_by_id(&user, &id, payload)
                .await?,
        ))
    }

    async fn create(
        State(manager): State<Arc<dyn ParticipantModule>>,
        user: UserInfo,
        payload: Result<Json<PartVis>, JsonRejection>,
    ) -> AppResult<Json<Model>> {
        let payload = Extract::payload(payload)?;
        Ok(Json(
            manager
                .create_participant(&user, payload.plan, payload.visibility)
                .await?,
        ))
    }
}

/// Body of `POST /mates`: the participant to add, with the visibility of the relation with it
/// as one more field.
#[derive(Debug, Deserialize)]
pub struct PartVis {
    #[serde(flatten)]
    plan: Plan,
    visibility: Visibility,
}
