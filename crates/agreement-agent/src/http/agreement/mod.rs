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

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use common_dsp::routes::negotiation;
use policy_api::entities::CompiledPolicyGroup;
use ymir_core::errors::{AppResult, NotFoundExt};
use ymir_core::types::access::UserInfo;
use ymir_data::BatchRequests;
use ymir_data::paginated_spec::{Paginated, Sort};
use ymir_data::query::QuerySpec;
use ymir_http::extract::Extract;
use ymir_http::extract::ExtractedHeaders;
use ymir_http::extract::PathId;

use crate::entities::agreement::{EditAgreementDto, NewAgreementDto, PublishAgreementDto};
use crate::entities::filters::AgreementFilter;
use crate::services::agreement::AgreementServiceTrait;
use crate::services::agreement::views::AgreementView;

pub type AgreementQuery = QuerySpec<AgreementFilter, Sort>;

/// The agreements' management routes; the hosting process nests them.
#[derive(Clone)]
pub struct AgreementsRouter {
    agreements: Arc<dyn AgreementServiceTrait>,
}

impl AgreementsRouter {
    pub fn new(agreements: Arc<dyn AgreementServiceTrait>) -> Self {
        Self { agreements }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                negotiation::entity::ROOT,
                get(Self::handle_get_all).post(Self::handle_create),
            )
            .route(negotiation::entity::BATCH, post(Self::handle_batch))
            .route(
                negotiation::entity::BY_ID,
                get(Self::handle_get_one)
                    .put(Self::handle_edit)
                    .delete(Self::handle_delete),
            )
            .route(
                negotiation::agreements::PUBLISHED,
                put(Self::handle_publish),
            )
            .route(
                negotiation::entity::BY_PROCESS,
                get(Self::handle_get_by_process),
            )
            .route(
                negotiation::agreements::BY_ASSIGNEE,
                get(Self::handle_get_by_assignee),
            )
            .route(
                negotiation::agreements::BY_ASSIGNER,
                get(Self::handle_get_by_assigner),
            )
            .route(
                negotiation::agreements::COMPILED_GROUP,
                get(Self::handle_get_compiled_group),
            )
            .with_state(self)
    }

    async fn handle_get_all(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Query(q): Query<AgreementQuery>,
    ) -> AppResult<(HeaderMap, Json<Paginated<AgreementView>>)> {
        let QuerySpec { filter, page, sort } = q;
        let result = state
            .agreements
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
        let process_urn = Extract::path_urn(&process_id)?;
        let QuerySpec {
            mut filter,
            page,
            sort,
        } = q;
        filter.process_id = Some(process_urn.to_string());
        let result = state
            .agreements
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
        let QuerySpec {
            mut filter,
            page,
            sort,
        } = q;
        filter.consumer_id = Some(assignee);
        let result = state
            .agreements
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
        let QuerySpec {
            mut filter,
            page,
            sort,
        } = q;
        filter.provider_id = Some(assigner);
        let result = state
            .agreements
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
        let payload = Extract::payload(payload)?;
        let views = state.agreements.batch(&user, &payload).await?;
        let count = u64::try_from(views.len()).unwrap_or(u64::MAX);
        Ok((headers.response_headers_paged(Some(count)), Json(views)))
    }

    async fn handle_get_one(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<AgreementView>)> {
        let urn = Extract::path_urn(&id)?;
        let view = state.agreements.get_one(&user, &urn).await?;
        Ok((headers.response_headers(), Json(view)))
    }

    /// Serves the precompiled policy group JSON so standalone `transfer-agent` and the GUI can inspect it.
    async fn handle_get_compiled_group(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<CompiledPolicyGroup>)> {
        let urn = Extract::path_urn(&id)?;
        // Enforce tenant visibility before returning the compiled policy group.
        state.agreements.get_one(&user, &urn).await?;
        let group = state
            .agreements
            .compiled_group(&urn)
            .await?
            .or_not_found(&urn, "compiled_policy_group")?;
        Ok((headers.response_headers(), Json(group)))
    }

    async fn handle_create(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        payload: Result<Json<NewAgreementDto>, JsonRejection>,
    ) -> AppResult<(StatusCode, HeaderMap, Json<AgreementView>)> {
        let payload = Extract::payload(payload)?;
        let view = state.agreements.create(&user, &payload).await?;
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
        let urn = Extract::path_urn(&id)?;
        let payload = Extract::payload(payload)?;
        let view = state.agreements.edit(&user, &urn, &payload).await?;
        Ok((headers.response_headers(), Json(view)))
    }

    async fn handle_publish(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
        payload: Result<Json<PublishAgreementDto>, JsonRejection>,
    ) -> AppResult<(HeaderMap, Json<AgreementView>)> {
        let urn = Extract::path_urn(&id)?;
        let payload = Extract::payload(payload)?;
        let view = state.agreements.publish(&user, &urn, &payload).await?;
        Ok((headers.response_headers(), Json(view)))
    }

    async fn handle_delete(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(StatusCode, HeaderMap)> {
        let urn = Extract::path_urn(&id)?;
        state.agreements.delete(&user, &urn).await?;
        Ok((StatusCode::NO_CONTENT, headers.response_headers()))
    }
}
