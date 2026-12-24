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

//! What every transfer module uses: config, repos, events, ports, the dataplane and the services
//! built on them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use common_flow::{IdempotencyStoreTrait, InMemoryIdempotencyStore, PostgresIdempotencyStore};
use dataplane_spi::entities::TransferProfile;
use dataplane_spi::hooks::DataPlaneFacadeTrait;
use events::EventSinkTrait;
use ymir_data::repo::sea_orm::{
    AutocommitUnitOfWorkFactory, JoinedUnitOfWorkFactory, ScopedContextTrait,
    SeaOrmUnitOfWorkFactory, UnitOfWork, UnitOfWorkFactoryTrait,
};
use ymir_module_loader::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::config::AgentSettings;
use crate::data::factory::DataFactory;
use crate::data::sea_orm::factory::SeaOrmDataFactory;
use crate::services::events::AgentEvents;
use crate::services::transfer_message::TransferMessageServiceTrait;
use crate::services::transfer_message::service::TransferMessageService;
use crate::services::transfer_process::TransferProcessServiceTrait;
use crate::services::transfer_process::service::TransferProcessService;
use crate::setup::ports::AgentPorts;

/// The transfer agent's context; every service, router, flow and loader keeps it whole.
pub struct AppContext {
    pub config: Arc<AgentSettings>,
    pub repos: Arc<dyn DataFactory>,
    pub events: AgentEvents,
    /// What the other agents give us.
    pub ports: AgentPorts,
    /// The data planes we mount, behind one facade the flows drive.
    pub dataplane: Arc<dyn DataPlaneFacadeTrait>,
    /// Profiles whose data plane does not decide each data access.
    unenforced: Vec<TransferProfile>,
    pub oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
    pub units: Arc<dyn UnitOfWorkFactoryTrait>,
    pub idempotency: Arc<dyn IdempotencyStoreTrait>,
    services: OnceLock<TransferServices>,
    own_services: AtomicBool,
}

/// The agent's own services; they keep the context, so they are attached once it exists.
#[derive(Clone)]
pub struct TransferServices {
    pub processes: Arc<dyn TransferProcessServiceTrait>,
    pub messages: Arc<dyn TransferMessageServiceTrait>,
}

impl TransferServices {
    /// The real services over the context's repos and events.
    pub fn own(ctx: &Arc<AppContext>) -> Self {
        Self {
            processes: Arc::new(TransferProcessService::new(ctx.clone())),
            messages: Arc::new(TransferMessageService::new(ctx.clone())),
        }
    }

    fn scoped(ctx: &Arc<AppContext>) -> Self {
        Self {
            processes: Arc::new(TransferProcessService::new_scoped(ctx)),
            messages: Arc::new(TransferMessageService::new_scoped(ctx)),
        }
    }
}

impl AppContext {
    /// SeaORM repos on the shared pool, transactional UoW, Postgres idempotency, and own services.
    pub fn build(
        settings: &AgentSettings,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: AgentPorts,
        dataplane: Arc<dyn DataPlaneFacadeTrait>,
        unenforced: Vec<TransferProfile>,
    ) -> Arc<Self> {
        let ctx = Self::with_persistence(
            Arc::new(settings.clone()),
            Arc::new(SeaOrmDataFactory::new(root.db.clone())),
            events,
            ports,
            dataplane,
            unenforced,
            root.validator.clone(),
            Arc::new(SeaOrmUnitOfWorkFactory::new(root.db.clone())),
            Arc::new(PostgresIdempotencyStore::new(root.db.clone(), "transfer")),
        );
        ctx.attach_own(TransferServices::own(&ctx));
        ctx
    }

    /// The context without services (autocommit + in-memory idempotency); `attach` completes it.
    pub fn bare(
        config: Arc<AgentSettings>,
        repos: Arc<dyn DataFactory>,
        events: Arc<dyn EventSinkTrait>,
        ports: AgentPorts,
        dataplane: Arc<dyn DataPlaneFacadeTrait>,
        unenforced: Vec<TransferProfile>,
        oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
    ) -> Arc<Self> {
        Self::with_persistence(
            config,
            repos,
            events,
            ports,
            dataplane,
            unenforced,
            oauth_validator,
            Arc::new(AutocommitUnitOfWorkFactory),
            Arc::new(InMemoryIdempotencyStore::new()),
        )
    }

    /// Builds a context with explicit unit-of-work factory and idempotency store.
    #[allow(clippy::too_many_arguments)]
    pub fn with_persistence(
        config: Arc<AgentSettings>,
        repos: Arc<dyn DataFactory>,
        events: Arc<dyn EventSinkTrait>,
        ports: AgentPorts,
        dataplane: Arc<dyn DataPlaneFacadeTrait>,
        unenforced: Vec<TransferProfile>,
        oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
        units: Arc<dyn UnitOfWorkFactoryTrait>,
        idempotency: Arc<dyn IdempotencyStoreTrait>,
    ) -> Arc<Self> {
        Arc::new(Self {
            config,
            repos,
            events: AgentEvents::new(events),
            ports,
            dataplane,
            unenforced,
            oauth_validator,
            units,
            idempotency,
            services: OnceLock::new(),
            own_services: AtomicBool::new(false),
        })
    }

    /// Attaches the services; only the first call counts.
    pub fn attach(&self, services: TransferServices) {
        let _ = self.services.set(services);
    }

    /// Attaches the agent's real services so transaction-scoped clones rebind them automatically.
    pub fn attach_own(&self, services: TransferServices) {
        if self.services.set(services).is_ok() {
            self.own_services.store(true, Ordering::Relaxed);
        }
    }

    /// Whether the data plane serving `profile` decides each data access; an unknown profile
    /// only passes when all of them do.
    pub fn enforces_access(&self, profile: Option<TransferProfile>) -> bool {
        match profile {
            Some(profile) => !self.unenforced.contains(&profile),
            None => self.unenforced.is_empty(),
        }
    }

    pub fn processes(&self) -> &Arc<dyn TransferProcessServiceTrait> {
        &self.services().processes
    }

    pub fn messages(&self) -> &Arc<dyn TransferMessageServiceTrait> {
        &self.services().messages
    }

    fn services(&self) -> &TransferServices {
        self.services
            .get()
            .expect("services are attached before any module runs")
    }
}

impl ScopedContextTrait for AppContext {
    fn scoped(self: &Arc<Self>, uow: &UnitOfWork) -> Arc<Self> {
        let Some(exec) = uow.executor() else {
            return self.clone();
        };
        let scoped = Arc::new(Self {
            config: self.config.clone(),
            repos: self.repos.scoped(exec),
            events: self.events.within(uow),
            ports: self.ports.clone(),
            dataplane: self.dataplane.clone(),
            unenforced: self.unenforced.clone(),
            oauth_validator: self.oauth_validator.clone(),
            units: Arc::new(JoinedUnitOfWorkFactory::new(uow)),
            idempotency: self.idempotency.clone(),
            services: OnceLock::new(),
            own_services: AtomicBool::new(self.own_services.load(Ordering::Relaxed)),
        });
        if self.own_services.load(Ordering::Relaxed) {
            scoped.attach_own(TransferServices::scoped(&scoped));
        } else if let Some(existing) = self.services.get() {
            scoped.attach(existing.clone());
        }
        scoped
    }

    fn units(&self) -> &Arc<dyn UnitOfWorkFactoryTrait> {
        &self.units
    }
}
