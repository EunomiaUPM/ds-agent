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

//! The hook context the adapters are called with.

#![allow(dead_code)]

use std::str::FromStr;

use common::test_utils::scopes::TestUsers;
use dataplane_api::entities::{
    TransferContextConnectorRole, TransferDirection, TransferProfile, TransferRole,
};
use dataplane_api::hooks::DataplaneHookContext;
use urn::Urn;

pub fn ctx(role: TransferRole, is_restart: bool) -> DataplaneHookContext {
    DataplaneHookContext {
        process_id: Urn::from_str("urn:uuid:00000000-0000-4000-8000-000000000001").unwrap(),
        owner: TestUsers::owner("tenant-1"),
        role,
        transfer_direction: TransferDirection::Pull,
        connector_instance: TransferContextConnectorRole::ConsumerNotHavingConnector,
        data_address: None,
        resolved_data_address: None,
        is_restart,
        profile: Some(TransferProfile::HTTP_PULL),
        agreement_id: Some("urn:agreement:1".into()),
        counter_party_id: Some("did:web:peer".into()),
        reason: None,
    }
}
