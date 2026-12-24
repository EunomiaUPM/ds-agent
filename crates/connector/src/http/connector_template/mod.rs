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
use axum::extract::{FromRef, Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use common_dsp::routes::connector;
use ymir_core::types::access::UserInfo;
use ymir_core::types::JsonLd;
use ymir_data::query::QuerySpec;
use ymir_http::extract::Extract;

use crate::entities::filters::ConnectorTemplateFilter;
use crate::services::connector_template::ConnectorTemplateServiceTrait;
use connector_api::entities::connector_template::ConnectorTemplateDto;

#[derive(Clone)]
pub struct ConnectorTemplateRouter {
    service: Arc<dyn ConnectorTemplateServiceTrait>,
}

pub use ymir_data::paginated_spec::PaginationParams;
pub type ConnectorTemplateQuery = QuerySpec<ConnectorTemplateFilter>;

impl FromRef<ConnectorTemplateRouter> for Arc<dyn ConnectorTemplateServiceTrait> {
    fn from_ref(state: &ConnectorTemplateRouter) -> Self {
        state.service.clone()
    }
}

impl ConnectorTemplateRouter {
    pub fn new(service: Arc<dyn ConnectorTemplateServiceTrait>) -> Self {
        Self { service }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                connector::templates::ROOT,
                get(Self::handle_get_all_templates),
            )
            .route(
                connector::templates::ROOT,
                post(Self::handle_create_template),
            )
            .route(
                connector::templates::BY_ID,
                get(Self::handle_get_templates_by_id),
            )
            .route(
                connector::templates::BY_NAME_AND_VERSION,
                get(Self::handle_get_template_by_name_and_version),
            )
            .route(
                connector::templates::BY_NAME_AND_VERSION,
                delete(Self::handle_delete_template_by_name_and_version),
            )
            .with_state(self)
    }

    async fn handle_get_all_templates(
        State(state): State<ConnectorTemplateRouter>,
        user: UserInfo,
        Query(query): Query<ConnectorTemplateQuery>,
    ) -> impl IntoResponse {
        match state
            .service
            .get_all_templates(&user, &query.filter, &query.page, query.sort)
            .await
        {
            Ok(templates) => (StatusCode::OK, Json(templates.map(JsonLd))).into_response(),
            Err(err) => err.into_response(),
        }
    }

    async fn handle_create_template(
        State(state): State<ConnectorTemplateRouter>,
        user: UserInfo,
        input: Result<Json<JsonLd<ConnectorTemplateDto>>, JsonRejection>,
    ) -> impl IntoResponse {
        let mut input = match Extract::payload(input) {
            Ok(v) => v.into_inner(),
            Err(e) => return e.into_response(),
        };
        match state.service.create_template(&user, &mut input).await {
            Ok(template) => (StatusCode::OK, Json(JsonLd(template))).into_response(),
            Err(err) => err.into_response(),
        }
    }

    async fn handle_get_templates_by_id(
        State(state): State<ConnectorTemplateRouter>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> impl IntoResponse {
        match state.service.get_templates_by_id(&user, &id).await {
            Ok(templates) => {
                let templates: Vec<_> = templates.into_iter().map(JsonLd).collect();
                (StatusCode::OK, Json(templates)).into_response()
            }
            Err(err) => err.into_response(),
        }
    }

    async fn handle_get_template_by_name_and_version(
        State(state): State<ConnectorTemplateRouter>,
        user: UserInfo,
        Path((name, version)): Path<(String, String)>,
    ) -> impl IntoResponse {
        match state
            .service
            .get_template_by_name_and_version(&user, &name, &version)
            .await
        {
            Ok(Some(template)) => (StatusCode::OK, Json(JsonLd(template))).into_response(),
            Ok(None) => {
                let err =
                    ymir_core::errors::Errors::missing_resource("template", "Template not found");
                err.into_response()
            }
            Err(err) => err.into_response(),
        }
    }

    async fn handle_delete_template_by_name_and_version(
        State(state): State<ConnectorTemplateRouter>,
        user: UserInfo,
        Path((name, version)): Path<(String, String)>,
    ) -> impl IntoResponse {
        match state
            .service
            .delete_template_by_name_and_version(&user, &name, &version)
            .await
        {
            Ok(_) => StatusCode::ACCEPTED.into_response(),
            Err(err) => err.into_response(),
        }
    }
}
