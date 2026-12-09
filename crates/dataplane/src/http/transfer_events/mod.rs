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

//! Diagnostic event routes.

use std::sync::Arc;

use crate::entities::transfer_events::TransferEventDto;
use crate::services::transfer_events::TransferEventServiceTrait;
use axum::extract::{FromRef, Path, State};
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use common::routes::dataplane as routes;
use ymir_core::errors::AppResult;
use ymir_core::types::oauth::UserInfo;
use ymir_http::extract::extract_path_urn;
use ymir_http::http_tracing::ExtractedHeaders;

/// Routes of diagnostic events, by process and by id.
#[derive(Clone)]
pub struct TransferEventsRouter {
    service: Arc<dyn TransferEventServiceTrait>,
}

impl FromRef<TransferEventsRouter> for Arc<dyn TransferEventServiceTrait> {
    fn from_ref(state: &TransferEventsRouter) -> Self {
        state.service.clone()
    }
}

impl TransferEventsRouter {
    pub fn new(service: Arc<dyn TransferEventServiceTrait>) -> Self {
        Self { service }
    }

    /// `/{dataplane_process_id}/events`, mounted under the process routes.
    pub fn dataplane_processes_sub_router(self) -> Router {
        Router::new()
            .route(
                routes::dataplane_processes::EVENTS,
                get(Self::handle_get_events_by_transfer_id),
            )
            .with_state(self)
    }

    /// `/{event_id}`, mounted under the global events route.
    pub fn events_sub_router(self) -> Router {
        Router::new()
            .route(
                routes::transfer_events::BY_ID,
                get(Self::handle_get_event_by_id),
            )
            .with_state(self)
    }

    async fn handle_get_events_by_transfer_id(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(dataplane_process_id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<Vec<TransferEventDto>>)> {
        let process_urn = extract_path_urn(&dataplane_process_id)?;
        let events = state.service.get_by_process_id(&user, &process_urn).await?;

        Ok((headers.response_headers(), Json(events)))
    }

    async fn handle_get_event_by_id(
        State(state): State<Self>,
        user: UserInfo,
        headers: ExtractedHeaders,
        Path(event_id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<TransferEventDto>)> {
        let event_urn = extract_path_urn(&event_id)?;
        let event = state.service.get_one(&user, &event_urn).await?;

        Ok((headers.response_headers(), Json(event)))
    }
}
