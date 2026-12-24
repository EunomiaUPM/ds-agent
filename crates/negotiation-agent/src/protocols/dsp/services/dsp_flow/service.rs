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

//! The inbound negotiation flow: load with the loader, apply with the message's handler.

use std::sync::Arc;

use common_access::Caller;
use common_flow::{DspMessage, FlowCx, FlowTrait};
use serde_json::Value;
use ymir_core::errors::{Errors, Outcome};
use ymir_data::repo::sea_orm::ScopedContextTrait;

use crate::errors::NegotiationConflict;
use crate::protocols::dsp::entities::context_dsp::{
    NegotiationDspDomain, NegotiationDspOutcome, NegotiationDspTyped,
};
use crate::protocols::dsp::entities::message_types::NegotiationMessageType;
use crate::protocols::dsp::services::dsp_flow::handlers::agreement::AgreementHandler;
use crate::protocols::dsp::services::dsp_flow::handlers::event::EventHandler;
use crate::protocols::dsp::services::dsp_flow::handlers::offer::OfferHandler;
use crate::protocols::dsp::services::dsp_flow::handlers::request::RequestHandler;
use crate::protocols::dsp::services::dsp_flow::handlers::termination::TerminationHandler;
use crate::protocols::dsp::services::dsp_flow::handlers::verification::VerificationHandler;
use crate::protocols::dsp::services::dsp_flow::loader::NegotiationDspLoader;
use crate::protocols::dsp::services::dsp_persistence::service::NegotiationDspPersistence;
use crate::setup::context::AppContext;

/// The seven inbound negotiation messages.
pub struct NegotiationDspFlow {
    ctx: Arc<AppContext>,
    loader: NegotiationDspLoader,
}

impl NegotiationDspFlow {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            loader: NegotiationDspLoader::new(ctx.clone()),
            ctx,
        }
    }
}

#[async_trait::async_trait]
impl FlowTrait for NegotiationDspFlow {
    type Key = NegotiationMessageType;
    type Caller = Caller;
    type Input = NegotiationDspTyped;
    type Facts = NegotiationDspDomain;
    type Output = NegotiationDspOutcome;

    const HEARS_PEERS: bool = true;

    fn heard(&self, _caller: &Caller, typed: &NegotiationDspTyped) -> Option<DspMessage> {
        Some(DspMessage {
            peer: typed.peer().participant_id.clone(),
            json: typed.json().clone(),
            expanded: typed.rdf.expanded.clone(),
        })
    }

    /// The body's type when it is one the route takes (the events route takes both events),
    /// the route's otherwise; the mismatch is a shape rule.
    fn key(&self, typed: &NegotiationDspTyped) -> NegotiationMessageType {
        if typed.message.wire_type() == typed.route().wire_type() {
            typed.message
        } else {
            typed.route()
        }
    }

    async fn load(
        &self,
        cx: &FlowCx<'_, Caller>,
        typed: NegotiationDspTyped,
    ) -> Outcome<NegotiationDspDomain> {
        self.loader.load(cx.caller, typed).await
    }

    async fn apply(
        &self,
        cx: &FlowCx<'_, Caller>,
        domain: NegotiationDspDomain,
        _reply: Option<Value>,
    ) -> Outcome<NegotiationDspOutcome> {
        use NegotiationMessageType::*;
        let persistence = NegotiationDspPersistence::new(self.ctx.scoped(cx.uow));
        match domain.typed.message {
            ContractRequestMessage => RequestHandler::handle(&persistence, domain).await,
            ContractOfferMessage => OfferHandler::handle(&persistence, domain).await,
            EventAccepted | EventFinalized => EventHandler::handle(&persistence, domain).await,
            ContractAgreementMessage => AgreementHandler::handle(&persistence, domain).await,
            ContractAgreementVerificationMessage => {
                VerificationHandler::handle(&persistence, domain).await
            }
            ContractNegotiationTerminationMessage => {
                TerminationHandler::handle(&persistence, domain).await
            }
            other => Err(Errors::crazy(format!("{other} is not an inbound message"))),
        }
    }

    fn is_stale(&self, error: &Errors) -> bool {
        matches!(
            error.downcast::<NegotiationConflict>(),
            Some(NegotiationConflict::VersionChanged)
        )
    }
}
