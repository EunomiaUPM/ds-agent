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

use chrono::Utc;
use compact_str::CompactString;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use ymir_core::errors::Outcome;
use ymir_core::types::oauth::RolePath;
use ymir_core::types::participants::Visibility;
use ymir_oauth::Owner;

use crate::data::sea_orm::orm::helpers::OrmCodec;
use crate::entities::commands::NewTransferProcessCommand;
use crate::entities::ids::TransferProcessId;
use crate::entities::protocol::{
    ProtocolId, ProtocolState, StateMetadata, TransferCorrelation, TransferRole,
};
use crate::entities::transfer_process::TransferProcess;
use ymir_core::utils::parse_urn;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "transfer_processes")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub user_id: String,
    pub user_role: RolePath,
    pub visibility: Visibility,
    pub role: String,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
    pub version: i32,
    pub protocol: String,
    pub protocol_state: String,
    pub state_metadata: Json,
    /// Denormalized from correlation.agreement_id for efficient filtering.
    pub agreement_id: Option<String>,
    /// Denormalized from correlation.peer_participant_id for efficient filtering.
    pub peer_participant_id: Option<String>,
    pub correlation: Json,
    pub properties: Json,
    pub error_details: Option<Json>,
}

impl Model {
    pub fn into_domain(self) -> Outcome<TransferProcess> {
        let id = TransferProcessId::new(parse_urn(&self.id)?);
        let owner = Owner::new(self.user_id, self.user_role, self.visibility);
        let role = OrmCodec::deser_enum::<TransferRole>(&self.role)?;
        let created_at = self.created_at.with_timezone(&Utc);
        let updated_at = self.updated_at.with_timezone(&Utc);
        let version = u32::try_from(self.version).unwrap_or(0);
        let protocol = OrmCodec::deser_enum::<ProtocolId>(&self.protocol)?;
        let protocol_state = ProtocolState(CompactString::from(self.protocol_state));
        let state_metadata = OrmCodec::deser_json::<StateMetadata>(
            self.state_metadata,
            "transfer_process.state_metadata",
        )?;
        let correlation = OrmCodec::deser_json::<TransferCorrelation>(
            self.correlation,
            "transfer_process.correlation",
        )?;

        Ok(TransferProcess::rehydrate(
            id,
            owner,
            role,
            created_at,
            updated_at,
            version,
            protocol,
            protocol_state,
            state_metadata,
            correlation,
            self.properties,
            self.error_details,
        ))
    }
}

impl ActiveModel {
    pub fn from_cmd(cmd: &NewTransferProcessCommand) -> Outcome<Self> {
        let id = cmd.id.clone().unwrap_or_else(TransferProcessId::generate);
        let owner = cmd.owner.clone().ok_or_else(|| {
            ymir_core::errors::Errors::crazy(
                "owner must be resolved before reaching the repo",
                None,
            )
        })?;
        let now = chrono::Utc::now();
        // The pids live in the identifiers table too; keeping them here lets a read answer DSP.
        let pid = |key: &str| {
            cmd.identifiers
                .as_ref()
                .and_then(|ids| ids.get(key).cloned())
        };
        let correlation = TransferCorrelation {
            identifiers: std::collections::HashMap::new(),
            consumer_pid: pid(crate::entities::protocol::CONSUMER_PID_KEY),
            provider_pid: pid(crate::entities::protocol::PROVIDER_PID_KEY),
            agreement_id: Some(cmd.agreement_id.clone()),
            callback_address: cmd.callback_address.clone(),
            peer_participant_id: Some(cmd.peer_participant_id.clone()),
        };
        let process = TransferProcess::rehydrate(
            id,
            owner,
            cmd.role,
            now,
            now,
            0,
            cmd.protocol.clone(),
            cmd.initial_state.clone(),
            cmd.initial_state_metadata.clone(),
            correlation,
            cmd.properties.clone().unwrap_or(serde_json::json!({})),
            None,
        );
        Ok(Self::from_domain(&process))
    }

    pub fn from_domain(process: &TransferProcess) -> Self {
        let correlation = process.correlation();
        Self {
            id: Set(process.id().to_string()),
            user_id: Set(process.owner().user_id.clone()),
            user_role: Set(process.owner().role.clone()),
            visibility: Set(process.owner().visibility.clone()),
            role: Set(OrmCodec::ser_enum(&process.role())),
            created_at: Set(process.created_at().into()),
            updated_at: Set(process.updated_at().into()),
            version: Set(i32::try_from(process.version()).unwrap_or(i32::MAX)),
            protocol: Set(OrmCodec::ser_enum(process.protocol())),
            protocol_state: Set(process.state().0.to_string()),
            state_metadata: Set(OrmCodec::ser_json(process.state_metadata())),
            agreement_id: Set(correlation.agreement_id.as_ref().map(|u| u.to_string())),
            peer_participant_id: Set(correlation
                .peer_participant_id
                .as_ref()
                .map(|p| p.to_string())),
            correlation: Set(OrmCodec::ser_json(correlation)),
            properties: Set(process.properties().clone()),
            error_details: Set(process.error_details().cloned()),
        }
    }
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

ymir_oauth::impl_owned!(Model);
