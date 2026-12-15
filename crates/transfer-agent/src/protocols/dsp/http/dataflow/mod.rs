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

//! Where a DPS data plane tells us how a flow goes: `/transfers/:id/dataflow/*` becomes a
//! `DataplaneSignal` for the signal worker. Callers are not authenticated yet (D8, teammate's).

use std::str::FromStr;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use dataplane::{DataplaneSignal, DataplaneSignalSender};
use dataplane_remote::dps::messages::DataFlowTransition;
use http::StatusCode;
use urn::Urn;

#[derive(Clone)]
pub struct DataflowCallbackRouter {
    signals: DataplaneSignalSender,
}

impl DataflowCallbackRouter {
    pub fn new(signals: DataplaneSignalSender) -> Self {
        Self { signals }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route("/{id}/dataflow/{notice}", post(Self::handle_notice))
            .with_state(self)
    }

    /// `prepared`, `started`, `completed` or `errored`; an errored flow fails the transfer.
    async fn handle_notice(
        State(state): State<Self>,
        Path((id, notice)): Path<(String, String)>,
        body: Bytes,
    ) -> Response {
        let Ok(transfer_process_id) = Urn::from_str(&id) else {
            return (
                StatusCode::BAD_REQUEST,
                "the flow id is not a transfer process",
            )
                .into_response();
        };
        let body: DataFlowTransition = if body.is_empty() {
            DataFlowTransition::default()
        } else {
            match serde_json::from_slice(&body) {
                Ok(body) => body,
                Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
            }
        };
        let signal = match notice.as_str() {
            "prepared" => DataplaneSignal::Prepared {
                transfer_process_id,
                address: body.data_address,
            },
            "started" => DataplaneSignal::Started {
                transfer_process_id,
                address: body.data_address,
            },
            "completed" => DataplaneSignal::Completed {
                transfer_process_id,
            },
            "errored" => DataplaneSignal::Failed {
                transfer_process_id,
                code: "DATAPLANE_ERRORED".into(),
                reason: body
                    .reason
                    .unwrap_or_else(|| "the data plane reported an error".into()),
            },
            _ => return StatusCode::NOT_FOUND.into_response(),
        };
        state.signals.emit(signal);
        StatusCode::NO_CONTENT.into_response()
    }
}
