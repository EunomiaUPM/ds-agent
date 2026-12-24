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

//! What the connector uses: its config and its services.

use std::sync::Arc;

use events::EventSinkTrait;
use ymir_core::config::address::{HostSetConfigTrait, Transport};
use ymir_data::repo::sea_orm::SeaOrmUnitOfWorkFactory;
use ymir_module_loader::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::config::ConnectorSettings;
use crate::data::factory_sql::ConnectorRepoForSql;
use crate::services::connector_instance::service::ConnectorInstanceService;
use crate::services::connector_instance::ConnectorInstanceServiceTrait;
use crate::services::connector_template::service::ConnectorTemplateService;
use crate::services::connector_template::ConnectorTemplateServiceTrait;
use crate::setup::ports::ConnectorPorts;

/// The connector's context, over one repository.
pub struct AppContext {
    pub config: Arc<ConnectorSettings>,
    pub templates: Arc<dyn ConnectorTemplateServiceTrait>,
    pub instances: Arc<dyn ConnectorInstanceServiceTrait>,
    pub oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
}

impl AppContext {
    pub fn build(
        settings: &ConnectorSettings,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: ConnectorPorts,
    ) -> Arc<Self> {
        let repo = Arc::new(ConnectorRepoForSql::create_repo(root.db.clone()));
        let instances = ConnectorInstanceService::new(
            repo.clone(),
            ports.catalog,
            settings.address().hosts.url(Transport::Http),
        )
        .with_units(Arc::new(SeaOrmUnitOfWorkFactory::new(root.db.clone())))
        .with_event_sink(events.clone());
        let templates = ConnectorTemplateService::new(repo).with_event_sink(events);
        Arc::new(Self {
            config: Arc::new(settings.clone()),
            templates: Arc::new(templates),
            instances: Arc::new(instances),
            oauth_validator: root.validator.clone(),
        })
    }
}
