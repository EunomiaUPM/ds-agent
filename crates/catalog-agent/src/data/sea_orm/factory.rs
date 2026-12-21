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

//! The Postgres data factory.

use std::sync::Arc;

use sea_orm::DatabaseConnection;
use ymir_data::repo::sea_orm::Executor;

use crate::data::factory::DataFactory;
use crate::data::repo::auth_outbox::AuthOutboxRepoTrait;
use crate::data::repo::clauses::ClauseRepoTrait;
use crate::data::repo::governance::GovernanceRepoTrait;
use crate::data::repo::odrl_offer::OdrlOfferRepoTrait;
use crate::data::repo::policy_template::PolicyTemplateRepoTrait;
use crate::data::repo::resource::ResourceRepoTrait;
use crate::data::repo::schema::SchemaRepoTrait;
use crate::data::sea_orm::repos::auth_outbox::SeaOrmAuthOutboxRepo;
use crate::data::sea_orm::repos::clauses::SeaOrmClauseRepo;
use crate::data::sea_orm::repos::governance::SeaOrmGovernanceRepo;
use crate::data::sea_orm::repos::odrl_offer::SeaOrmOdrlOfferRepo;
use crate::data::sea_orm::repos::policy_template::SeaOrmPolicyTemplateRepo;
use crate::data::sea_orm::repos::resource::SeaOrmResourceRepo;
use crate::data::sea_orm::repos::schema::SeaOrmSchemaRepo;

/// Every repository over one connection pool or active SQL transaction.
pub struct SeaOrmDataFactory {
    resources: Arc<dyn ResourceRepoTrait>,
    offers: Arc<dyn OdrlOfferRepoTrait>,
    templates: Arc<dyn PolicyTemplateRepoTrait>,
    schemas: Arc<dyn SchemaRepoTrait>,
    clauses: Arc<dyn ClauseRepoTrait>,
    governance: Arc<dyn GovernanceRepoTrait>,
    outbox: Arc<dyn AuthOutboxRepoTrait>,
}

impl SeaOrmDataFactory {
    pub fn new(db: DatabaseConnection) -> Self {
        Self::from_executor(Executor::Pool(db))
    }

    pub fn from_executor(exec: Executor) -> Self {
        Self {
            resources: Arc::new(SeaOrmResourceRepo::new(exec.clone())),
            offers: Arc::new(SeaOrmOdrlOfferRepo::new(exec.clone())),
            templates: Arc::new(SeaOrmPolicyTemplateRepo::new(exec.clone())),
            schemas: Arc::new(SeaOrmSchemaRepo::new(exec.clone())),
            clauses: Arc::new(SeaOrmClauseRepo::new(exec.clone())),
            governance: Arc::new(SeaOrmGovernanceRepo::new(exec.clone())),
            outbox: Arc::new(SeaOrmAuthOutboxRepo::new(exec)),
        }
    }
}

impl DataFactory for SeaOrmDataFactory {
    fn resource_repo(&self) -> Arc<dyn ResourceRepoTrait> {
        self.resources.clone()
    }

    fn odrl_offer_repo(&self) -> Arc<dyn OdrlOfferRepoTrait> {
        self.offers.clone()
    }

    fn policy_template_repo(&self) -> Arc<dyn PolicyTemplateRepoTrait> {
        self.templates.clone()
    }

    fn schema_repo(&self) -> Arc<dyn SchemaRepoTrait> {
        self.schemas.clone()
    }

    fn clause_repo(&self) -> Arc<dyn ClauseRepoTrait> {
        self.clauses.clone()
    }

    fn governance_repo(&self) -> Arc<dyn GovernanceRepoTrait> {
        self.governance.clone()
    }

    fn auth_outbox_repo(&self) -> Arc<dyn AuthOutboxRepoTrait> {
        self.outbox.clone()
    }

    fn scoped(&self, exec: &Executor) -> Arc<dyn DataFactory> {
        Arc::new(Self::from_executor(exec.clone()))
    }
}
