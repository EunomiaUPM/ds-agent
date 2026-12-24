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

//! An agreement `AppContext` over a mocked repository; doubles left out are bare mocks.

use std::sync::Arc;

use agreement_agent::data::factory::DataFactory;
use agreement_agent::data::repo::agreement::{AgreementRepoTrait, MockAgreementRepoTrait};
use agreement_agent::entities::agreement::AgreementValidity;
use agreement_agent::services::agreement::AgreementServiceTrait;
use agreement_agent::services::agreement::service::AgreementService;
use agreement_agent::services::events::AgreementEvents;
use agreement_agent::setup::AgreementPorts;
use agreement_agent::setup::context::AppContext;
use agreement_api::{AgreementNoticesTrait, MockAgreementNoticesTrait};
use events::NoopEventSink;
use policy_core::{MockPolicyCompilerTrait, PolicyCompilerTrait};
use policy_spi::services::group_store::PolicyGroupStoreTrait;
use policy_store::{InMemoryPolicyStoreFactory, PolicyStoreFactoryTrait};
use ymir_data::repo::sea_orm::AutocommitUnitOfWorkFactory;

#[derive(Clone)]
struct StubRepos {
    agreements: Arc<dyn AgreementRepoTrait>,
}

impl DataFactory for StubRepos {
    fn agreement_repo(&self) -> Arc<dyn AgreementRepoTrait> {
        self.agreements.clone()
    }

    fn scoped(&self, _exec: &ymir_data::repo::sea_orm::Executor) -> Arc<dyn DataFactory> {
        Arc::new(self.clone())
    }
}

pub struct TestContext {
    repo: Arc<dyn AgreementRepoTrait>,
    policy_groups: Arc<dyn PolicyStoreFactoryTrait>,
    notices: Arc<dyn AgreementNoticesTrait>,
    compiler: Arc<dyn PolicyCompilerTrait>,
    validity: AgreementValidity,
}

impl TestContext {
    pub fn new() -> Self {
        Self {
            repo: Arc::new(MockAgreementRepoTrait::new()),
            policy_groups: Arc::new(InMemoryPolicyStoreFactory::new()),
            notices: Arc::new(MockAgreementNoticesTrait::new()),
            compiler: Arc::new(MockPolicyCompilerTrait::new()),
            validity: AgreementValidity::default(),
        }
    }

    pub fn agreement_repo(mut self, repo: impl AgreementRepoTrait + 'static) -> Self {
        self.repo = Arc::new(repo);
        self
    }

    pub fn policy_groups(mut self, factory: impl PolicyStoreFactoryTrait + 'static) -> Self {
        self.policy_groups = Arc::new(factory);
        self
    }

    pub fn notices(mut self, notices: impl AgreementNoticesTrait + 'static) -> Self {
        self.notices = Arc::new(notices);
        self
    }

    pub fn compiler(mut self, compiler: Arc<dyn PolicyCompilerTrait>) -> Self {
        self.compiler = compiler;
        self
    }

    pub fn validity(mut self, validity: AgreementValidity) -> Self {
        self.validity = validity;
        self
    }

    pub fn group_store(&self) -> Arc<dyn PolicyGroupStoreTrait> {
        self.policy_groups.group_store()
    }

    pub fn build(self) -> Arc<AppContext> {
        let group_store = self.policy_groups.group_store();
        Arc::new(AppContext {
            repos: Arc::new(StubRepos {
                agreements: self.repo,
            }),
            policy_groups: self.policy_groups,
            group_store,
            events: AgreementEvents::new(Arc::new(NoopEventSink)),
            units: Arc::new(AutocommitUnitOfWorkFactory),
            notices: self.notices,
            ports: AgreementPorts {
                compiler: self.compiler,
            },
            validity: self.validity,
        })
    }

    pub fn service(self) -> Arc<dyn AgreementServiceTrait> {
        Arc::new(AgreementService::new(self.build()))
    }
}
