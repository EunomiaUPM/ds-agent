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

//! What the doors and workers of the dataplane use: config, repository, events, ports, services
//! and the engine.

use std::sync::Arc;
use std::time::Duration;

use events::EventSinkTrait;
use ymir_core::errors::Outcome;
use ymir_module_loader::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::cache::L1DataplaneTransferCache;
use crate::config::DataplaneSettings;
use crate::data::factory_trait::DataplaneRepoTrait;
use crate::data::sea_orm::SeaOrmDataFactory;
use crate::engine::dataplane_drivers::authentication::OAuthTokenRefresher;
use crate::engine::dataplane_drivers::keystore_lookup::KeystoreClientImpl;
use crate::engine::dataplane_manager::dataplane_driver_factory::DataplaneDriverFactory;
use crate::engine::dataplane_manager::dataplane_manager::DataplaneManager;
use crate::engine::runtime_parameters::KeystoreLookup;
use crate::entities::dataplane_transfers::DataplaneTransferDto;
use crate::proxy::{DataAccessGate, DeliveryTracker, ProxyAuditSender};
use crate::relay::{KafkaLeaseManager, KafkaRelaySupervisor, RdkafkaConsumerFactory};
use crate::services::connector_uses::ConnectorUsesService;
use crate::services::dataplane_transfer_logs::service::DataplaneTransferLogsService;
use crate::services::dataplane_transfers::service::DataplaneTransferService;
use crate::services::transfer_events::service::TransferEventsService;
use crate::setup::ports::DataplanePorts;
use crate::workers::ProxyAuditWorker;

/// The dataplane's context, over one repository.
pub struct AppContext {
    pub config: Arc<DataplaneSettings>,
    pub repo: Arc<dyn DataplaneRepoTrait>,
    pub events: Arc<dyn EventSinkTrait>,
    /// What the transfer agent gives us.
    pub ports: DataplanePorts,
    pub transfers: Arc<DataplaneTransferService>,
    pub transfer_logs: Arc<DataplaneTransferLogsService>,
    pub transfer_events: Arc<TransferEventsService>,
    pub connector_uses: Arc<ConnectorUsesService>,
    /// The state machine of each transfer, over its drivers.
    pub manager: Arc<DataplaneManager>,
    pub kafka_supervisor: Arc<KafkaRelaySupervisor>,
    /// The PEP of data access.
    pub gate: Arc<DataAccessGate>,
    pub tracker: Arc<DeliveryTracker>,
    pub audit: ProxyAuditSender,
    pub keystore_lookup: Arc<KeystoreClientImpl>,
    pub oauth_refresher: Arc<OAuthTokenRefresher>,
    pub oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
}

impl AppContext {
    /// Key namespace and entity name of the cached transfers.
    const CACHE_NAMESPACE: &str = "ds_agent_dataplane";
    const CACHE_ENTITY: &str = "transfers";

    /// With the worker that writes what the proxy audits. The cache holds the transfers behind the
    /// L1; its Redis credentials come from the vault.
    pub async fn build(
        settings: &DataplaneSettings,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: DataplanePorts,
    ) -> Outcome<(Arc<Self>, ProxyAuditWorker)> {
        let config = Arc::new(settings.clone());
        let repo: Arc<dyn DataplaneRepoTrait> =
            Arc::new(SeaOrmDataFactory::create_repo(root.db.clone()));
        let tracker = Arc::new(DeliveryTracker::with_postgres(root.db.clone()));
        let kafka_lease = Arc::new(KafkaLeaseManager::with_postgres(root.db.clone()));
        let proxy = settings.proxy();
        let default_ttl = Duration::from_secs(proxy.policy_cache_ttl_secs);
        let access = ports.access.clone();
        let gate = Arc::new(
            DataAccessGate::new(access.policies, access.pdp, access.credentials)
                .with_default_ttl(default_ttl),
        );
        let secrets = root.cache_secrets().await;
        let l2 = settings
            .cache()
            .build::<DataplaneTransferDto>(
                Self::CACHE_NAMESPACE,
                Self::CACHE_ENTITY,
                secrets.as_ref(),
            )
            .await?;
        let cache = Arc::new(L1DataplaneTransferCache::shared(
            l2,
            L1DataplaneTransferCache::DEFAULT_TTL,
        ));
        let (audit, audit_worker) =
            ProxyAuditWorker::open(repo.clone(), ProxyAuditWorker::DEFAULT_CAPACITY);
        let audit_worker = audit_worker.with_events(events.clone());
        let connector_uses = Arc::new(ConnectorUsesService::new(
            repo.clone(),
            ports.connector.clone(),
        ));
        let transfers = Arc::new(
            DataplaneTransferService::new(repo.clone(), cache, connector_uses.clone())
                .with_events(events.clone()),
        );

        let secret_store = ports.keystore.secrets.clone();
        let keystore_lookup = Arc::new(KeystoreClientImpl::new(
            ports.keystore.parameters.clone(),
            secret_store.clone(),
        ));
        let keystore_dyn: Arc<dyn KeystoreLookup> = keystore_lookup.clone();
        let oauth_refresher = Arc::new(
            OAuthTokenRefresher::new(transfers.clone(), ports.connector.clone())
                .with_keystore(keystore_dyn.clone())
                .with_secret_store(secret_store.clone())
                .with_accept_invalid_certs(proxy.accept_invalid_certs)
                .with_allow_private_egress(proxy.allow_private_egress),
        );
        let kafka_factory =
            Arc::new(RdkafkaConsumerFactory::new().with_oauth_refresher(oauth_refresher.clone()));
        let kafka_supervisor = Arc::new(
            KafkaRelaySupervisor::new(kafka_lease, kafka_factory)
                .with_transfer_service(transfers.clone())
                .with_audit_sender(audit.clone())
                .with_repo(repo.clone())
                .with_tracker(tracker.clone())
                .with_gate(Some(gate.clone()))
                .with_signals(ports.signals.clone())
                .with_events(events.clone())
                .with_accept_invalid_certs(proxy.accept_invalid_certs)
                .with_allow_private_egress(proxy.allow_private_egress),
        );

        let manager =
            DataplaneManager::new(transfers.clone(), ports.connector.clone(), config.clone())
                .with_driver_factory(Arc::new(
                    DataplaneDriverFactory::new()
                        .with_keystore(keystore_dyn)
                        .with_kafka_supervisor(kafka_supervisor.clone())
                        .with_bindings(ports.bindings.clone()),
                ))
                .with_secret_store(secret_store)
                .with_signals(ports.signals.clone());

        let ctx = Self {
            config,
            transfer_logs: Arc::new(DataplaneTransferLogsService::new(repo.clone())),
            transfer_events: Arc::new(TransferEventsService::new(repo.clone())),
            repo,
            events,
            ports,
            transfers,
            connector_uses,
            manager: Arc::new(manager),
            kafka_supervisor,
            gate,
            tracker,
            audit,
            keystore_lookup,
            oauth_refresher,
            oauth_validator: root.validator.clone(),
        };
        Ok((Arc::new(ctx), audit_worker))
    }
}
