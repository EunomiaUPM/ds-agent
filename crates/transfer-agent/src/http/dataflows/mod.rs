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

//! `/dataflows/*` of Data Plane Signaling: another control plane drives our native data plane.
//! Callers are not authenticated yet (D8, teammate's); served only when configured.

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use dataplane_remote::signaling::messages::{
    DataFlowMessage, DataFlowResponse, DataFlowStatus, DataFlowTransition, FlowMove, FlowOpening,
};
use ymir_core::errors::{AppResult, BadFormat, Errors};

use crate::services::dataflows::DataflowServiceTrait;

#[derive(Clone)]
pub struct DataflowRouter {
    service: Arc<dyn DataflowServiceTrait>,
}

impl DataflowRouter {
    pub fn new(service: Arc<dyn DataflowServiceTrait>) -> Self {
        Self { service }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route("/{opening}", post(Self::handle_open))
            .route("/{id}/status", get(Self::handle_status))
            .route("/{id}/{to}", post(Self::handle_transition))
            .with_state(self)
    }

    /// `prepare` and `start`.
    async fn handle_open(
        State(s): State<Self>,
        Path(opening): Path<String>,
        Json(message): Json<DataFlowMessage>,
    ) -> AppResult<Json<DataFlowResponse>> {
        let opening = FlowOpening::from_str(&opening).map_err(|_| Self::unknown(&opening))?;
        Ok(Json(s.service.open(opening, message).await?))
    }

    /// `started`, `suspend`, `resume`, `completed` and `terminate`, with or without a body.
    async fn handle_transition(
        State(s): State<Self>,
        Path((id, to)): Path<(String, String)>,
        body: Bytes,
    ) -> AppResult<StatusCode> {
        let to = FlowMove::from_str(&to).map_err(|_| Self::unknown(&to))?;
        let body = DataFlowTransition::from_body(&body)
            .map_err(|e| Errors::format(BadFormat::Received, e.to_string()))?;
        s.service.transition(&id, to, body).await?;
        Ok(StatusCode::NO_CONTENT)
    }

    async fn handle_status(
        State(s): State<Self>,
        Path(id): Path<String>,
    ) -> AppResult<Json<DataFlowStatus>> {
        Ok(Json(s.service.status(&id).await?))
    }

    fn unknown(call: &str) -> Errors {
        Errors::missing_resource(call, format!("{call} is not a signaling call"))
    }
}
