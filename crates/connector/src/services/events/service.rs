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

//! Translates what the services write into typed events, and emits them.

use std::sync::Arc;

use events::{EventContext, EventSinkTrait, ResourceAction, TypedEventSink};

use crate::entities::connector_lifecycle::ConnectorLifecyclePayload;
use connector_api::entities::policy_decision::{PolicyDecisionOutcome, PolicyDecisionPayload};

/// Emits the lifecycle of templates and instances.
#[derive(Clone)]
pub struct ConnectorEvents {
    sink: Arc<dyn EventSinkTrait>,
}

impl ConnectorEvents {
    pub fn new(sink: Arc<dyn EventSinkTrait>) -> Self {
        Self { sink }
    }

    pub async fn instance(
        &self,
        ctx: EventContext,
        action: ResourceAction,
        connector_id: String,
        name: String,
        connector_type: Option<String>,
    ) {
        let payload = ConnectorLifecyclePayload {
            action,
            connector_kind: "instance".to_string(),
            connector_id,
            name,
            connector_type,
            status: None,
        };
        self.sink.emit_or_warn(&ctx, &payload).await;
    }

    pub async fn template(
        &self,
        ctx: EventContext,
        action: ResourceAction,
        connector_id: String,
        name: String,
        connector_type: Option<String>,
    ) {
        let payload = ConnectorLifecyclePayload {
            action,
            connector_kind: "template".to_string(),
            connector_id,
            name,
            connector_type,
            status: None,
        };
        self.sink.emit_or_warn(&ctx, &payload).await;
    }

    /// Whether the active transfers let an instance be deleted.
    pub async fn guard_decision(
        &self,
        ctx: EventContext,
        decision: PolicyDecisionOutcome,
        connector_id: &str,
        reason: Option<String>,
    ) {
        let payload = PolicyDecisionPayload {
            decision,
            enforcement_point: "connector_guard".to_string(),
            action: "delete_connector_instance".to_string(),
            agreement_id: None,
            transfer_id: None,
            dataset_id: Some(connector_id.to_string()),
            policy_id: Some("active_transfers_guard".to_string()),
            policy_digest: None,
            peer_id: None,
            obligations_triggered: Vec::new(),
            reason,
        };
        self.sink.emit_or_warn(&ctx, &payload).await;
    }
}
