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

//! HTTP router for offer management endpoints.

use crate::entities::filters::OfferFilter;
use crate::entities::offer::NewOfferDto;
use crate::services::offer::OfferServiceTrait;
use crate::services::offer::views::OfferView;
use crate::setup::context::AppContext;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRef, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use common_dsp::routes::negotiation;
use std::sync::Arc;
use ymir_core::errors::AppResult;
use ymir_core::types::access::UserInfo;
use ymir_data::BatchRequests;
use ymir_data::paginated_spec::{Paginated, Sort};
use ymir_data::query::QuerySpec;
use ymir_http::extract::Extract;
use ymir_http::extract::ExtractedHeaders;

pub type OfferQuery = QuerySpec<OfferFilter, Sort>;

#[derive(Clone)]
pub struct NegotiationAgentOffersRouter {
    ctx: Arc<AppContext>,
}

impl FromRef<NegotiationAgentOffersRouter> for Arc<dyn OfferServiceTrait> {
    fn from_ref(state: &NegotiationAgentOffersRouter) -> Self {
        state.ctx.offers().clone()
    }
}

impl NegotiationAgentOffersRouter {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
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
                get(Self::handle_get_one).delete(Self::handle_delete),
            )
            .route(
                negotiation::entity::BY_PROCESS,
                get(Self::handle_get_by_process),
            )
            .route(
                negotiation::offers::LAST_BY_PROCESS,
                get(Self::handle_get_last_by_process),
            )
            .route(
                negotiation::offers::BY_OFFER_ID,
                get(Self::handle_get_by_offer_id),
            )
            .with_state(self)
    }

    async fn handle_get_all(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Query(q): Query<OfferQuery>,
    ) -> AppResult<(HeaderMap, Json<Paginated<OfferView>>)> {
        let QuerySpec { filter, page, sort } = q;
        let result = state
            .ctx
            .offers()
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
        Query(q): Query<OfferQuery>,
    ) -> AppResult<(HeaderMap, Json<Paginated<OfferView>>)> {
        let process_urn = Extract::path_urn(&process_id)?;
        let QuerySpec {
            mut filter,
            page,
            sort,
        } = q;
        filter.process_id = Some(process_urn.to_string());
        let result = state
            .ctx
            .offers()
            .get_all(&user, &filter, &page, &sort)
            .await?;
        let response_headers = headers.response_headers_paged(result.total);
        Ok((response_headers, Json(result)))
    }

    async fn handle_get_last_by_process(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(process_id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<OfferView>)> {
        let process_urn = Extract::path_urn(&process_id)?;
        let view = state
            .ctx
            .offers()
            .get_last_by_process(&user, &process_urn)
            .await?;
        Ok((headers.response_headers(), Json(view)))
    }

    async fn handle_get_by_offer_id(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(offer_id): Path<String>,
        Query(q): Query<OfferQuery>,
    ) -> AppResult<(HeaderMap, Json<Paginated<OfferView>>)> {
        let QuerySpec {
            mut filter,
            page,
            sort,
        } = q;
        filter.offer_id = Some(offer_id);
        let result = state
            .ctx
            .offers()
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
    ) -> AppResult<(HeaderMap, Json<Vec<OfferView>>)> {
        let payload = Extract::payload(payload)?;
        let views = state.ctx.offers().batch(&user, &payload).await?;
        let count = u64::try_from(views.len()).unwrap_or(u64::MAX);
        Ok((headers.response_headers_paged(Some(count)), Json(views)))
    }

    async fn handle_get_one(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<OfferView>)> {
        let urn = Extract::path_urn(&id)?;
        let view = state.ctx.offers().get_one(&user, &urn).await?;
        Ok((headers.response_headers(), Json(view)))
    }

    async fn handle_create(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        payload: Result<Json<NewOfferDto>, JsonRejection>,
    ) -> AppResult<(StatusCode, HeaderMap, Json<OfferView>)> {
        let payload = Extract::payload(payload)?;
        let view = state.ctx.offers().create(&user, &payload).await?;
        let response_headers = headers.response_headers();
        Ok((StatusCode::CREATED, response_headers, Json(view)))
    }

    async fn handle_delete(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(StatusCode, HeaderMap)> {
        let urn = Extract::path_urn(&id)?;
        state.ctx.offers().delete(&user, &urn).await?;
        Ok((StatusCode::NO_CONTENT, headers.response_headers()))
    }
}
