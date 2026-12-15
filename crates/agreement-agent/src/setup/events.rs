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

//! Agreement lifecycle events, under the topic the negotiation agent always used for them.

use events::schemas::dataspace::AgreementLifecyclePayload;
use events::{
    EventActor, EventContext, EventIntegrity, EventPayload, EventSinkTrait, TypedEventSink,
};
use tracing::warn;
use urn::Urn;
use ymir_oauth::{OwnedTrait, Owner};

use crate::services::agreement::views::AgreementView;

/// Stateless adapter emitting agreement events with correlation and policy digests.
pub struct AgreementEvents;

impl AgreementEvents {
    /// Emits a typed agreement lifecycle event with a canonical digest of the ODRL content.
    pub async fn agreement(
        sink: &dyn EventSinkTrait,
        view: &AgreementView,
        action: &str,
        actor: Option<EventActor>,
    ) {
        let policy_id = view
            .inner
            .agreement_content
            .get("@id")
            .or_else(|| view.inner.agreement_content.get("id"))
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let payload = AgreementLifecyclePayload {
            action: action.to_string(),
            agreement_id: view.inner.id.clone(),
            negotiation_id: Some(view.inner.negotiation_agent_process_id.clone()),
            dataset_id: Some(view.inner.target.clone()),
            provider_id: Some(view.inner.provider_participant_id.clone()),
            consumer_id: Some(view.inner.consumer_participant_id.clone()),
            policy_id,
            policy_digest: Some(
                EventIntegrity::for_payload(&view.inner.agreement_content).payload_digest,
            ),
            state: view.inner.state.to_string(),
        };
        let mut ctx = EventContext::for_owner(view.inner.owner())
            .with_agreement_id(&view.inner.id)
            .with_negotiation_id(&view.inner.negotiation_agent_process_id)
            .with_dataset_id(&view.inner.target)
            .with_correlation(&view.inner.negotiation_agent_process_id);
        if let Some(a) = actor {
            ctx = ctx.with_actor(a);
        }
        Self::emit_typed(sink, &ctx, &payload).await;
    }

    /// Emits a typed agreement deletion event.
    pub async fn agreement_deleted(
        sink: &dyn EventSinkTrait,
        owner: Owner,
        id: &Urn,
        actor: Option<EventActor>,
    ) {
        let payload = AgreementLifecyclePayload {
            action: "deleted".to_string(),
            agreement_id: id.to_string(),
            negotiation_id: None,
            dataset_id: None,
            provider_id: None,
            consumer_id: None,
            policy_id: None,
            policy_digest: None,
            state: "deleted".to_string(),
        };
        let mut ctx = EventContext::for_owner(owner)
            .with_agreement_id(id.to_string())
            .with_correlation(id.to_string());
        if let Some(a) = actor {
            ctx = ctx.with_actor(a);
        }
        Self::emit_typed(sink, &ctx, &payload).await;
    }

    async fn emit_typed<P: EventPayload>(
        sink: &dyn EventSinkTrait,
        ctx: &EventContext,
        payload: &P,
    ) {
        if let Err(err) = sink.emit(ctx, payload).await {
            warn!(topic = %payload.topic(), error = %err, "agreement event emit failed");
        }
    }
}
