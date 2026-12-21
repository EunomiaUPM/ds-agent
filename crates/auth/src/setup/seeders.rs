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

//! Boot seeders of the auth module, acting on its services in-process.

use std::sync::Arc;

use events::config::EventNodeIdentity;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_module_loader::{BootPhase, BootSeeder};

use crate::core::AuthCore;
use crate::modules::ParticipantModule;

/// Links the agent's own wallet as a participant when the auth plane does not know it yet.
#[derive(Clone)]
pub struct AuthSeeder {
    core: Arc<AuthCore>,
    node_identity: Arc<EventNodeIdentity>,
}

impl AuthSeeder {
    /// Acts on `core` in-process, as `UserInfo::system()`.
    pub fn new(core: Arc<AuthCore>, node_identity: Arc<EventNodeIdentity>) -> Self {
        Self {
            core,
            node_identity,
        }
    }
}

#[async_trait::async_trait]
impl BootSeeder for AuthSeeder {
    fn name(&self) -> &'static str {
        "self-participant"
    }

    /// In-process, so the participant exists before the first request is served.
    fn phase(&self) -> BootPhase {
        BootPhase::BeforeServe
    }

    async fn seed(&self) -> Outcome<()> {
        let user = UserInfo::system();
        let participant = self.core.get_myself(&user).await?;
        self.node_identity
            .set_participant_id(Some(participant.participant_id.clone()));
        tracing::info!(
            participant = participant.participant_id,
            "Self participant ready"
        );
        Ok(())
    }
}
