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

//! Data Plane Signaling over HTTP, with the client of ymir: `/dataflows/*` on a data plane, and
//! the callbacks of the control plane when we are the data plane.

mod control_plane;

pub use control_plane::{ControlPlaneTrait, DpsControlPlane, MockControlPlaneTrait};

use common::extensions::{DataPlaneConfig, Modality};
use ymir_core::client::ClientExt;
use ymir_core::errors::Outcome;
use ymir_core::types::http::HttpBody;
use ymir_core::utils::http_client;

use crate::signaling::messages::{
    DataFlowMessage, DataFlowResponse, DataFlowTransition, FlowMove, FlowOpening,
};
use crate::signaling::{RemoteDataPlaneDecl, SignalingTransport};

/// A DPS data plane; it carries no credentials until service identity exists (D8, teammate's).
pub struct DpsTransport {
    endpoint: String,
}

impl DpsTransport {
    pub fn new(endpoint: &str) -> Self {
        Self {
            endpoint: endpoint.trim_end_matches('/').to_string(),
        }
    }

    /// The declaration of a configured one; its profiles are the ones the configuration says.
    pub fn declare(config: &DataPlaneConfig) -> RemoteDataPlaneDecl {
        RemoteDataPlaneDecl {
            config: config.clone(),
            origin: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
            modality: Modality::Dps,
            transport: std::sync::Arc::new(Self::new(&config.endpoint)),
        }
    }
}

#[async_trait::async_trait]
impl SignalingTransport for DpsTransport {
    async fn open(
        &self,
        opening: FlowOpening,
        message: DataFlowMessage,
    ) -> Outcome<DataFlowResponse> {
        let url = format!("{}/dataflows/{opening}", self.endpoint);
        http_client().post_json(&url, None, &message).await
    }

    async fn transition(
        &self,
        flow_id: &str,
        to: FlowMove,
        body: DataFlowTransition,
    ) -> Outcome<()> {
        let url = format!("{}/dataflows/{flow_id}/{to}", self.endpoint);
        http_client()
            .post_ok(&url, None, HttpBody::json(&body)?)
            .await
    }
}
