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

//! `ContractRequestMessage` sent by the consumer (DSP 8.2.2, 8.2.3): opening a negotiation or countering an offer.

use ymir_core::types::oauth::UserInfo;
use serde_json::Value;
use ymir_core::errors::Outcome;

use crate::protocols::dsp::entities::context_rpc::{NegotiationRpcDomain, NegotiationRpcOutcome};
use crate::protocols::dsp::entities::state::NegotiationState;
use crate::protocols::dsp::services::dsp_persistence::service::NegotiationDspPersistence;
use crate::protocols::dsp::services::rpc_flow::handlers::OutboundTransition;

/// Stores the process the provider accepted, or moves ours back to REQUESTED; keeps the offer.
pub struct RequestHandler;

impl RequestHandler {
    #[tracing::instrument(level = "info", skip_all, err)]
    pub async fn handle(
        persistence: &NegotiationDspPersistence,
        user: &UserInfo,
        domain: NegotiationRpcDomain,
        reply: &Value,
    ) -> Outcome<NegotiationRpcOutcome> {
        let requested = NegotiationState::REQUESTED;
        if domain.process.is_none() {
            return OutboundTransition::open(persistence, user, domain, reply, requested)
                .await;
        }
        let offer = OutboundTransition::offer(&domain)?;
        OutboundTransition::apply(persistence, domain, reply, requested, offer).await
    }
}
