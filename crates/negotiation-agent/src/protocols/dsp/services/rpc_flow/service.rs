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

//! The outbound negotiation flow: load with the loader, send to the peer, apply with the
//! message's handler.

use std::sync::Arc;

use common_access::Caller;
use common_access::facades::auth::grants::GrantsFacadeExt;
use common_flow::{FlowCx, FlowTrait};
use common_rdf::RdfMessage;
use serde_json::{Value, json};
use ymir_client::ClientTrait;
use ymir_client::HttpBody;
use ymir_client::http_client;
use ymir_core::errors::{Errors, Outcome, PetitionFailure};
use ymir_data::repo::sea_orm::ScopedContextTrait;
use ymir_gnap::grant_request::access::AccessNeed;

use crate::protocols::dsp::entities::context_rpc::{
    NegotiationRpcDomain, NegotiationRpcOutcome, NegotiationRpcTyped,
};
use crate::protocols::dsp::entities::message_types::NegotiationRpcMessage;
use crate::protocols::dsp::entities::rdf_extractor_dsp::DspNegotiation;
use crate::protocols::dsp::entities::role::NegotiationRole;
use crate::protocols::dsp::services::dsp_persistence::service::NegotiationDspPersistence;
use crate::protocols::dsp::services::rpc_flow::handlers::agreement::AgreementHandler;
use crate::protocols::dsp::services::rpc_flow::handlers::event::EventHandler;
use crate::protocols::dsp::services::rpc_flow::handlers::offer::OfferHandler;
use crate::protocols::dsp::services::rpc_flow::handlers::request::RequestHandler;
use crate::protocols::dsp::services::rpc_flow::handlers::termination::TerminationHandler;
use crate::protocols::dsp::services::rpc_flow::handlers::verification::VerificationHandler;
use crate::protocols::dsp::services::rpc_flow::loader::NegotiationRpcLoader;
use crate::setup::context::AppContext;

/// Sends the negotiation messages to the peer and moves the local process with them.
pub struct NegotiationRpcFlow {
    ctx: Arc<AppContext>,
    loader: NegotiationRpcLoader,
}

impl NegotiationRpcFlow {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            loader: NegotiationRpcLoader::new(ctx.clone()),
            ctx,
        }
    }

    /// POSTs `body` to `url`; any non-2xx answer is an error carrying the peer's body.
    async fn post(url: String, headers: Option<http::HeaderMap>, body: Value) -> Outcome<Value> {
        let response = http_client()
            .post(&url, headers, HttpBody::Json(body))
            .await?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(
                Errors::petition(&url, "POST", PetitionFailure::HttpStatus(status), text)
                    .with_http_code(status),
            );
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
    }
}

#[async_trait::async_trait]
impl FlowTrait for NegotiationRpcFlow {
    type Key = NegotiationRpcMessage;
    type Caller = Caller;
    type Input = NegotiationRpcTyped;
    type Facts = NegotiationRpcDomain;
    type Output = NegotiationRpcOutcome;

    /// The route's RPC; the body's own type is checked against it by a shape rule.
    fn key(&self, typed: &NegotiationRpcTyped) -> NegotiationRpcMessage {
        typed.route()
    }

    async fn load(
        &self,
        cx: &FlowCx<'_, Caller>,
        typed: NegotiationRpcTyped,
    ) -> Outcome<NegotiationRpcDomain> {
        self.loader.load(cx.caller, typed).await
    }

    /// Sends the message as built; the answer to an opening message is read back through RDF.
    async fn send(
        &self,
        cx: &FlowCx<'_, Caller>,
        domain: &NegotiationRpcDomain,
    ) -> Outcome<Option<Value>> {
        let (url, body) = (domain.target_url.clone(), domain.outgoing.json.clone());
        let requested = domain.role == NegotiationRole::Consumer;
        let dataset = domain.opening_target.as_deref().filter(|_| requested);
        let need = AccessNeed::of_call(&url, dataset, !requested);
        let raw = self
            .ctx
            .ports
            .auth
            .grants
            .send_with_peer_token(
                cx.caller.user()?,
                &domain.peer_id,
                &need,
                requested,
                |headers| Self::post(url.clone(), headers, body.clone()),
            )
            .await?;
        // Only an opening message is answered with a message (DSP 8.3.1); a state change gets a
        // 200 whose body DSP leaves open.
        let read = match (domain.typed.message.opens(), &raw) {
            (true, answer) if !answer.is_null() => {
                let message = RdfMessage::<DspNegotiation>::read(answer.clone()).await?;
                json!({ "type": message.message.wire_type(), "fields": message.fields, "raw": answer })
            }
            _ => json!({ "raw": raw }),
        };
        Ok(Some(read))
    }

    async fn apply(
        &self,
        cx: &FlowCx<'_, Caller>,
        domain: NegotiationRpcDomain,
        reply: Option<Value>,
    ) -> Outcome<NegotiationRpcOutcome> {
        use NegotiationRpcMessage::*;
        let reply = reply.unwrap_or(Value::Null);
        let persistence = NegotiationDspPersistence::new(self.ctx.scoped(cx.uow));
        let user = cx.caller.user()?;
        match domain.typed.message {
            RequestInit | Request => {
                RequestHandler::handle(&persistence, user, domain, &reply).await
            }
            OfferInit | Offer => OfferHandler::handle(&persistence, user, domain, &reply).await,
            Acceptance | Finalization => EventHandler::handle(&persistence, domain, &reply).await,
            Agreement => AgreementHandler::handle(&persistence, domain, &reply).await,
            Verification => VerificationHandler::handle(&persistence, domain, &reply).await,
            Termination => TerminationHandler::handle(&persistence, domain, &reply).await,
        }
    }
}
