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

//! Wires the connector repository and its template/instance services once.

use std::sync::Arc;

use events::EventSinkTrait;
use ymir_core::config::address::{ApiAddress, HostSetConfigTrait, Transport};
use ymir_data::repo::sea_orm::SeaOrmUnitOfWorkFactory;
use ymir_module_loader::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use super::ConnectorPorts;
use crate::data::factory_sql::ConnectorRepoForSql;
use crate::services::connector_instance::service::ConnectorInstanceService;
use crate::services::connector_instance::ConnectorInstanceServiceTrait;
use crate::services::connector_template::service::ConnectorTemplateService;
use crate::services::connector_template::ConnectorTemplateServiceTrait;

#[derive(Clone)]
pub struct AppContext {
    pub template_svc: Arc<dyn ConnectorTemplateServiceTrait>,
    pub instance_svc: Arc<dyn ConnectorInstanceServiceTrait>,
    pub oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
}

impl AppContext {
    /// `address` is the catalog agent's, which hosts the connector.
    pub fn build(
        address: &ApiAddress,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: &ConnectorPorts,
    ) -> Self {
        let repo = Arc::new(ConnectorRepoForSql::create_repo(root.db.clone()));
        let mut instance_svc = ConnectorInstanceService::new(
            repo.clone(),
            ports.catalog.clone(),
            address.hosts.url(Transport::Http),
        )
        .with_units(Arc::new(SeaOrmUnitOfWorkFactory::new(root.db.clone())))
        .with_event_sink(events.clone());
        if let Some(guard) = &ports.transfer_guard {
            instance_svc = instance_svc.with_transfer_guard(guard.clone());
        }
        let instance_svc = Arc::new(instance_svc);
        let template_svc = Arc::new(ConnectorTemplateService::new(repo).with_event_sink(events));
        Self {
            template_svc,
            instance_svc,
            oauth_validator: root.validator.clone(),
        }
    }
}
