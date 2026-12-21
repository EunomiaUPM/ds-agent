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

//! A flow another control plane opened on our native data plane. It has no transfer process here:
//! what is known of it lives in the fields of its dataplane process.

use dataplane::entities::dataplane_transfers::{DataplaneTransferDto, TransferState};
use std::collections::HashMap;
use std::str::FromStr;

use dataplane::entities::dataplane_transfers;
use dataplane_api::entities::{
    DataAddressDto, TransferContextConnectorRole, TransferProfile, TransferRole,
};
use dataplane_api::hooks::DataplaneHookContext;
use urn::Urn;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::access::RolePath;
use ymir_core::types::access::Visibility;
use ymir_oauth::Owner;

#[derive(Debug, Clone, PartialEq)]
pub struct ExternalFlow {
    pub id: Urn,
    pub role: TransferRole,
    pub profile: TransferProfile,
    /// Base URL of the control plane, and how it names the transfer.
    pub callback: String,
    pub process_id: String,
    pub agreement_id: Option<String>,
    pub counter_party_id: Option<String>,
    pub completed: bool,
}

impl ExternalFlow {
    const CALLBACK: &'static str = "callbackAddress";
    const PROCESS_ID: &'static str = "controlPlaneProcessId";
    const PROFILE: &'static str = "profile";
    const AGREEMENT_ID: &'static str = "agreementId";
    const PEER_ID: &'static str = "peerId";
    const COMPLETED: &'static str = "completed";

    /// The URN the data plane keeps a flow under; an id that is none gets a `urn:dataflow:`.
    pub fn urn(id: &str) -> Outcome<Urn> {
        Urn::from_str(id)
            .or_else(|_| Urn::from_str(&format!("urn:dataflow:{id}")))
            .map_err(|_| {
                Errors::format(BadFormat::Received, format!("{id} cannot name a data flow"))
            })
    }

    /// The flow behind a dataplane process; none when the process is of a transfer of ours.
    pub fn of(stored: &DataplaneTransferDto) -> Option<Self> {
        let field = |key: &str| stored.fields.get(key).cloned();
        Some(Self {
            id: Urn::from_str(&stored.inner.transfer_process_id).ok()?,
            role: match stored.inner.role {
                dataplane_transfers::TransferRole::Provider => TransferRole::Provider,
                dataplane_transfers::TransferRole::Consumer => TransferRole::Consumer,
            },
            profile: TransferProfile::of_name(&field(Self::PROFILE)?)?,
            callback: field(Self::CALLBACK)?,
            process_id: field(Self::PROCESS_ID)?,
            agreement_id: field(Self::AGREEMENT_ID),
            counter_party_id: field(Self::PEER_ID),
            completed: field(Self::COMPLETED).is_some(),
        })
    }

    pub fn fields(&self) -> HashMap<String, String> {
        [
            (Self::CALLBACK, Some(self.callback.clone())),
            (Self::PROCESS_ID, Some(self.process_id.clone())),
            (Self::PROFILE, Some(self.profile.to_string())),
            (Self::AGREEMENT_ID, self.agreement_id.clone()),
            (Self::PEER_ID, self.counter_party_id.clone()),
            (Self::COMPLETED, self.completed.then(|| "true".to_string())),
        ]
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_string(), value?)))
        .collect()
    }

    /// What the hooks get; nobody here created the flow, so only the root sees it.
    pub fn hooks(
        &self,
        connector_instance: TransferContextConnectorRole,
        data_address: Option<DataAddressDto>,
        reason: Option<String>,
    ) -> DataplaneHookContext {
        DataplaneHookContext {
            process_id: self.id.clone(),
            owner: Owner::team(RolePath::root(), Visibility::Private),
            role: self.role,
            transfer_direction: self.profile.direction(),
            connector_instance,
            data_address: data_address.map(Into::into),
            resolved_data_address: None,
            is_restart: false,
            profile: Some(self.profile),
            agreement_id: self.agreement_id.clone(),
            counter_party_id: self.counter_party_id.clone(),
            reason,
        }
    }

    /// The Data Plane Signaling state of a flow whose engine is in `state`.
    pub fn signaling_state(&self, state: &TransferState) -> &'static str {
        match state {
            TransferState::Init
            | TransferState::Configuring
            | TransferState::Auth
            | TransferState::Ready => "PREPARED",
            TransferState::Subscribing => "STARTING",
            TransferState::Started => "STARTED",
            TransferState::Unsubscribing | TransferState::Stopped => "SUSPENDED",
            TransferState::Terminated if self.completed => "COMPLETED",
            TransferState::Terminated | TransferState::Error => "TERMINATED",
        }
    }
}
