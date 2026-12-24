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

//! What every agreement module uses: repos, events, ports, notices and the validity rules.

use std::sync::Arc;

use agreement_api::{AgreementNoticesTrait, NoAgreementNotices};
use events::EventSinkTrait;
use policy_spi::services::group_store::PolicyGroupStoreTrait;
use policy_store::{InMemoryPolicyStoreFactory, PolicyStore, PolicyStoreFactoryTrait};
use ymir_data::repo::sea_orm::{
    AutocommitUnitOfWorkFactory, JoinedUnitOfWorkFactory, ScopedContextTrait,
    SeaOrmUnitOfWorkFactory, UnitOfWork, UnitOfWorkFactoryTrait,
};
use ymir_module_loader::RootContext;

use crate::data::factory::DataFactory;
use crate::data::sea_orm::factory::SeaOrmDataFactory;
use crate::entities::agreement::AgreementValidity;
use crate::services::events::AgreementEvents;
use crate::setup::ports::AgreementPorts;

/// The agreement agent's context; a negotiation transaction scopes it to join its unit of work.
pub struct AppContext {
    pub repos: Arc<dyn DataFactory>,
    pub events: AgreementEvents,
    /// What the negotiation agent gives us.
    pub ports: AgreementPorts,
    pub policy_groups: Arc<dyn PolicyStoreFactoryTrait>,
    pub group_store: Arc<dyn PolicyGroupStoreTrait>,
    pub notices: Arc<dyn AgreementNoticesTrait>,
    pub validity: AgreementValidity,
    pub units: Arc<dyn UnitOfWorkFactoryTrait>,
}

impl AppContext {
    /// SeaORM repos on the shared pool, optional L2 group store, and transactional units of work.
    pub fn build(
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: AgreementPorts,
        notices: Arc<dyn AgreementNoticesTrait>,
        policies: PolicyStore,
        validity: AgreementValidity,
    ) -> Arc<Self> {
        Arc::new(Self {
            repos: Arc::new(SeaOrmDataFactory::new(root.db.clone())),
            events: AgreementEvents::new(events),
            ports,
            policy_groups: policies.factory,
            group_store: policies.groups,
            notices,
            validity,
            units: Arc::new(SeaOrmUnitOfWorkFactory::new(root.db.clone())),
        })
    }

    /// Over the given repos, in autocommit and without notices: for tests.
    pub fn bare(
        repos: Arc<dyn DataFactory>,
        events: Arc<dyn EventSinkTrait>,
        ports: AgreementPorts,
    ) -> Arc<Self> {
        let policy_groups = Arc::new(InMemoryPolicyStoreFactory::new());
        let group_store = policy_groups.group_store();
        Arc::new(Self {
            repos,
            events: AgreementEvents::new(events),
            ports,
            policy_groups,
            group_store,
            notices: Arc::new(NoAgreementNotices),
            validity: AgreementValidity::default(),
            units: Arc::new(AutocommitUnitOfWorkFactory),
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
            events: self.events.within(uow),
            ports: self.ports.clone(),
            policy_groups,
            group_store,
            notices: self.notices.clone(),
            validity: self.validity,
            units: Arc::new(JoinedUnitOfWorkFactory::new(uow)),
        })
    }

    fn units(&self) -> &Arc<dyn UnitOfWorkFactoryTrait> {
        &self.units
    }
}
