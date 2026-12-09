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

use crate::data::factory_sql::ConnectorRepoForSql;
use crate::services::connector_instance::service::ConnectorInstanceService;
use crate::services::connector_instance::ConnectorInstanceServiceTrait;
use crate::services::connector_template::service::ConnectorTemplateService;
use crate::services::connector_template::ConnectorTemplateServiceTrait;
use crate::setup::ports::ConnectorPorts;
use common::config::services::CatalogConfig;
use common::db::SeaOrmUnitOfWorkFactory;
use ymir_config::traits::CommonConfigTrait;
use ymir_config::traits::HostsConfigTrait;
use ymir_config::types::HostType;
use ymir_module_loader::root_context::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

#[derive(Clone)]
pub struct AppContext {
    pub config: Arc<CatalogConfig>,
    pub template_svc: Arc<dyn ConnectorTemplateServiceTrait>,
    pub instance_svc: Arc<dyn ConnectorInstanceServiceTrait>,
    pub oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
}

impl AppContext {
    pub fn build(
        config: &CatalogConfig,
        root: &RootContext,
        events: Arc<dyn events::EventSinkTrait>,
        ports: &ConnectorPorts,
    ) -> Self {
        let repo = Arc::new(ConnectorRepoForSql::create_repo(root.db.clone()));
        let mut instance_svc = ConnectorInstanceService::new(
            repo.clone(),
            ports.catalog.clone(),
            config.common().get_host(HostType::Http),
        )
        .with_units(Arc::new(SeaOrmUnitOfWorkFactory::new(root.db.clone())))
        .with_event_sink(events.clone());
        if let Some(guard) = &ports.transfer_guard {
            instance_svc = instance_svc.with_transfer_guard(guard.clone());
        }
        let instance_svc = Arc::new(instance_svc);
        let template_svc = Arc::new(ConnectorTemplateService::new(repo).with_event_sink(events));
        Self {
            config: Arc::new(config.clone()),
            template_svc,
            instance_svc,
            oauth_validator: root.validator.clone(),
        }
    }
}
