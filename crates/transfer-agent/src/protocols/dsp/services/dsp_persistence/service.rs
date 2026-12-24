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

//! The write side shared by the inbound and outbound flows; the dataplane is not part of it.

use std::sync::Arc;

use common_dsp::persistence::{DspPersistenceTrait, INITIAL_STATE};
use urn::Urn;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_data::repo::sea_orm::ScopedContextTrait;
use ymir_oauth::OwnerScope;

use crate::entities::commands::{
    EditTransferProcessCommand, NewTransferMessageCommand, NewTransferProcessCommand,
};
use crate::entities::protocol::{
    CONSUMER_PID_KEY, PROVIDER_PID_KEY, ProtocolId, ProtocolMessageType, ProtocolState,
    StateMetadata,
};
use crate::entities::transfer_message::Direction;
use crate::entities::transfer_process::TransferProcess;
use crate::errors::TransferErrors;
use crate::protocols::dsp::entities::state::TransferDSPState;
use crate::protocols::dsp::entities::state_change::{
    TransferMessageRecord, TransferRecordedMessage, TransferStateChange,
};
use crate::protocols::dsp::entities::state_metadata::TransferDSPStateAttribute;
use crate::setup::context::AppContext;
use dataplane_spi::entities::TransferRole;

/// Writes transfer processes and their history through the agent's services.
#[derive(Clone)]
pub struct TransferDspPersistence {
    ctx: Arc<AppContext>,
}

impl TransferDspPersistence {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    /// Who the protocol writes as: an in-process flow on a process it already authorized.
    pub fn actor() -> UserInfo {
        UserInfo::system()
    }

    /// Stores a new process as `user` and reads it back by the pid that is ours.
    pub async fn open_process(
        &self,
        user: &UserInfo,
        cmd: &NewTransferProcessCommand,
    ) -> Outcome<TransferProcess> {
        let user = user.clone();
        let cmd = cmd.clone();
        let key = match cmd.role {
            TransferRole::Provider => PROVIDER_PID_KEY,
            _ => CONSUMER_PID_KEY,
        };
        let pid = cmd
            .identifiers
            .as_ref()
            .and_then(|ids| ids.get(key))
            .cloned()
            .ok_or_else(|| Errors::crazy("a new transfer process needs our pid"))?;
        self.ctx
            .atomically(|ctx| async move {
                let scoped = Self::new(ctx);
                scoped.ctx.processes().create(&user, &cmd).await?;
                scoped.reload(&pid).await
            })
            .await
    }

    /// The process stored under our own `id`, whoever owns it.
    pub async fn process_by_id(&self, id: &str) -> Outcome<Option<TransferProcess>> {
        let urn = id
            .parse::<Urn>()
            .map_err(|_| Errors::format(BadFormat::Received, format!("not a process id: {id}")))?;
        self.ctx
            .repos
            .transfer_process_repo()
            .get_transfer_process_by_id(&OwnerScope::All, &urn)
            .await
    }

    /// The process again after a write.
    async fn reload(&self, pid: &str) -> Outcome<TransferProcess> {
        self.hydrate_process(pid)
            .await?
            .ok_or_else(|| Errors::crazy(format!("transfer process {pid} vanished after a write")))
    }

    /// The pid this connector minted for the process.
    fn own_pid(process: &TransferProcess) -> Outcome<String> {
        let correlation = process.correlation();
        match process.role() {
            TransferRole::Provider => correlation.provider_pid.clone(),
            _ => correlation.consumer_pid.clone(),
        }
        .ok_or_else(|| Errors::crazy("stored transfer process has no pid of ours"))
    }

    /// The peer caused an inbound change, our own role an outbound one.
    fn caused_by(role: TransferRole, direction: Direction) -> TransferDSPStateAttribute {
        match (role, direction) {
            (TransferRole::Provider, Direction::Inbound)
            | (TransferRole::Consumer, Direction::Outbound) => {
                TransferDSPStateAttribute::ByConsumer
            }
            _ => TransferDSPStateAttribute::ByProvider,
        }
    }

    async fn write_message(
        &self,
        process: &TransferProcess,
        record: TransferMessageRecord,
        from: ProtocolState,
        to: ProtocolState,
    ) -> Outcome<()> {
        let cmd = NewTransferMessageCommand {
            id: None,
            transfer_process_id: process.id().clone(),
            visibility: None,
            owner: Some(process.owner().clone()),
            direction: record.direction,
            protocol: ProtocolId::Dsp2025_1,
            message_type: ProtocolMessageType(record.message.to_string().into()),
            state_transition_from: from,
            state_transition_to: to,
            envelope: record.envelope,
        };
        self.ctx.messages().create(&Self::actor(), &cmd).await?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl DspPersistenceTrait for TransferDspPersistence {
    type Process = TransferProcess;
    type State = TransferDSPState;
    type Message = TransferMessageRecord;

    async fn hydrate_process(&self, pid: &str) -> Outcome<Option<TransferProcess>> {
        self.ctx
            .repos
            .transfer_process_repo()
            .get_transfer_process_by_key_value(&OwnerScope::All, pid)
            .await
    }

    /// A process that left the state the rules saw is a conflict, so a terminated one is not
    /// brought back.
    async fn change_process_state(
        &self,
        process: &TransferProcess,
        change: TransferStateChange,
    ) -> Outcome<TransferProcess> {
        let from = process.state().clone();
        let to = ProtocolState(change.target.to_string().into());
        let attribute = Self::caused_by(process.role(), change.message.direction);
        let edit = EditTransferProcessCommand {
            state: Some(to.clone()),
            state_metadata: Some(StateMetadata {
                attribute: Some(attribute.to_string()),
                reason: change.reason,
                code: change.code,
            }),
            identifiers: None,
            properties: None,
            error_details: None,
        };
        let process_id = process.id().as_urn().clone();
        let own_pid = Self::own_pid(process)?;
        let message = change.message;
        self.ctx
            .atomically(|ctx| async move {
                let scoped = Self::new(ctx);
                if scoped.reload(&own_pid).await?.state() != &from {
                    return Err(Errors::transfer_changed());
                }
                scoped
                    .ctx
                    .processes()
                    .edit(&Self::actor(), &process_id, &edit)
                    .await?;
                let updated = scoped.reload(&own_pid).await?;
                scoped.write_message(&updated, message, from, to).await?;
                Ok(updated)
            })
            .await
    }

    async fn record_message(
        &self,
        process: &TransferProcess,
        message: TransferRecordedMessage,
    ) -> Outcome<()> {
        let from = ProtocolState(
            message
                .from
                .map_or_else(|| INITIAL_STATE.to_string(), |s| s.to_string())
                .into(),
        );
        let to = ProtocolState(message.to.to_string().into());
        let process = process.clone();
        let record = message.message;
        self.ctx
            .atomically(|ctx| async move {
                let scoped = Self::new(ctx);
                scoped.write_message(&process, record, from, to).await
            })
            .await
    }
}
