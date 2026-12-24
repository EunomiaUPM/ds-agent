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

use crate::engine::bindings::{BindingServices, BindingTrait, Bindings};
use crate::engine::dataplane_drivers::authentication::api_key::ApiKeyAuthenticator;
use crate::engine::dataplane_drivers::authentication::basic_config::BasicConfigAuthenticator;
use crate::engine::dataplane_drivers::authentication::bearer_token::BearerTokenAuthenticator;
use crate::engine::dataplane_drivers::authentication::no_auth::NoAuthAuthenticator;
use crate::engine::dataplane_drivers::authentication::no_op::NoOpAuthenticator;
use crate::engine::dataplane_drivers::authentication::oauth::OauthAuthenticator;
use crate::engine::dataplane_drivers::configuration::http_consumer_pull::HttpConsumerPullConfigurator;
use crate::engine::dataplane_drivers::configuration::http_consumer_push::HttpConsumerPushConfigurator;
use crate::engine::dataplane_drivers::pubsub::no_op::NoOpPubSubscriber;
use crate::engine::dataplane_drivers::{
    DataplaneDriver, DriverAuthenticatorTrait, DriverProxyConfiguratorTrait, DriverPubSubTrait,
};
use crate::engine::dataplane_manager::dataplane_context::DataplaneContext;
use crate::engine::runtime_parameters::KeystoreLookup;
use crate::entities::dataplane_transfers::{DataplaneRole, InteractionMode};
use crate::errors::DataplaneError;
use crate::relay::KafkaRelaySupervisor;
use connector_api::{AuthenticationConfig, ConnectorInstanceDto, InteractionConfig};
use std::sync::Arc;
use ymir_core::errors::Outcome;

/// Puts together the driver of a transfer; the provider's protocol comes from its binding.
pub struct DataplaneDriverFactory {
    services: BindingServices,
    bindings: Arc<Bindings>,
}

impl Default for DataplaneDriverFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl DataplaneDriverFactory {
    pub fn new() -> Self {
        Self {
            services: BindingServices {
                keystore: None,
                kafka: Arc::new(KafkaRelaySupervisor::default()),
            },
            bindings: Arc::new(Bindings::linked()),
        }
    }

    /// Attaches the keystore used to resolve driver credentials.
    pub fn with_keystore(mut self, keystore: Arc<dyn KeystoreLookup>) -> Self {
        self.services.keystore = Some(keystore);
        self
    }

    /// Attaches the shared supervisor managing `KafkaRelayWorker` tasks across transfers.
    pub fn with_kafka_supervisor(mut self, supervisor: Arc<KafkaRelaySupervisor>) -> Self {
        self.services.kafka = supervisor;
        self
    }

    /// The bindings the boot froze, instead of the linked ones.
    pub fn with_bindings(mut self, bindings: Arc<Bindings>) -> Self {
        self.bindings = bindings;
        self
    }
}

#[mockall::automock]
pub trait DataplaneDriverFactoryTrait: Send + Sync {
    fn get_or_create_driver(&self, context: &DataplaneContext) -> Outcome<DataplaneDriver>;
}

impl DataplaneDriverFactoryTrait for DataplaneDriverFactory {
    fn get_or_create_driver(&self, context: &DataplaneContext) -> Outcome<DataplaneDriver> {
        let authenticator = self.resolve_authenticator(context)?;
        let proxy_configurator = self.resolve_proxy_configurator(context)?;
        let subscriber = self.resolve_subscriber(context)?;
        Ok(DataplaneDriver {
            authenticator,
            proxy_configurator,
            subscriber,
        })
    }
}

impl DataplaneDriverFactory {
    fn resolve_authenticator(
        &self,
        context: &DataplaneContext,
    ) -> Outcome<Arc<dyn DriverAuthenticatorTrait>> {
        if let Some(connector_instance) = context.connector_instance() {
            match connector_instance.authentication_config {
                AuthenticationConfig::NoAuth => Ok(Arc::new(NoAuthAuthenticator)),
                AuthenticationConfig::BasicAuth(_) => Ok(Arc::new(BasicConfigAuthenticator)),
                AuthenticationConfig::BearerToken { .. } => Ok(Arc::new(BearerTokenAuthenticator)),
                AuthenticationConfig::ApiKey { .. } => Ok(Arc::new(ApiKeyAuthenticator)),
                AuthenticationConfig::OAuth2 { .. } => Ok(Arc::new(OauthAuthenticator::new(
                    self.services.keystore.clone(),
                ))),
            }
        } else {
            match context.dataplane_process_role() {
                DataplaneRole::Consumer => Ok(Arc::new(NoOpAuthenticator)),
                DataplaneRole::Provider => Err(DataplaneError::ConnectorNotAvailable.into()),
            }
        }
    }

    fn resolve_proxy_configurator(
        &self,
        context: &DataplaneContext,
    ) -> Outcome<Arc<dyn DriverProxyConfiguratorTrait>> {
        if let Some(connector_instance) = context.connector_instance() {
            let role = context.dataplane_process_role();
            let mode = context.dataplane_process_interaction_mode();
            let configurator = match role {
                DataplaneRole::Provider => self.binding(connector_instance)?.configurator(&mode),
                DataplaneRole::Consumer => None,
            };
            configurator.ok_or_else(|| {
                DataplaneError::NoDriverForCombination {
                    role: role.to_string(),
                    mode: mode.to_string(),
                }
                .into()
            })
        } else {
            match (
                context.dataplane_process_role(),
                context.dataplane_process_interaction_mode(),
            ) {
                (DataplaneRole::Consumer, InteractionMode::Pull) => {
                    Ok(Arc::new(HttpConsumerPullConfigurator))
                }
                (DataplaneRole::Consumer, InteractionMode::Push) => {
                    Ok(Arc::new(HttpConsumerPushConfigurator))
                }
                _ => Err(DataplaneError::ConnectorNotAvailable.into()),
            }
        }
    }

    fn resolve_subscriber(
        &self,
        context: &DataplaneContext,
    ) -> Outcome<Option<Arc<dyn DriverPubSubTrait>>> {
        if let Some(connector_instance) = context.connector_instance() {
            match context.dataplane_process_interaction_mode() {
                InteractionMode::Pull => Ok(None),
                InteractionMode::Push => Ok(Some(
                    self.binding(connector_instance)?.subscriber(&self.services),
                )),
            }
        } else {
            match context.dataplane_process_interaction_mode() {
                InteractionMode::Pull => Ok(None),
                InteractionMode::Push => Ok(Some(Arc::new(NoOpPubSubscriber))),
            }
        }
    }

    /// The binding of the protocol the connector speaks.
    fn binding(&self, connector: &ConnectorInstanceDto) -> Outcome<&Arc<dyn BindingTrait>> {
        let protocol = match &connector.interaction {
            InteractionConfig::Pull(p) => p.data_access.key(),
            InteractionConfig::Push(p) => p.subscribe.key(),
        };
        self.bindings.get(protocol).ok_or_else(|| {
            DataplaneError::UnsupportedProtocol {
                protocol: protocol.to_string(),
            }
            .into()
        })
    }
}
