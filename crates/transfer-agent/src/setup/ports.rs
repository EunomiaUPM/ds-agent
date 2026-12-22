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

//! Ports transfer consumes from other agents: in-process in the monolith, over HTTP standalone.

use std::str::FromStr;
use std::sync::{Arc, Mutex};

use common_access::facades::agreement::AgreementFacadeTrait;
use common_access::facades::agreement::notices::{
    AgreementNoticesTrait, NoAgreementNotices, RedisAgreementNotices,
};
use common_access::facades::agreement::remote::AgreementRemoteFacade;
use common_access::facades::auth::AuthPorts;
use common_access::facades::catalog::remote::CatalogRemoteFacade;
use common_access::facades::catalog::{CatalogDistribution, CatalogFacadeTrait};
use connector::{
    ConnectorInstanceDto, ConnectorInstanceFacadeTrait, ConnectorInstanceRemoteFacade,
};
use dataplane::facade::DataPlaneLocalFacade;
use dataplane::setup::{DataplaneModule, DataplanePorts};
use dataplane::{DEFAULT_SIGNAL_CHANNEL_CAPACITY, DataplaneSignalReceiver, DataplaneSignalSender};
use dataplane_api::entities::TransferProfile;
use dataplane_api::extensions::DataPlanes;
use dataplane_remote::dps::DpsControlPlane;
use policy_api::services::group_store::PolicyGroupStoreTrait;
use policy_api::setup::FrozenExtensions;
use policy_store::{
    InMemoryPolicyGroupStore, PolicyGroupCacheBuilder, PolicyStoreFactoryTrait,
    SeaOrmPolicyStoreFactory,
};
use urn::Urn;
use ymir_cache::entity::{CacheBackend, CacheConfig, CacheSecrets};
use ymir_core::errors::{Errors, Outcome};
use ymir_keystore::KeystoreStores;
use ymir_module_loader::RootContext;
use ymir_module_loader::config::ConnectionConfigTrait;

use crate::config::{TransferAgentConfig, TransferSettings};
use crate::data::factory::DataFactory;
use crate::data::sea_orm::factory::SeaOrmDataFactory;
use crate::protocols::dsp::facades::dataplane_facade::DataPlaneRouter;
use crate::services::data_access::DataAccessAgreements;
use crate::services::dataflows::ExternalFlows;
use crate::services::policy_store::AgreementPolicyStore;
use crate::setup::points::TransferPoints;
use dataplane::proxy::{DataAccessGate, TransferPolicyPortTrait};
use dataplane_api::hooks::DataPlaneFacadeTrait;
use policy_api::services::credentials::CredentialSource;
use policy_api::services::decision::PolicyDecisionPointTrait;

/// Ports the transfer agent consumes: auth, the agreement and catalog contracts, the
/// connector instances the catalog hosts, and its own dataplane.
#[derive(Clone)]
pub struct TransferPorts {
    pub auth: AuthPorts,
    pub agreements: Arc<dyn AgreementFacadeTrait>,
    pub policy_groups: Arc<dyn PolicyGroupStoreTrait>,
    pub remote_agreements: bool,
    /// Where the ends of agreements are heard.
    pub notices: Arc<dyn AgreementNoticesTrait>,
    pub catalog: Arc<dyn CatalogFacadeTrait>,
    pub connectors: Arc<dyn ConnectorInstanceFacadeTrait>,
    /// The hooks the DSP flows drive over the dataplane manager.
    pub dataplane: Arc<dyn DataPlaneFacadeTrait>,
    /// The dataplane module transfer registers; none when the dataplane is stubbed.
    dataplane_module: Option<DataplaneModule>,
    /// Receiver end of the dataplane-to-control-plane signal channel, claimed once by `DspContext`.
    dataplane_signals: Arc<Mutex<Option<DataplaneSignalReceiver>>>,
    /// Where remote data planes' callbacks go; none when every data plane is in the process.
    dataflow_callbacks: Option<DataplaneSignalSender>,
    /// Profiles whose data plane does not decide each data access.
    unenforced: Vec<TransferProfile>,
    /// The native data plane and the flows other control planes open on it, when served.
    dataflows: Option<(Arc<dyn DataPlaneFacadeTrait>, Arc<ExternalFlows>)>,
}

impl TransferPorts {
    /// Microservices: every agent is reached through its API, with the vault's service token.
    pub async fn remote(
        config: &TransferAgentConfig,
        root: &RootContext,
        events: Arc<dyn events::EventSinkTrait>,
        extensions: &FrozenExtensions,
        points: &TransferPoints,
    ) -> Outcome<Self> {
        let settings = config.settings();
        let peers = config.peers();
        let secrets = root.cache_secrets().await;
        let agreements: Arc<dyn AgreementFacadeTrait> = Arc::new(AgreementRemoteFacade::new(
            &peers.contracts,
            root.vault.clone(),
        ));
        let primary = SeaOrmPolicyStoreFactory::new(root.db.clone()).group_store();
        let policy_groups =
            PolicyGroupCacheBuilder::wrap(primary, settings.cache(), secrets.as_ref()).await?;
        let (signal_tx, signal_rx) = DataplaneSignalSender::open(DEFAULT_SIGNAL_CHANNEL_CAPACITY);
        let flows = Self::external_flows(extensions, points);
        let (gated, pdp, credentials) = Self::access(
            root,
            &agreements,
            &policy_groups,
            true,
            extensions,
            flows.clone(),
        );
        let ports = DataplanePorts::remote(&peers.catalog, root)
            .with_bindings(points.bindings.clone())
            .with_signals(signal_tx.clone())
            .with_access(gated, pdp, credentials);
        let module = Self::dataplane(&settings, root, events, &ports).await?;
        let dataflows = flows.map(|flows| Self::serve_dataflows(flows, &module));
        let is_prod = config.connection().is_prod;
        Ok(Self {
            auth: AuthPorts::remote(&peers.auth, root.vault.clone()).with_tck(is_prod),
            agreements,
            policy_groups,
            remote_agreements: true,
            notices: Self::notices(settings.cache(), secrets.as_ref())?,
            catalog: Arc::new(CatalogRemoteFacade::new(&peers.catalog, root.vault.clone())),
            connectors: Arc::new(ConnectorInstanceRemoteFacade::new(
                &peers.catalog,
                root.vault.clone(),
            )),
            dataplane: Self::router(&points.dataplanes, &module)?,
            dataplane_module: Some(module),
            dataplane_signals: Arc::new(Mutex::new(Some(signal_rx))),
            dataflow_callbacks: points.dataplanes.has_remote().then_some(signal_tx),
            unenforced: points.dataplanes.unenforced(),
            dataflows,
        })
    }

    /// Monolith: the owning agents' published contracts served in-process, reusing pre-built
    /// `(ParameterStore, SecretStore)` instances.
    #[allow(clippy::too_many_arguments)]
    pub async fn local(
        config: &TransferSettings,
        root: &RootContext,
        events: Arc<dyn events::EventSinkTrait>,
        extensions: &FrozenExtensions,
        points: &TransferPoints,
        auth: AuthPorts,
        agreements: Arc<dyn AgreementFacadeTrait>,
        policy_groups: Arc<dyn PolicyGroupStoreTrait>,
        catalog: Arc<dyn CatalogFacadeTrait>,
        connectors: Arc<dyn ConnectorInstanceFacadeTrait>,
        keystore_stores: Option<KeystoreStores>,
    ) -> Outcome<Self> {
        // The dataplane always runs inside transfer; only its connector lookups follow the mode.
        let (signal_tx, signal_rx) = DataplaneSignalSender::open(DEFAULT_SIGNAL_CHANNEL_CAPACITY);
        let flows = Self::external_flows(extensions, points);
        let (gated, pdp, credentials) = Self::access(
            root,
            &agreements,
            &policy_groups,
            false,
            extensions,
            flows.clone(),
        );
        let mut ports = DataplanePorts::local(connectors.clone())
            .with_bindings(points.bindings.clone())
            .with_signals(signal_tx.clone())
            .with_access(gated, pdp, credentials);
        if let Some(stores) = keystore_stores {
            ports = ports.with_keystore_stores(stores);
        }
        let module = Self::dataplane(config, root, events, &ports).await?;
        let dataflows = flows.map(|flows| Self::serve_dataflows(flows, &module));
        let secrets = root.cache_secrets().await;
        Ok(Self {
            auth,
            agreements,
            policy_groups,
            remote_agreements: false,
            notices: Self::notices(config.cache(), secrets.as_ref())?,
            catalog,
            connectors,
            dataplane: Self::router(&points.dataplanes, &module)?,
            dataplane_module: Some(module),
            dataplane_signals: Arc::new(Mutex::new(Some(signal_rx))),
            dataflow_callbacks: points.dataplanes.has_remote().then_some(signal_tx),
            unenforced: points.dataplanes.unenforced(),
            dataflows,
        })
    }

    /// The dataplane on the agent's address, its `proxy` section and the cache of processes.
    async fn dataplane(
        settings: &TransferSettings,
        root: &RootContext,
        events: Arc<dyn events::EventSinkTrait>,
        ports: &DataplanePorts,
    ) -> Outcome<DataplaneModule> {
        DataplaneModule::compose(
            settings.address(),
            settings.proxy().clone(),
            settings.cache(),
            root,
            events,
            ports,
        )
        .await
    }

    /// What the dataplane's gate decides with: the persisted policy groups of transfers, the
    /// frozen decision point, and the peer credentials PIP.
    fn access(
        root: &RootContext,
        agreements: &Arc<dyn AgreementFacadeTrait>,
        policy_groups: &Arc<dyn PolicyGroupStoreTrait>,
        remote_agreements: bool,
        extensions: &FrozenExtensions,
        flows: Option<Arc<ExternalFlows>>,
    ) -> (
        Arc<dyn TransferPolicyPortTrait>,
        Arc<dyn PolicyDecisionPointTrait>,
        CredentialSource,
    ) {
        let store = Arc::new(
            AgreementPolicyStore::new(
                agreements.clone(),
                extensions.compiler.clone(),
                extensions.compiled.clone(),
            )
            .with_groups(policy_groups.clone(), remote_agreements),
        );
        let processes = SeaOrmDataFactory::new(root.db.clone()).transfer_process_repo();
        let gated = DataAccessAgreements::new(processes, agreements.clone(), store, flows);
        (
            Arc::new(gated),
            extensions.pdp.clone(),
            extensions.credentials.clone(),
        )
    }

    /// The flows of other control planes, when the configuration serves them.
    fn external_flows(
        extensions: &FrozenExtensions,
        points: &TransferPoints,
    ) -> Option<Arc<ExternalFlows>> {
        points.serve_dataflows.then(|| {
            Arc::new(ExternalFlows::new(
                Arc::new(DpsControlPlane),
                extensions.compiler.clone(),
            ))
        })
    }

    /// Those flows over the composed module, always on the native data plane.
    fn serve_dataflows(
        flows: Arc<ExternalFlows>,
        module: &DataplaneModule,
    ) -> (Arc<dyn DataPlaneFacadeTrait>, Arc<ExternalFlows>) {
        flows.bind(module.transfers());
        let native = DataPlaneLocalFacade::new(module.local_manager());
        (Arc::new(native), flows)
    }

    /// The data planes, built once the module has made the native one's manager.
    fn router(
        dataplanes: &DataPlanes,
        module: &DataplaneModule,
    ) -> Outcome<Arc<dyn DataPlaneFacadeTrait>> {
        let planes = dataplanes.build(module.local_manager())?;
        Ok(Arc::new(DataPlaneRouter::new(planes)))
    }

    /// Ports over the given facades and no dataplane module, for tests.
    pub fn stubbed(
        auth: AuthPorts,
        agreements: Arc<dyn AgreementFacadeTrait>,
        catalog: Arc<dyn CatalogFacadeTrait>,
        connectors: Arc<dyn ConnectorInstanceFacadeTrait>,
        dataplane: Arc<dyn DataPlaneFacadeTrait>,
    ) -> Self {
        Self {
            auth,
            agreements,
            policy_groups: Arc::new(InMemoryPolicyGroupStore::new()),
            remote_agreements: false,
            notices: Arc::new(NoAgreementNotices),
            catalog,
            connectors,
            dataplane,
            dataplane_module: None,
            dataplane_signals: Arc::new(Mutex::new(None)),
            dataflow_callbacks: None,
            unenforced: Vec::new(),
            dataflows: None,
        }
    }

    /// Injects a custom [`PolicyGroupStoreTrait`] into stubbed ports for tests.
    pub fn with_policy_groups(mut self, groups: Arc<dyn PolicyGroupStoreTrait>) -> Self {
        self.policy_groups = groups;
        self
    }

    /// Injects a dataplane signal receiver (useful in tests with stubbed ports).
    pub fn with_dataplane_signals(self, rx: DataplaneSignalReceiver) -> Self {
        if let Ok(mut guard) = self.dataplane_signals.lock() {
            *guard = Some(rx);
        }
        self
    }

    /// Declares profiles whose data plane does not decide each access (tests with stubbed ports).
    pub fn with_unenforced(mut self, profiles: Vec<TransferProfile>) -> Self {
        self.unenforced = profiles;
        self
    }

    /// Serves the flows of other control planes over `native` (tests with stubbed ports).
    pub fn with_dataflows(
        mut self,
        native: Arc<dyn DataPlaneFacadeTrait>,
        flows: Arc<ExternalFlows>,
    ) -> Self {
        self.dataflows = Some((native, flows));
        self
    }

    pub fn dataflows(&self) -> Option<(Arc<dyn DataPlaneFacadeTrait>, Arc<ExternalFlows>)> {
        self.dataflows.clone()
    }

    /// Whether the data plane serving `profile` decides each data access; an unknown profile
    /// only passes when all of them do.
    pub fn enforces_access(&self, profile: Option<TransferProfile>) -> bool {
        match profile {
            Some(profile) => !self.unenforced.contains(&profile),
            None => self.unenforced.is_empty(),
        }
    }

    /// Claims the dataplane signal receiver once when composing the DSP background workers.
    pub fn take_dataplane_signals(&self) -> Option<DataplaneSignalReceiver> {
        self.dataplane_signals
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
    }

    pub fn dataflow_callbacks(&self) -> Option<DataplaneSignalSender> {
        self.dataflow_callbacks.clone()
    }

    pub fn dataplane_module(&self) -> Option<DataplaneModule> {
        self.dataplane_module.clone()
    }

    /// The dataplane's gate, when there is a dataplane with policies.
    pub fn gate(&self) -> Option<Arc<DataAccessGate>> {
        self.dataplane_module
            .as_ref()
            .and_then(DataplaneModule::gate)
    }

    /// Agreement notices over Redis pub/sub when `cache.backend` is Redis (credentials from the
    /// vault), else no-op.
    fn notices(
        cache: &CacheConfig,
        secrets: Option<&CacheSecrets>,
    ) -> Outcome<Arc<dyn AgreementNoticesTrait>> {
        match cache.backend {
            CacheBackend::Redis => Ok(Arc::new(RedisAgreementNotices::open(
                &cache.redis_url(secrets),
            )?)),
            _ => Ok(Arc::new(NoAgreementNotices)),
        }
    }

    /// The connector instance serving `target` in `format`: its dataset and distribution
    /// in parallel, then the instance behind it.
    pub async fn connector_for(&self, target: &Urn, format: &str) -> Outcome<ConnectorInstanceDto> {
        let (_, distribution) = tokio::try_join!(
            self.catalog.get_dataset(target),
            self.catalog.get_distribution_by_format(target, format),
        )?;
        self.connector_of(&distribution).await
    }

    /// The connector instance behind a distribution.
    pub async fn connector_of(
        &self,
        distribution: &CatalogDistribution,
    ) -> Outcome<ConnectorInstanceDto> {
        let distribution_id = Urn::from_str(&distribution.id)?;
        self.connectors
            .get_instance_by_distribution(&distribution_id)
            .await?
            // A distribution nobody bound a connector to cannot be transferred: the peer gets a
            // reason it can act on, not an internal error.
            .ok_or_else(|| {
                Errors::missing_resource(
                    distribution_id.to_string(),
                    format!("distribution {distribution_id} has no connector to serve it"),
                )
            })
    }
}
