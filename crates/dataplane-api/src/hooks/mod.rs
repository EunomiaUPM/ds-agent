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

//! The ten hooks a data plane implements, one `_pre` and one `_post` per DSP transfer message,
//! and the context each one gets.

use common::dsp_common::data_address::DataAddress;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_oauth::Owner;

use crate::entities::{
    DataAddressDto, TransferContextConnectorRole, TransferDirection, TransferProfile, TransferRole,
};

/// What the dataplane hooks need about a transfer, whichever side and direction drives it.
#[derive(Debug)]
pub struct DataplaneHookContext {
    pub process_id: Urn,
    pub owner: Owner,
    pub role: TransferRole,
    pub transfer_direction: TransferDirection,
    pub connector_instance: TransferContextConnectorRole,
    /// The address the message carries (a push sink, or the pull endpoint on start).
    pub data_address: Option<DataAddress>,
    /// The address this side handed to the peer, once a start resolved it.
    pub resolved_data_address: Option<DataAddress>,
    pub is_restart: bool,
    /// The profile the transfer's format asks for; it picks the data plane.
    pub profile: Option<TransferProfile>,
    /// The agreement the transfer invokes and the peer, for data planes that are told both.
    pub agreement_id: Option<String>,
    pub counter_party_id: Option<String>,
    /// Diagnostic/lifecycle reason describing why this control-plane transition ran.
    pub reason: Option<String>,
}

impl DataplaneHookContext {
    pub fn owner(&self) -> Owner {
        self.owner.clone()
    }
}

/// Dataplane side of each DSP transfer message, split into a `_pre` and a `_post` hook.
/// A hook may return the data address to send to the peer.
#[mockall::automock]
#[async_trait::async_trait]
pub trait DataPlaneFacadeTrait: Send + Sync {
    async fn on_transfer_request_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_transfer_request_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_transfer_start_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_transfer_start_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_transfer_suspension_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_transfer_suspension_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_transfer_completion_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_transfer_completion_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_transfer_termination_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_transfer_termination_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>>;
}
