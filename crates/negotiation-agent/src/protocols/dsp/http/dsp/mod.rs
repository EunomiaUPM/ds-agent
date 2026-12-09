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

//! DSP negotiation routes (DSP 8.2, 8.3): every message goes through the inbound flow runner.

pub mod adapter;

use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router, middleware};
use common::dsp_common::persistence::DspPersistenceTrait;
use common::dsp_common::{DspCaller, PeerAuth};
use common::tck::TckPeer;
use http::StatusCode;
use ymir_config::traits::{CommonConfigTrait, ConnectionConfigTrait};

use crate::protocols::dsp::entities::ack::NegotiationAck;
use crate::protocols::dsp::entities::message_types::NegotiationMessageType;
use crate::protocols::dsp::entities::negotiation_error::NegotiationErrorDto;
use crate::protocols::dsp::http::dsp::adapter::NegotiationDspAdapter;
use crate::protocols::dsp::setup::context::DspContext;
use common::routes::negotiation as routes;

#[derive(Clone)]
pub struct DspRouter {
    ctx: Arc<DspContext>,
}

impl DspRouter {
    pub fn new(ctx: Arc<DspContext>) -> Self {
        Self { ctx }
    }

    /// Every route behind `PeerAuth`: an unknown peer gets the 404 of a missing negotiation.
    pub fn router(self) -> Router {
        let auth = &self.ctx.app.ports.auth;
        let is_prod = self.ctx.app.config.common().is_prod();
        let peer_auth = PeerAuth::new(auth.grants.clone(), auth.mates.clone())
            .tck_mode(TckPeer::enabled_for(is_prod));
        Router::new()
            .route(routes::dsp::PROCESS, get(Self::handle_get_negotiation))
            .route(routes::dsp::REQUEST, post(Self::handle_request))
            .route(routes::dsp::PROCESS_REQUEST, post(Self::handle_request))
            .route(routes::dsp::OFFERS, post(Self::handle_offer))
            .route(routes::dsp::PROCESS_OFFERS, post(Self::handle_offer))
            .route(routes::dsp::PROCESS_EVENTS, post(Self::handle_event))
            .route(routes::dsp::PROCESS_AGREEMENT, post(Self::handle_agreement))
            .route(
                routes::dsp::PROCESS_AGREEMENT_VERIFICATION,
                post(Self::handle_verification),
            )
            .route(
                routes::dsp::PROCESS_TERMINATION,
                post(Self::handle_termination),
            )
            .layer(middleware::from_fn_with_state(peer_auth, PeerAuth::run))
            .with_state(self)
    }

    async fn dispatch(&self, key: NegotiationMessageType, request: Request) -> Response {
        self.ctx
            .inbound
            .serve(&NegotiationDspAdapter, key, request)
            .await
    }

    /// DSP 8.2.2, 8.2.3: a request opening a negotiation, or countering an offer.
    async fn handle_request(State(s): State<Self>, request: Request) -> Response {
        s.dispatch(NegotiationMessageType::ContractRequestMessage, request)
            .await
    }

    /// DSP 8.3.3, 8.3.4: an offer opening a negotiation, or countering a request.
    async fn handle_offer(State(s): State<Self>, request: Request) -> Response {
        s.dispatch(NegotiationMessageType::ContractOfferMessage, request)
            .await
    }

    /// DSP 8.2.4, 8.3.6: either event; the body's `eventType` picks which.
    async fn handle_event(State(s): State<Self>, request: Request) -> Response {
        s.dispatch(NegotiationMessageType::EventAccepted, request)
            .await
    }

    /// DSP 8.3.5.
    async fn handle_agreement(State(s): State<Self>, request: Request) -> Response {
        s.dispatch(NegotiationMessageType::ContractAgreementMessage, request)
            .await
    }

    /// DSP 8.2.5.
    async fn handle_verification(State(s): State<Self>, request: Request) -> Response {
        s.dispatch(
            NegotiationMessageType::ContractAgreementVerificationMessage,
            request,
        )
        .await
    }

    /// DSP 8.2.6, 8.3.7.
    async fn handle_termination(State(s): State<Self>, request: Request) -> Response {
        s.dispatch(
            NegotiationMessageType::ContractNegotiationTerminationMessage,
            request,
        )
        .await
    }

    /// DSP 8.2.1, 8.3.2: the negotiation as the peer knows it; unknown and foreign answer alike.
    async fn handle_get_negotiation(
        State(state): State<Self>,
        Extension(caller): Extension<DspCaller>,
        Path(id): Path<String>,
    ) -> Response {
        match state.find_for(&caller, &id).await {
            Some(ack) => (StatusCode::OK, Json(ack)).into_response(),
            None => {
                let body = NegotiationErrorDto::new(
                    id.clone(),
                    id,
                    "404".into(),
                    vec!["negotiation not found".into()],
                );
                (StatusCode::NOT_FOUND, Json(body)).into_response()
            }
        }
    }

    async fn find_for(&self, caller: &DspCaller, pid: &str) -> Option<NegotiationAck> {
        let process = match caller.peer() {
            Ok(peer) => self
                .ctx
                .persistence
                .hydrate_process_for_peer(&peer.participant_id, pid)
                .await
                .ok()??,
            Err(_) => self.ctx.persistence.hydrate_process(pid).await.ok()??,
        };
        caller
            .actor()
            .authorize(&process.owner(), process.peer_id(), &process.id().ok()?)
            .ok()?;
        Some(NegotiationAck::new(
            process.consumer_pid.unwrap_or_default(),
            process.provider_pid.unwrap_or_default(),
            process.state,
        ))
    }
}
