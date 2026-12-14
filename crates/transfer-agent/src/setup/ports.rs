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

use common::config::services::TransferConfig;
use common::config::services::traits::TransferConfigTrait;
use common::facades::AuthPorts;
use common::facades::catalog::CatalogFacadeTrait;
use common::facades::catalog::remote::CatalogRemoteFacade;
use common::facades::negotiation::NegotiationFacadeTrait;
use common::facades::negotiation::remote::NegotiationRemoteFacade;
use connector::{
    ConnectorInstanceDto, ConnectorInstanceFacadeTrait, ConnectorInstanceRemoteFacade,
};
use dataplane::setup::{DataplaneModule, DataplanePorts, SharedKeystoreStores};
use dataplane::{DEFAULT_SIGNAL_CHANNEL_CAPACITY, DataplaneSignalReceiver, DataplaneSignalSender};
use dataplane_api::extensions::DataPlanes;
use policy_api::setup::FrozenExtensions;
use urn::Urn;
use ymir_config::traits::{CommonConfigTrait, ConnectionConfigTrait};
use ymir_core::errors::{Errors, Outcome};
use ymir_module_loader::root_context::RootContext;

use crate::data::factory::DataFactory;
use crate::data::sea_orm::factory::SeaOrmDataFactory;
use crate::protocols::dsp::facades::dataplane_facade::{DataPlaneFacadeTrait, DataPlaneRouter};
use crate::services::data_access::DataAccessAgreements;
use crate::services::policy_store::AgreementPolicyStore;
use dataplane::proxy::TransferAgreementsTrait;
use policy_api::services::decision::PolicyDecisionPointTrait;

/// Ports the transfer agent consumes: auth, the negotiation and catalog contracts, the
/// connector instances the catalog hosts, and its own dataplane.
#[derive(Clone)]
pub struct TransferPorts {
    pub auth: AuthPorts,
    pub negotiation: Arc<dyn NegotiationFacadeTrait>,
    pub catalog: Arc<dyn CatalogFacadeTrait>,
    pub connectors: Arc<dyn ConnectorInstanceFacadeTrait>,
    /// The hooks the DSP flows drive over the dataplane manager.
    pub dataplane: Arc<dyn DataPlaneFacadeTrait>,
    /// The dataplane module transfer registers; none when the dataplane is stubbed.
    dataplane_module: Option<DataplaneModule>,
    /// Receiver end of the dataplane-to-control-plane signal channel, claimed once by `DspContext`.
    dataplane_signals: Arc<Mutex<Option<DataplaneSignalReceiver>>>,
}

impl TransferPorts {
    /// Microservices: every agent is reached through its API.
    pub async fn remote(
        config: &TransferConfig,
        root: &RootContext,
        events: Arc<dyn events::EventSinkTrait>,
        extensions: &FrozenExtensions,
        dataplanes: &DataPlanes,
    ) -> Outcome<Self> {
        let negotiation: Arc<dyn NegotiationFacadeTrait> =
            Arc::new(NegotiationRemoteFacade::new(config.contracts()));
        let (signal_tx, signal_rx) = DataplaneSignalSender::open(DEFAULT_SIGNAL_CHANNEL_CAPACITY);
        let (agreements, pdp) = Self::access(root, &negotiation, extensions);
        let ports = DataplanePorts::remote(config, root)
            .with_signals(signal_tx)
            .with_access(agreements, pdp);
        let module = DataplaneModule::compose(config, root, events, &ports).await?;
        Ok(Self {
            auth: AuthPorts::remote(config.ssi_auth()).with_tck(config.common().is_prod()),
            negotiation,
            catalog: Arc::new(CatalogRemoteFacade::new(config.catalog())),
            connectors: Arc::new(ConnectorInstanceRemoteFacade::new(config.catalog())),
            dataplane: Self::router(dataplanes, &module)?,
            dataplane_module: Some(module),
            dataplane_signals: Arc::new(Mutex::new(Some(signal_rx))),
        })
    }

    /// Monolith: the owning agents' published contracts served in-process, reusing pre-built
    /// `(ParameterStore, SecretStore)` instances.
    #[allow(clippy::too_many_arguments)]
    pub async fn local(
        config: &TransferConfig,
        root: &RootContext,
        events: Arc<dyn events::EventSinkTrait>,
        extensions: &FrozenExtensions,
        dataplanes: &DataPlanes,
        auth: AuthPorts,
        negotiation: Arc<dyn NegotiationFacadeTrait>,
        catalog: Arc<dyn CatalogFacadeTrait>,
        connectors: Arc<dyn ConnectorInstanceFacadeTrait>,
        keystore_stores: Option<SharedKeystoreStores>,
    ) -> Outcome<Self> {
        // The dataplane always runs inside transfer; only its connector lookups follow the mode.
        let (signal_tx, signal_rx) = DataplaneSignalSender::open(DEFAULT_SIGNAL_CHANNEL_CAPACITY);
        let (agreements, pdp) = Self::access(root, &negotiation, extensions);
        let mut ports = DataplanePorts::local(connectors.clone())
            .with_signals(signal_tx)
            .with_access(agreements, pdp);
        if let Some(stores) = keystore_stores {
            ports = ports.with_keystore_stores(stores);
        }
        let module = DataplaneModule::compose(config, root, events, &ports).await?;
        Ok(Self {
            auth,
            negotiation,
            catalog,
            connectors,
            dataplane: Self::router(dataplanes, &module)?,
            dataplane_module: Some(module),
            dataplane_signals: Arc::new(Mutex::new(Some(signal_rx))),
        })
    }

    /// What the dataplane's gate decides with: the agreements of transfers, read from the
    /// process table, and the frozen decision point.
    fn access(
        root: &RootContext,
        negotiation: &Arc<dyn NegotiationFacadeTrait>,
        extensions: &FrozenExtensions,
    ) -> (
        Arc<dyn TransferAgreementsTrait>,
        Arc<dyn PolicyDecisionPointTrait>,
    ) {
        let store = Arc::new(AgreementPolicyStore::new(
            negotiation.clone(),
            extensions.compiler.clone(),
            extensions.compiled.clone(),
        ));
        let processes = SeaOrmDataFactory::new(root.db.clone()).transfer_process_repo();
        let agreements = DataAccessAgreements::new(processes, negotiation.clone(), store);
        (Arc::new(agreements), extensions.pdp.clone())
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
        negotiation: Arc<dyn NegotiationFacadeTrait>,
        catalog: Arc<dyn CatalogFacadeTrait>,
        connectors: Arc<dyn ConnectorInstanceFacadeTrait>,
        dataplane: Arc<dyn DataPlaneFacadeTrait>,
    ) -> Self {
        Self {
            auth,
            negotiation,
            catalog,
            connectors,
            dataplane,
            dataplane_module: None,
            dataplane_signals: Arc::new(Mutex::new(None)),
        }
    }

    /// Injects a dataplane signal receiver (useful in tests with stubbed ports).
    pub fn with_dataplane_signals(self, rx: DataplaneSignalReceiver) -> Self {
        if let Ok(mut guard) = self.dataplane_signals.lock() {
            *guard = Some(rx);
        }
        self
    }

    /// Claims the dataplane signal receiver once when composing the DSP background workers.
    pub fn take_dataplane_signals(&self) -> Option<DataplaneSignalReceiver> {
        self.dataplane_signals
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
    }

    pub fn dataplane_module(&self) -> Option<DataplaneModule> {
        self.dataplane_module.clone()
    }

    /// The connector instance serving `target` in `format`: its dataset and distribution
    /// in parallel, then the instance behind it.
    pub async fn connector_for(&self, target: &Urn, format: &str) -> Outcome<ConnectorInstanceDto> {
        let (_, distribution) = tokio::try_join!(
            self.catalog.get_dataset(target),
            self.catalog.get_distribution_by_format(target, format),
        )?;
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
