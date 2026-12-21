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

//! What every negotiation module uses: config, repos, events, ports and the services built on them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use agreement_agent::services::agreement::AgreementServiceTrait;
use agreement_agent::services::agreement::service::AgreementService;
use common::flow::{IdempotencyStoreTrait, InMemoryIdempotencyStore, PostgresIdempotencyStore};
use events::EventSinkTrait;
use ymir_data::repo::sea_orm::{
    AutocommitUnitOfWorkFactory, JoinedUnitOfWorkFactory, ScopedContextTrait,
    SeaOrmUnitOfWorkFactory, UnitOfWork, UnitOfWorkFactoryTrait,
};
use ymir_module_loader::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::config::NegotiationSettings;
use crate::data::factory::DataFactory;
use crate::data::sea_orm::factory::SeaOrmDataFactory;
use crate::services::negotiation_message::NegotiationMessageServiceTrait;
use crate::services::negotiation_message::service::NegotiationMessageService;
use crate::services::negotiation_process::NegotiationProcessServiceTrait;
use crate::services::negotiation_process::service::NegotiationProcessService;
use crate::services::offer::OfferServiceTrait;
use crate::services::offer::service::OfferService;
use crate::setup::ports::NegotiationPorts;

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

/// The negotiation agent's context; every service, router, flow and loader keeps it whole.
pub struct AppContext {
    pub config: Arc<NegotiationSettings>,
    pub repos: Arc<dyn DataFactory>,
    pub events: Arc<dyn EventSinkTrait>,
    pub ports: NegotiationPorts,
    pub oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
    pub units: Arc<dyn UnitOfWorkFactoryTrait>,
    pub idempotency: Arc<dyn IdempotencyStoreTrait>,
    /// The hosted agreement agent's context, scoped with this one.
    pub agreement: Arc<agreement_agent::setup::context::AppContext>,
    services: OnceLock<NegotiationServices>,
    own_services: AtomicBool,
}

/// The agent's own services; they keep the context, so they are attached once it exists.
#[derive(Clone)]
pub struct NegotiationServices {
    pub processes: Arc<dyn NegotiationProcessServiceTrait>,
    pub messages: Arc<dyn NegotiationMessageServiceTrait>,
    pub offers: Arc<dyn OfferServiceTrait>,
    pub agreements: Arc<dyn AgreementServiceTrait>,
}

impl NegotiationServices {
    /// The real services over the context's repos and events.
    pub fn own(ctx: &Arc<AppContext>) -> Self {
        Self {
            processes: Arc::new(NegotiationProcessService::new(ctx.clone())),
            messages: Arc::new(NegotiationMessageService::new(ctx.clone())),
            offers: Arc::new(OfferService::new(ctx.clone())),
            agreements: Arc::new(AgreementService::new(ctx.agreement.clone())),
        }
    }

    fn scoped(ctx: &Arc<AppContext>) -> Self {
        Self {
            processes: Arc::new(NegotiationProcessService::new_scoped(ctx)),
            messages: Arc::new(NegotiationMessageService::new_scoped(ctx)),
            offers: Arc::new(OfferService::new_scoped(ctx)),
            agreements: Arc::new(AgreementService::new(ctx.agreement.clone())),
        }
    }
}

impl AppContext {
    /// SeaORM repos on the shared pool, transactional UoW, Postgres idempotency, and own services.
    pub fn build(
        config: &NegotiationSettings,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: NegotiationPorts,
        agreement: Arc<agreement_agent::setup::context::AppContext>,
    ) -> Arc<Self> {
        let ctx = Self::with_persistence(
            Arc::new(config.clone()),
            Arc::new(SeaOrmDataFactory::new(root.db.clone())),
            events,
            ports,
            root.validator.clone(),
            Arc::new(SeaOrmUnitOfWorkFactory::new(root.db.clone())),
            Arc::new(PostgresIdempotencyStore::new(
                root.db.clone(),
                "negotiation",
            )),
            agreement,
        );
        ctx.attach_own(NegotiationServices::own(&ctx));
        ctx
    }

    /// The context without services (autocommit + in-memory idempotency); `attach` completes it.
    pub fn bare(
        config: Arc<NegotiationSettings>,
        repos: Arc<dyn DataFactory>,
        events: Arc<dyn EventSinkTrait>,
        ports: NegotiationPorts,
        oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
        agreement: Arc<agreement_agent::setup::context::AppContext>,
    ) -> Arc<Self> {
        Self::with_persistence(
            config,
            repos,
            events,
            ports,
            oauth_validator,
            Arc::new(AutocommitUnitOfWorkFactory),
            Arc::new(InMemoryIdempotencyStore::new()),
            agreement,
        )
    }

    /// Builds a context with explicit unit-of-work factory and idempotency store.
    #[allow(clippy::too_many_arguments)]
    pub fn with_persistence(
        config: Arc<NegotiationSettings>,
        repos: Arc<dyn DataFactory>,
        events: Arc<dyn EventSinkTrait>,
        ports: NegotiationPorts,
        oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
        units: Arc<dyn UnitOfWorkFactoryTrait>,
        idempotency: Arc<dyn IdempotencyStoreTrait>,
        agreement: Arc<agreement_agent::setup::context::AppContext>,
    ) -> Arc<Self> {
        Arc::new(Self {
            config,
            repos,
            events,
            ports,
            oauth_validator,
            units,
            idempotency,
            agreement,
            services: OnceLock::new(),
            own_services: AtomicBool::new(false),
        })
    }

    /// Attaches the services; only the first call counts.
    pub fn attach(&self, services: NegotiationServices) {
        let _ = self.services.set(services);
    }

    /// Attaches the agent's real services so transaction-scoped clones rebind them automatically.
    pub fn attach_own(&self, services: NegotiationServices) {
        if self.services.set(services).is_ok() {
            self.own_services.store(true, Ordering::Relaxed);
        }
    }

    pub fn processes(&self) -> &Arc<dyn NegotiationProcessServiceTrait> {
        &self.services().processes
    }

    pub fn messages(&self) -> &Arc<dyn NegotiationMessageServiceTrait> {
        &self.services().messages
    }

    pub fn offers(&self) -> &Arc<dyn OfferServiceTrait> {
        &self.services().offers
    }

    pub fn agreements(&self) -> &Arc<dyn AgreementServiceTrait> {
        &self.services().agreements
    }

    fn services(&self) -> &NegotiationServices {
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
            agreement: self.agreement.scoped(uow),
            services: OnceLock::new(),
            own_services: AtomicBool::new(self.own_services.load(Ordering::Relaxed)),
        });
        if self.own_services.load(Ordering::Relaxed) {
            scoped.attach_own(NegotiationServices::scoped(&scoped));
        } else if let Some(existing) = self.services.get() {
            scoped.attach(existing.clone());
        }
        scoped
    }

    fn units(&self) -> &Arc<dyn UnitOfWorkFactoryTrait> {
        &self.units
    }
}
