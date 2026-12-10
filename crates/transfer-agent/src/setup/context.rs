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

//! What every transfer module uses: config, repos, events, ports and the services built on them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use crate::data::factory::DataFactory;
use crate::data::sea_orm::factory::SeaOrmDataFactory;
use crate::services::transfer_message::TransferMessageServiceTrait;
use crate::services::transfer_message::service::TransferMessageService;
use crate::services::transfer_process::TransferProcessServiceTrait;
use crate::services::transfer_process::service::TransferProcessService;
use crate::setup::ports::TransferPorts;
use common::config::services::TransferConfig;
use common::db::{
    AutocommitUnitOfWorkFactory, JoinedUnitOfWorkFactory, ScopedContextTrait,
    SeaOrmUnitOfWorkFactory, UnitOfWork, UnitOfWorkFactoryTrait,
};
use common::flow::{IdempotencyStoreTrait, InMemoryIdempotencyStore, PostgresIdempotencyStore};
use events::EventSinkTrait;
use ymir_module_loader::root_context::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

/// Strong on the long-lived root context, weak on transaction-scoped clones so `Arc<TxCell>` drops cleanly.
#[derive(Clone)]
pub(crate) enum CtxRef {
    Root(Arc<AppContext>),
    Scoped(Weak<AppContext>),
}

impl CtxRef {
    pub(crate) fn upgrade(&self) -> Arc<AppContext> {
        match self {
            Self::Root(ctx) => ctx.clone(),
            Self::Scoped(weak) => weak
                .upgrade()
                .expect("scoped AppContext is alive while its services execute"),
        }
    }
}

/// The transfer agent's context; every service, router, flow and loader keeps it whole.
pub struct AppContext {
    pub config: Arc<TransferConfig>,
    pub repos: Arc<dyn DataFactory>,
    pub events: Arc<dyn EventSinkTrait>,
    pub ports: TransferPorts,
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
        config: &TransferConfig,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: TransferPorts,
    ) -> Arc<Self> {
        let ctx = Self::with_persistence(
            Arc::new(config.clone()),
            Arc::new(SeaOrmDataFactory::new(root.db.clone())),
            events,
            ports,
            root.validator.clone(),
            Arc::new(SeaOrmUnitOfWorkFactory::new(root.db.clone())),
            Arc::new(PostgresIdempotencyStore::new(root.db.clone(), "transfer")),
        );
        ctx.attach_own(TransferServices::own(&ctx));
        ctx
    }

    /// The context without services (autocommit + in-memory idempotency); `attach` completes it.
    pub fn bare(
        config: Arc<TransferConfig>,
        repos: Arc<dyn DataFactory>,
        events: Arc<dyn EventSinkTrait>,
        ports: TransferPorts,
        oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
    ) -> Arc<Self> {
        Self::with_persistence(
            config,
            repos,
            events,
            ports,
            oauth_validator,
            Arc::new(AutocommitUnitOfWorkFactory),
            Arc::new(InMemoryIdempotencyStore::new()),
        )
    }

    /// Builds a context with explicit unit-of-work factory and idempotency store.
    pub fn with_persistence(
        config: Arc<TransferConfig>,
        repos: Arc<dyn DataFactory>,
        events: Arc<dyn EventSinkTrait>,
        ports: TransferPorts,
        oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
        units: Arc<dyn UnitOfWorkFactoryTrait>,
        idempotency: Arc<dyn IdempotencyStoreTrait>,
    ) -> Arc<Self> {
        Arc::new(Self {
            config,
            repos,
            events,
            ports,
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
        let events = self
            .events
            .within(uow)
            .unwrap_or_else(|| self.events.clone());
        let scoped = Arc::new(Self {
            config: self.config.clone(),
            repos: self.repos.scoped(exec),
            events,
            ports: self.ports.clone(),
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
