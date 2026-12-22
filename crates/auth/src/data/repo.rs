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

use std::sync::Arc;

use common_access::registered_dataset;
use sea_orm::DatabaseConnection;
use ymir_data::repo::sea_orm::SeaOrmRepo;
use ymir_data::repo::traits::received::{
    RecvGrantRepoTrait, RecvInteractionRepoTrait, RecvVerificationRepoTrait,
};
use ymir_data::repo::traits::sent::{
    SentGrantRepoTrait, SentInteractionRepoTrait, SentVerificationRepoTrait,
};
use ymir_data::repo::traits::shared::{
    ParticipantRelationRepoTrait, ParticipantRepoTrait, ResourceReqRepoTrait,
};
use ymir_dataspace::entities::{participant, participant_relation};
use ymir_gnap::entities::{
    received_grant, received_interaction, resource_req, sent_grant, sent_interaction,
};
use ymir_oid4vc::entities::{received_verification, sent_verification};

use super::{AuthRepoTrait, RegisteredDatasetRepoTrait};

/// Repository factory over one database connection.
pub struct AuthRepoForSql {
    sent_grant: Arc<dyn SentGrantRepoTrait>,
    sent_interaction: Arc<dyn SentInteractionRepoTrait>,
    sent_verification: Arc<dyn SentVerificationRepoTrait>,
    participant: Arc<dyn ParticipantRepoTrait>,
    participant_relation: Arc<dyn ParticipantRelationRepoTrait>,
    resource_req: Arc<dyn ResourceReqRepoTrait>,
    recv_grant: Arc<dyn RecvGrantRepoTrait>,
    recv_interaction: Arc<dyn RecvInteractionRepoTrait>,
    recv_verification: Arc<dyn RecvVerificationRepoTrait>,
    registered_dataset: Arc<dyn RegisteredDatasetRepoTrait>,
}

impl AuthRepoForSql {
    pub fn new(db: DatabaseConnection) -> Self {
        Self {
            sent_grant: Arc::new(SeaOrmRepo::<sent_grant::Entity>::new(db.clone())),
            sent_interaction: Arc::new(SeaOrmRepo::<sent_interaction::Entity>::new(db.clone())),
            sent_verification: Arc::new(SeaOrmRepo::<sent_verification::Entity>::new(db.clone())),
            participant: Arc::new(SeaOrmRepo::<participant::Entity>::new(db.clone())),
            participant_relation: Arc::new(SeaOrmRepo::<participant_relation::Entity>::new(
                db.clone(),
            )),
            resource_req: Arc::new(SeaOrmRepo::<resource_req::Entity>::new(db.clone())),
            recv_grant: Arc::new(SeaOrmRepo::<received_grant::Entity>::new(db.clone())),
            recv_interaction: Arc::new(SeaOrmRepo::<received_interaction::Entity>::new(db.clone())),
            recv_verification: Arc::new(SeaOrmRepo::<received_verification::Entity>::new(
                db.clone(),
            )),
            registered_dataset: Arc::new(SeaOrmRepo::<registered_dataset::Entity>::new(db)),
        }
    }
}

impl AuthRepoTrait for AuthRepoForSql {
    fn sent_grant(&self) -> Arc<dyn SentGrantRepoTrait> {
        self.sent_grant.clone()
    }

    fn sent_interaction(&self) -> Arc<dyn SentInteractionRepoTrait> {
        self.sent_interaction.clone()
    }

    fn sent_verification(&self) -> Arc<dyn SentVerificationRepoTrait> {
        self.sent_verification.clone()
    }

    fn participant(&self) -> Arc<dyn ParticipantRepoTrait> {
        self.participant.clone()
    }

    fn participant_relation(&self) -> Arc<dyn ParticipantRelationRepoTrait> {
        self.participant_relation.clone()
    }

    fn resource_req(&self) -> Arc<dyn ResourceReqRepoTrait> {
        self.resource_req.clone()
    }

    fn recv_grant(&self) -> Arc<dyn RecvGrantRepoTrait> {
        self.recv_grant.clone()
    }

    fn recv_interaction(&self) -> Arc<dyn RecvInteractionRepoTrait> {
        self.recv_interaction.clone()
    }

    fn recv_verification(&self) -> Arc<dyn RecvVerificationRepoTrait> {
        self.recv_verification.clone()
    }

    fn registered_dataset(&self) -> Arc<dyn RegisteredDatasetRepoTrait> {
        self.registered_dataset.clone()
    }
}
