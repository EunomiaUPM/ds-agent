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

//! What the other agents give transfer: over HTTP standalone, in-process in the monolith.

use std::sync::Arc;

use common_access::facades::agreement::AgreementFacadeTrait;
use common_access::facades::agreement::notices::{AgreementNotices, AgreementNoticesTrait};
use common_access::facades::agreement::remote::AgreementRemoteFacade;
use common_access::facades::auth::AuthPorts;
use common_access::facades::catalog::CatalogFacadeTrait;
use common_access::facades::catalog::remote::CatalogRemoteFacade;
use connector_api::{ConnectorInstanceFacadeTrait, ConnectorInstanceRemoteFacade};
use events::EventSinkTrait;
use policy_api::services::group_store::PolicyGroupStoreTrait;
use policy_store::PolicyStore;
use ymir_core::errors::Outcome;
use ymir_keystore::KeystoreStores;
use ymir_module_loader::RootContext;
use ymir_module_loader::config::ConnectionConfigTrait;

use crate::config::AgentConfig;

#[derive(Clone)]
pub struct AgentPorts {
    pub auth: AuthPorts,
    pub agreements: Arc<dyn AgreementFacadeTrait>,
    /// The compiled policies of the agreements.
    pub policy_groups: Arc<dyn PolicyGroupStoreTrait>,
    /// Whether the agreements live in another process, which is asked for the missing groups.
    pub remote_agreements: bool,
    /// Where the ends of agreements are heard.
    pub notices: Arc<dyn AgreementNoticesTrait>,
    pub catalog: Arc<dyn CatalogFacadeTrait>,
    /// The connector instances the catalog hosts.
    pub connectors: Arc<dyn ConnectorInstanceFacadeTrait>,
    /// Shared in a process: it remembers for some seconds the secrets it read.
    pub keystore: KeystoreStores,
}

impl AgentPorts {
    /// Every agent through its API, with the service token of the vault.
    pub async fn remote(
        config: &AgentConfig,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
    ) -> Outcome<Self> {
        let peers = config.peers();
        let is_prod = config.connection().is_prod;
        let secrets = root.cache_secrets().await;
        Ok(Self {
            auth: AuthPorts::remote(&peers.auth, root.vault.clone()).with_tck(is_prod),
            agreements: Arc::new(AgreementRemoteFacade::new(
                &peers.contracts,
                root.vault.clone(),
            )),
            policy_groups: PolicyStore::compose(config.cache(), root).await?.groups,
            remote_agreements: true,
            notices: AgreementNotices::open(config.cache(), secrets.as_ref())?,
            catalog: Arc::new(CatalogRemoteFacade::new(&peers.catalog, root.vault.clone())),
            connectors: Arc::new(ConnectorInstanceRemoteFacade::new(
                &peers.catalog,
                root.vault.clone(),
            )),
            keystore: KeystoreStores::build(root, events),
        })
    }
}
