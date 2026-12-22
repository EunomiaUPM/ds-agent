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

use crate::entities::commands::NewTransferMessageCommand;
use crate::entities::filters::TransferMessageFilter;
use crate::services::transfer_message::TransferMessageServiceTrait;
use crate::services::transfer_message::views::TransferMessageView;
use crate::setup::context::AppContext;
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRef, Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use common_dsp::routes::transfer;
use ymir_core::errors::AppResult;
use ymir_core::types::access::UserInfo;
use ymir_data::paginated_spec::{Paginated, Sort};
use ymir_data::query::QuerySpec;
use ymir_http::extract::Extract;
use ymir_http::extract::ExtractedHeaders;

#[derive(Clone)]
pub struct TransferMessageRouter {
    ctx: Arc<AppContext>,
}

impl FromRef<TransferMessageRouter> for Arc<dyn TransferMessageServiceTrait> {
    fn from_ref(state: &TransferMessageRouter) -> Self {
        state.ctx.messages().clone()
    }
}

impl TransferMessageRouter {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                transfer::entity::ROOT,
                get(Self::handle_get_all).post(Self::handle_create),
            )
            .route(
                transfer::entity::BY_ID,
                get(Self::handle_get_one).delete(Self::handle_delete),
            )
            .route(
                transfer::entity::BY_PROCESS,
                get(Self::handle_get_by_process),
            )
            .with_state(self)
    }

    async fn handle_get_all(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Query(q): Query<QuerySpec<TransferMessageFilter, Sort>>,
    ) -> AppResult<(HeaderMap, Json<Paginated<TransferMessageView>>)> {
        let QuerySpec { filter, page, sort } = q;
        let result = state
            .ctx
            .messages()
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
        Query(q): Query<QuerySpec<TransferMessageFilter, Sort>>,
    ) -> AppResult<(HeaderMap, Json<Paginated<TransferMessageView>>)> {
        let process_urn = Extract::path_urn(&process_id)?;
        let QuerySpec { filter, page, sort } = q;
        let result = state
            .ctx
            .messages()
            .get_all_by_process(&user, &process_urn, &filter, &page, &sort)
            .await?;
        let response_headers = headers.response_headers_paged(result.total);
        Ok((response_headers, Json(result)))
    }

    async fn handle_get_one(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<TransferMessageView>)> {
        let urn = Extract::path_urn(&id)?;
        let view = state.ctx.messages().get_one(&user, &urn).await?;
        Ok((headers.response_headers(), Json(view)))
    }

    async fn handle_create(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        payload: Result<Json<NewTransferMessageCommand>, JsonRejection>,
    ) -> AppResult<(StatusCode, HeaderMap, Json<TransferMessageView>)> {
        let payload = Extract::payload(payload)?;
        let view = state.ctx.messages().create(&user, &payload).await?;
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
        state.ctx.messages().delete(&user, &urn).await?;
        Ok((StatusCode::NO_CONTENT, headers.response_headers()))
    }
}
