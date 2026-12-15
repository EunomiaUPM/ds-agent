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

//! What a DPS data plane asks and tells us of a transfer: its agreement, and how the flow goes,
//! which becomes a `DataplaneSignal`. Callers are not authenticated yet (D8, teammate's).

use std::str::FromStr;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use common::dsp_common::odrl::ODRL_CONTEXT_URL;
use dataplane::DataplaneSignalSender;
use dataplane_remote::signaling::messages::{DataFlowTransition, FlowNotice};
use http::StatusCode;
use serde_json::{Value, json};
use urn::Urn;
use ymir_core::errors::{AppResult, Errors, NotFoundExt};

use crate::protocols::dsp::services::dsp_persistence::service::TransferDspPersistence;
use crate::setup::context::AppContext;

#[derive(Clone)]
pub struct DataflowCallbackRouter {
    ctx: Arc<AppContext>,
    signals: DataplaneSignalSender,
}

impl DataflowCallbackRouter {
    pub fn new(ctx: Arc<AppContext>, signals: DataplaneSignalSender) -> Self {
        Self { ctx, signals }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route("/{id}/agreement", get(Self::handle_agreement))
            .route("/{id}/dataflow/{notice}", post(Self::handle_notice))
            .with_state(self)
    }

    /// The agreement of the transfer in ODRL, only while it holds.
    async fn handle_agreement(
        State(state): State<Self>,
        Path(id): Path<String>,
    ) -> AppResult<Json<Value>> {
        let process = TransferDspPersistence::new(state.ctx.clone())
            .process_by_id(&id)
            .await?
            .or_not_found(&id, "transfer process")?;
        let agreement_id = process
            .correlation()
            .agreement_id
            .clone()
            .or_not_found(&id, "agreement of the transfer")?;
        let held = state
            .ctx
            .ports
            .agreements
            .get_agreement(&agreement_id)
            .await?;
        let mut agreement = held.odrl;
        agreement.timestamp = agreement
            .timestamp
            .or(held.signed_at.map(|at| at.to_rfc3339()));
        let mut document =
            serde_json::to_value(agreement).map_err(|e| Errors::crazy(e.to_string()))?;
        document["@context"] = json!(ODRL_CONTEXT_URL);
        Ok(Json(document))
    }

    /// `prepared`, `started`, `completed` or `errored`; an errored flow fails the transfer.
    async fn handle_notice(
        State(state): State<Self>,
        Path((id, notice)): Path<(String, String)>,
        body: Bytes,
    ) -> Response {
        let Ok(notice) = FlowNotice::from_str(&notice) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let Ok(transfer_process_id) = Urn::from_str(&id) else {
            return (
                StatusCode::BAD_REQUEST,
                "the flow id is not a transfer process",
            )
                .into_response();
        };
        let body = match DataFlowTransition::from_body(&body) {
            Ok(body) => body,
            Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
        };
        state.signals.emit(notice.signal(transfer_process_id, body));
        StatusCode::NO_CONTENT.into_response()
    }
}
