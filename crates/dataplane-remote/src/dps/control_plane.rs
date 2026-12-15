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

//! The control plane that drives our data plane, reached at the callback it gave.

use serde_json::Value;
use ymir_core::client::ClientExt;
use ymir_core::errors::Outcome;
use ymir_core::types::http::HttpBody;
use ymir_core::utils::http_client;

use crate::signaling::messages::{DataFlowTransition, FlowNotice};

/// What a data plane asks and tells its control plane about the transfer `process_id`.
#[mockall::automock]
#[async_trait::async_trait]
pub trait ControlPlaneTrait: Send + Sync {
    /// The ODRL agreement the transfer runs under; an error once it no longer holds.
    async fn agreement(&self, callback: &str, process_id: &str) -> Outcome<Value>;

    async fn notify(
        &self,
        callback: &str,
        process_id: &str,
        notice: FlowNotice,
        body: DataFlowTransition,
    ) -> Outcome<()>;
}

/// Over HTTP; without credentials until service identity exists (D8, teammate's).
pub struct DpsControlPlane;

impl DpsControlPlane {
    fn transfer(callback: &str, process_id: &str) -> String {
        format!("{}/transfers/{process_id}", callback.trim_end_matches('/'))
    }
}

#[async_trait::async_trait]
impl ControlPlaneTrait for DpsControlPlane {
    async fn agreement(&self, callback: &str, process_id: &str) -> Outcome<Value> {
        let url = format!("{}/agreement", Self::transfer(callback, process_id));
        http_client().get_json(&url, None).await
    }

    async fn notify(
        &self,
        callback: &str,
        process_id: &str,
        notice: FlowNotice,
        body: DataFlowTransition,
    ) -> Outcome<()> {
        let url = format!("{}/dataflow/{notice}", Self::transfer(callback, process_id));
        http_client()
            .post_ok(&url, None, HttpBody::json(&body)?)
            .await
    }
}
