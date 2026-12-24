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
use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use common_dsp::routes::connector;
use ymir_core::errors::{AppResult, Errors};
use ymir_core::types::access::UserInfo;
use ymir_core::types::JsonLd;
use ymir_data::query::QuerySpec;
use ymir_http::extract::Extract;

use crate::entities::connector_instantiation::ConnectorInstantiationDto;
use crate::entities::filters::ConnectorInstanceFilter;
use crate::services::connector_instance::ConnectorInstanceServiceTrait;

pub use ymir_data::paginated_spec::PaginationParams;
pub type ConnectorInstanceQuery = QuerySpec<ConnectorInstanceFilter>;

#[derive(Clone)]
pub struct ConnectorInstanceRouter {
    service: Arc<dyn ConnectorInstanceServiceTrait>,
}

impl FromRef<ConnectorInstanceRouter> for Arc<dyn ConnectorInstanceServiceTrait> {
    fn from_ref(state: &ConnectorInstanceRouter) -> Self {
        state.service.clone()
    }
}

impl ConnectorInstanceRouter {
    pub fn new(service: Arc<dyn ConnectorInstanceServiceTrait>) -> Self {
        Self { service }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                connector::instances::ROOT,
                post(Self::handle_upsert_instance),
            )
            .route(
                connector::instances::BY_ID,
                get(Self::handle_get_instance_by_id),
            )
            .route(
                connector::instances::BY_DISTRIBUTION,
                get(Self::get_instance_by_distribution),
            )
            .route(
                connector::instances::BY_ID,
                delete(Self::handle_delete_instance_by_id),
            )
            .route(
                connector::instances::USE,
                put(Self::handle_start_use).delete(Self::handle_end_use),
            )
            .with_state(self)
    }

    /// Said by the agent that runs the transfer, before it starts.
    async fn handle_start_use(
        State(state): State<ConnectorInstanceRouter>,
        user: UserInfo,
        Path((id, transfer)): Path<(String, String)>,
    ) -> AppResult<StatusCode> {
        let (id, transfer) = (Extract::path_urn(&id)?, Extract::path_urn(&transfer)?);
        state.service.start_use(&user, &id, &transfer).await?;
        Ok(StatusCode::NO_CONTENT)
    }

    async fn handle_end_use(
        State(state): State<ConnectorInstanceRouter>,
        user: UserInfo,
        Path((id, transfer)): Path<(String, String)>,
    ) -> AppResult<StatusCode> {
        let (id, transfer) = (Extract::path_urn(&id)?, Extract::path_urn(&transfer)?);
        state.service.end_use(&user, &id, &transfer).await?;
        Ok(StatusCode::NO_CONTENT)
    }

    async fn handle_upsert_instance(
        State(state): State<ConnectorInstanceRouter>,
        user: UserInfo,
        input: Result<Json<JsonLd<ConnectorInstantiationDto>>, JsonRejection>,
    ) -> impl IntoResponse {
        let mut input = match Extract::payload(input) {
            Ok(v) => v.into_inner(),
            Err(e) => return e.into_response(),
        };
        match state.service.upsert_instance(&user, &mut input).await {
            Ok(instance) => (StatusCode::OK, Json(JsonLd(instance))).into_response(),
            Err(err) => err.into_response(),
        }
    }

    async fn handle_get_instance_by_id(
        State(state): State<ConnectorInstanceRouter>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> impl IntoResponse {
        let id = match Extract::path_urn(&id) {
            Ok(urn) => urn,
            Err(err) => return err.into_response(),
        };
        match state.service.get_instance_by_id(&user, &id).await {
            Ok(Some(instance)) => (StatusCode::OK, Json(JsonLd(instance))).into_response(),
            Ok(None) => {
                let err = Errors::missing_resource("instance", "Instance not found");
                err.into_response()
            }
            Err(err) => err.into_response(),
        }
    }

    async fn get_instance_by_distribution(
        State(state): State<ConnectorInstanceRouter>,
        user: UserInfo,
        Path(did): Path<String>,
    ) -> impl IntoResponse {
        let did = match Extract::path_urn(&did) {
            Ok(urn) => urn,
            Err(err) => return err.into_response(),
        };
        match state
            .service
            .get_instance_by_distribution(&user, &did)
            .await
        {
            Ok(Some(instance)) => (StatusCode::OK, Json(JsonLd(instance))).into_response(),
            Ok(None) => {
                let err = Errors::missing_resource("instance", "Instance not found");
                err.into_response()
            }
            Err(err) => err.into_response(),
        }
    }

    async fn handle_delete_instance_by_id(
        State(state): State<ConnectorInstanceRouter>,
        user: UserInfo,
        Path(did): Path<String>,
    ) -> impl IntoResponse {
        let did = match Extract::path_urn(&did) {
            Ok(urn) => urn,
            Err(err) => return err.into_response(),
        };
        match state.service.delete_instance_by_id(&user, &did).await {
            Ok(_) => StatusCode::ACCEPTED.into_response(),
            Err(err) => err.into_response(),
        }
    }
}
