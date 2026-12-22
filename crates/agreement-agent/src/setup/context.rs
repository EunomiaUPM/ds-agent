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

//! What every agreement module uses: repos, events, units of work, notices and the validity rules.

use std::sync::Arc;

use common_access::facades::agreement::{AgreementNoticesTrait, notices::NoAgreementNotices};
use events::EventSinkTrait;
use policy_api::services::compiler::PolicyCompilerTrait;
use policy_api::services::group_store::PolicyGroupStoreTrait;
use policy_store::{InMemoryPolicyStoreFactory, PolicyStoreFactoryTrait, SeaOrmPolicyStoreFactory};
use ymir_data::repo::sea_orm::{
    AutocommitUnitOfWorkFactory, JoinedUnitOfWorkFactory, ScopedContextTrait,
    SeaOrmUnitOfWorkFactory, UnitOfWork, UnitOfWorkFactoryTrait,
};
use ymir_module_loader::RootContext;

use crate::data::factory::DataFactory;
use crate::data::sea_orm::factory::SeaOrmDataFactory;
use crate::entities::agreement::AgreementValidity;

/// The agreement agent's context; a negotiation transaction scopes it to join its unit of work.
pub struct AppContext {
    pub repos: Arc<dyn DataFactory>,
    pub policy_groups: Arc<dyn PolicyStoreFactoryTrait>,
    pub group_store: Arc<dyn PolicyGroupStoreTrait>,
    pub events: Arc<dyn EventSinkTrait>,
    pub units: Arc<dyn UnitOfWorkFactoryTrait>,
    pub notices: Arc<dyn AgreementNoticesTrait>,
    /// Compiles the agreement policy on activation; none leaves the default duration.
    pub compiler: Option<Arc<dyn PolicyCompilerTrait>>,
    pub validity: AgreementValidity,
}

impl AppContext {
    /// SeaORM repos on the shared pool, optional L2 group store, and transactional units of work.
    pub fn build(
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        notices: Arc<dyn AgreementNoticesTrait>,
        compiler: Arc<dyn PolicyCompilerTrait>,
        validity: AgreementValidity,
        group_store: Arc<dyn PolicyGroupStoreTrait>,
    ) -> Arc<Self> {
        let policy_groups: Arc<dyn PolicyStoreFactoryTrait> =
            Arc::new(SeaOrmPolicyStoreFactory::new(root.db.clone()));
        Arc::new(Self {
            repos: Arc::new(SeaOrmDataFactory::new(root.db.clone())),
            policy_groups,
            group_store,
            events,
            units: Arc::new(SeaOrmUnitOfWorkFactory::new(root.db.clone())),
            notices,
            compiler: Some(compiler),
            validity,
        })
    }

    /// Over the given repos, in autocommit, without notices or compiler: for tests.
    pub fn bare(repos: Arc<dyn DataFactory>, events: Arc<dyn EventSinkTrait>) -> Arc<Self> {
        let policy_groups = Arc::new(InMemoryPolicyStoreFactory::new());
        let group_store = policy_groups.group_store();
        Arc::new(Self {
            repos,
            policy_groups,
            group_store,
            events,
            units: Arc::new(AutocommitUnitOfWorkFactory),
            notices: Arc::new(NoAgreementNotices),
            compiler: None,
            validity: AgreementValidity::default(),
        })
    }
}

impl ScopedContextTrait for AppContext {
    fn scoped(self: &Arc<Self>, uow: &UnitOfWork) -> Arc<Self> {
        let Some(exec) = uow.executor() else {
            return self.clone();
        };
        let policy_groups = self.policy_groups.scoped(exec);
        let group_store = policy_groups.group_store();
        Arc::new(Self {
            repos: self.repos.scoped(exec),
            policy_groups,
            group_store,
            events: self
                .events
                .within(uow)
                .unwrap_or_else(|| self.events.clone()),
            units: Arc::new(JoinedUnitOfWorkFactory::new(uow)),
            notices: self.notices.clone(),
            compiler: self.compiler.clone(),
            validity: self.validity,
        })
    }

    fn units(&self) -> &Arc<dyn UnitOfWorkFactoryTrait> {
        &self.units
    }
}
