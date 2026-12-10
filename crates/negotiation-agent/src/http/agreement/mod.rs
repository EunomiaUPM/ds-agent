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

//! HTTP router for agreement management endpoints.

use crate::entities::agreement::{EditAgreementDto, NewAgreementDto};
use crate::entities::filters::AgreementFilter;
use crate::services::agreement::AgreementServiceTrait;
use crate::services::agreement::views::AgreementView;
use crate::setup::context::AppContext;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRef, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use common::routes::negotiation as routes;
use std::sync::Arc;
use ymir_core::errors::AppResult;
use ymir_core::types::oauth::UserInfo;
use ymir_data::batch_requests::BatchRequests;
use ymir_data::query::{Paginated, QuerySpec, Sort};
use ymir_http::PathId;
use ymir_http::extract::{extract_path_urn, extract_payload};
use ymir_http::http_tracing::ExtractedHeaders;

pub type AgreementQuery = QuerySpec<AgreementFilter, Sort>;

#[derive(Clone)]
pub struct NegotiationAgentAgreementsRouter {
    ctx: Arc<AppContext>,
}

impl FromRef<NegotiationAgentAgreementsRouter> for Arc<dyn AgreementServiceTrait> {
    fn from_ref(state: &NegotiationAgentAgreementsRouter) -> Self {
        state.ctx.agreements().clone()
    }
}

impl NegotiationAgentAgreementsRouter {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                routes::entity::ROOT,
                get(Self::handle_get_all).post(Self::handle_create),
            )
            .route(routes::entity::BATCH, post(Self::handle_batch))
            .route(
                routes::entity::BY_ID,
                get(Self::handle_get_one)
                    .put(Self::handle_edit)
                    .delete(Self::handle_delete),
            )
            .route(routes::entity::BY_PROCESS, get(Self::handle_get_by_process))
            .route(
                routes::agreements::BY_ASSIGNEE,
                get(Self::handle_get_by_assignee),
            )
            .route(
                routes::agreements::BY_ASSIGNER,
                get(Self::handle_get_by_assigner),
            )
            .with_state(self)
    }

    async fn handle_get_all(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Query(q): Query<AgreementQuery>,
    ) -> AppResult<(HeaderMap, Json<Paginated<AgreementView>>)> {
        let (filter, page, sort) = q.into_domain();
        let result = state
            .ctx
            .agreements()
            .get_all(&user, &filter, &page, &sort)
            .await?;
        let response_headers = headers.response_headers_paged(result.total);
        Ok((response_headers, Json(result)))
    }

    async fn handle_get_by_process(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(process_id): Path<String>,
        Query(q): Query<AgreementQuery>,
    ) -> AppResult<(HeaderMap, Json<Paginated<AgreementView>>)> {
        let process_urn = extract_path_urn(&process_id)?;
        let (mut filter, page, sort) = q.into_domain();
        filter.process_id = Some(process_urn.to_string());
        let result = state
            .ctx
            .agreements()
            .get_all(&user, &filter, &page, &sort)
            .await?;
        let response_headers = headers.response_headers_paged(result.total);
        Ok((response_headers, Json(result)))
    }

    /// The assignee's and assigner's DIDs come in base64url ([`PathId`]).
    async fn handle_get_by_assignee(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        PathId(assignee): PathId,
        Query(q): Query<AgreementQuery>,
    ) -> AppResult<(HeaderMap, Json<Paginated<AgreementView>>)> {
        let (mut filter, page, sort) = q.into_domain();
        filter.consumer_id = Some(assignee);
        let result = state
            .ctx
            .agreements()
            .get_all(&user, &filter, &page, &sort)
            .await?;
        let response_headers = headers.response_headers_paged(result.total);
        Ok((response_headers, Json(result)))
    }

    async fn handle_get_by_assigner(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        PathId(assigner): PathId,
        Query(q): Query<AgreementQuery>,
    ) -> AppResult<(HeaderMap, Json<Paginated<AgreementView>>)> {
        let (mut filter, page, sort) = q.into_domain();
        filter.provider_id = Some(assigner);
        let result = state
            .ctx
            .agreements()
            .get_all(&user, &filter, &page, &sort)
            .await?;
        let response_headers = headers.response_headers_paged(result.total);
        Ok((response_headers, Json(result)))
    }

    async fn handle_batch(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        payload: Result<Json<BatchRequests>, JsonRejection>,
    ) -> AppResult<(HeaderMap, Json<Vec<AgreementView>>)> {
        let payload = extract_payload(payload)?;
        let views = state.ctx.agreements().batch(&user, &payload).await?;
        let count = views.len() as u64;
        Ok((headers.response_headers_paged(Some(count)), Json(views)))
    }

    async fn handle_get_one(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<AgreementView>)> {
        let urn = extract_path_urn(&id)?;
        let view = state.ctx.agreements().get_one(&user, &urn).await?;
        Ok((headers.response_headers(), Json(view)))
    }

    async fn handle_create(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        payload: Result<Json<NewAgreementDto>, JsonRejection>,
    ) -> AppResult<(StatusCode, HeaderMap, Json<AgreementView>)> {
        let payload = extract_payload(payload)?;
        let view = state.ctx.agreements().create(&user, &payload).await?;
        let response_headers = headers.response_headers();
        Ok((StatusCode::CREATED, response_headers, Json(view)))
    }

    async fn handle_edit(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
        payload: Result<Json<EditAgreementDto>, JsonRejection>,
    ) -> AppResult<(HeaderMap, Json<AgreementView>)> {
        let urn = extract_path_urn(&id)?;
        let payload = extract_payload(payload)?;
        let view = state.ctx.agreements().edit(&user, &urn, &payload).await?;
        Ok((headers.response_headers(), Json(view)))
    }

    async fn handle_delete(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(StatusCode, HeaderMap)> {
        let urn = extract_path_urn(&id)?;
        state.ctx.agreements().delete(&user, &urn).await?;
        Ok((StatusCode::NO_CONTENT, headers.response_headers()))
    }
}
