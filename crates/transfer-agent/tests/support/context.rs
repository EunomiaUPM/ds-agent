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

//! An `AppContext` over mocks; every double left out is a bare mock, so touching it fails.

use std::sync::Arc;

use common_access::facades::agreement::{AgreementFacadeTrait, MockAgreementFacadeTrait};
use common_access::facades::auth::AuthPorts;
use common_access::facades::auth::grants::{GrantsFacadeTrait, MockGrantsFacadeTrait};
use common_access::facades::auth::participants::{
    MockParticipantsFacadeTrait, ParticipantsFacadeTrait,
};
use common_access::facades::auth::registry::MockRegistryFacadeTrait;
use common_access::facades::catalog::{CatalogFacadeTrait, MockCatalogFacadeTrait};
use common_test_utils::grpc::StubTokenValidator;
use connector::{ConnectorInstanceFacadeTrait, MockConnectorInstanceFacadeTrait};
use dataplane_api::hooks::DataPlaneFacadeTrait;
use dataplane_api::hooks::MockDataPlaneFacadeTrait;
use events::NoopEventSink;
use transfer_agent::config::TransferSettings;
use transfer_agent::data::factory::DataFactory;
use transfer_agent::data::repo::transfer_message::{
    MockTransferMessageRepoTrait, TransferMessageRepoTrait,
};
use transfer_agent::data::repo::transfer_process::{
    MockTransferProcessRepoTrait, TransferProcessRepoTrait,
};
use transfer_agent::data::repo::transfer_process_identifier::{
    MockTransferIdentifierRepoTrait, TransferIdentifierRepoTrait,
};
use transfer_agent::services::dataflows::ExternalFlows;
use transfer_agent::services::transfer_message::TransferMessageServiceTrait;
use transfer_agent::services::transfer_message::service::TransferMessageService;
use transfer_agent::services::transfer_process::TransferProcessServiceTrait;
use transfer_agent::services::transfer_process::service::TransferProcessService;
use transfer_agent::setup::TransferPorts;
use transfer_agent::setup::context::{AppContext, TransferServices};
use ymir_cache::entity::{CacheBackend, CacheConfig};
use ymir_core::config::address::{ApiAddress, HostConfig, HostSetConfig};
use ymir_core::types::Live;

/// The repos a test hands in.
#[derive(Clone)]
struct StubRepos {
    processes: Arc<dyn TransferProcessRepoTrait>,
    messages: Arc<dyn TransferMessageRepoTrait>,
    identifiers: Arc<dyn TransferIdentifierRepoTrait>,
}

impl DataFactory for StubRepos {
    fn transfer_process_repo(&self) -> Arc<dyn TransferProcessRepoTrait> {
        self.processes.clone()
    }

    fn transfer_message_repo(&self) -> Arc<dyn TransferMessageRepoTrait> {
        self.messages.clone()
    }

    fn transfer_identifier_repo(&self) -> Arc<dyn TransferIdentifierRepoTrait> {
        self.identifiers.clone()
    }

    fn scoped(&self, _exec: &ymir_data::repo::sea_orm::Executor) -> Arc<dyn DataFactory> {
        Arc::new(self.clone())
    }
}

/// Builds an `AppContext`; services left out are the real ones over the given repos.
pub struct TestContext {
    repos: StubRepos,
    grants: Arc<dyn GrantsFacadeTrait>,
    mates: Arc<dyn ParticipantsFacadeTrait>,
    negotiation: Arc<dyn AgreementFacadeTrait>,
    catalog: Arc<dyn CatalogFacadeTrait>,
    connectors: Arc<dyn ConnectorInstanceFacadeTrait>,
    dataplane: Arc<dyn DataPlaneFacadeTrait>,
    dataplane_signals: Option<dataplane::DataplaneSignalReceiver>,
    unenforced: Vec<dataplane_api::entities::TransferProfile>,
    dataflows: Option<(Arc<dyn DataPlaneFacadeTrait>, Arc<ExternalFlows>)>,
    processes: Option<Arc<dyn TransferProcessServiceTrait>>,
    messages: Option<Arc<dyn TransferMessageServiceTrait>>,
}

impl TestContext {
    pub fn new() -> Self {
        Self {
            repos: StubRepos {
                processes: Arc::new(MockTransferProcessRepoTrait::new()),
                messages: Arc::new(MockTransferMessageRepoTrait::new()),
                identifiers: Arc::new(MockTransferIdentifierRepoTrait::new()),
            },
            grants: Arc::new(MockGrantsFacadeTrait::new()),
            mates: Arc::new(MockParticipantsFacadeTrait::new()),
            negotiation: Arc::new(MockAgreementFacadeTrait::new()),
            catalog: Arc::new(MockCatalogFacadeTrait::new()),
            connectors: Arc::new(MockConnectorInstanceFacadeTrait::new()),
            dataplane: Arc::new(MockDataPlaneFacadeTrait::new()),
            dataplane_signals: None,
            unenforced: Vec::new(),
            dataflows: None,
            processes: None,
            messages: None,
        }
    }

    pub fn process_repo(mut self, repo: impl TransferProcessRepoTrait + 'static) -> Self {
        self.repos.processes = Arc::new(repo);
        self
    }

    pub fn message_repo(mut self, repo: impl TransferMessageRepoTrait + 'static) -> Self {
        self.repos.messages = Arc::new(repo);
        self
    }

    pub fn identifier_repo(mut self, repo: impl TransferIdentifierRepoTrait + 'static) -> Self {
        self.repos.identifiers = Arc::new(repo);
        self
    }

    pub fn grants(mut self, grants: impl GrantsFacadeTrait + 'static) -> Self {
        self.grants = Arc::new(grants);
        self
    }

    pub fn mates(mut self, mates: impl ParticipantsFacadeTrait + 'static) -> Self {
        self.mates = Arc::new(mates);
        self
    }

    pub fn negotiation(mut self, negotiation: impl AgreementFacadeTrait + 'static) -> Self {
        self.negotiation = Arc::new(negotiation);
        self
    }

    pub fn catalog(mut self, catalog: impl CatalogFacadeTrait + 'static) -> Self {
        self.catalog = Arc::new(catalog);
        self
    }

    pub fn connectors(mut self, connectors: impl ConnectorInstanceFacadeTrait + 'static) -> Self {
        self.connectors = Arc::new(connectors);
        self
    }

    pub fn dataplane(mut self, dataplane: impl DataPlaneFacadeTrait + 'static) -> Self {
        self.dataplane = Arc::new(dataplane);
        self
    }

    pub fn dataplane_signals(mut self, rx: dataplane::DataplaneSignalReceiver) -> Self {
        self.dataplane_signals = Some(rx);
        self
    }

    /// Profiles whose data plane does not decide each data access.
    pub fn unenforced(mut self, profiles: &[dataplane_api::entities::TransferProfile]) -> Self {
        self.unenforced = profiles.to_vec();
        self
    }

    /// Serves the flows of other control planes over `native`.
    pub fn dataflows(
        mut self,
        native: impl DataPlaneFacadeTrait + 'static,
        flows: Arc<ExternalFlows>,
    ) -> Self {
        self.dataflows = Some((Arc::new(native), flows));
        self
    }

    pub fn processes(mut self, service: impl TransferProcessServiceTrait + 'static) -> Self {
        self.processes = Some(Arc::new(service));
        self
    }

    pub fn messages(mut self, service: impl TransferMessageServiceTrait + 'static) -> Self {
        self.messages = Some(Arc::new(service));
        self
    }

    pub fn build(self) -> Arc<AppContext> {
        let mut ports = TransferPorts::stubbed(
            AuthPorts {
                participants: self.mates,
                grants: self.grants,
                registry: Arc::new(MockRegistryFacadeTrait::new()),
            },
            self.negotiation,
            self.catalog,
            self.connectors,
            self.dataplane,
        )
        .with_unenforced(self.unenforced);
        if let Some((native, flows)) = self.dataflows {
            ports = ports.with_dataflows(native, flows);
        }
        if let Some(rx) = self.dataplane_signals {
            ports = ports.with_dataplane_signals(rx);
        }
        let ctx = AppContext::bare(
            transfer_config_fixture(),
            Arc::new(self.repos),
            Arc::new(NoopEventSink),
            ports,
            Arc::new(StubTokenValidator),
        );
        if self.processes.is_none() && self.messages.is_none() {
            ctx.attach_own(TransferServices::own(&ctx));
        } else {
            let processes = self
                .processes
                .unwrap_or_else(|| Arc::new(TransferProcessService::new(ctx.clone())));
            let messages = self
                .messages
                .unwrap_or_else(|| Arc::new(TransferMessageService::new(ctx.clone())));
            ctx.attach(TransferServices {
                processes,
                messages,
            });
        }
        ctx
    }
}

/// The agent at `http://localhost`, with the default `proxy` section and no cache.
fn transfer_config_fixture() -> Arc<TransferSettings> {
    let http = HostConfig {
        protocol: "http".to_string(),
        host: "localhost".to_string(),
        port: None,
        internal_port: None,
    };
    let address = ApiAddress::new(HostSetConfig { http, grpc: None }, "v1");
    let cache = CacheConfig {
        backend: CacheBackend::None,
        ..CacheConfig::default()
    };
    Arc::new(TransferSettings::new(&address, Live::default(), &cache))
}
