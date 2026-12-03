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

use crate::engine::dataplane_drivers::DriverProxyConfiguratorTrait;
use crate::engine::dataplane_manager::dataplane_context::DataplaneContext;
use crate::engine::dataplane_manager::dataplane_proxy::{
    DataplaneProxy, DataplaneProxyEgress, DataplaneProxyIngress,
};
use crate::errors::DataplaneError;
use ymir_core::errors::Outcome;

#[derive(Debug)]
pub struct HttpConsumerPushConfigurator;

impl HttpConsumerPushConfigurator {
    fn configure_ingress(&self, context: &DataplaneContext) -> Outcome<DataplaneProxyIngress> {
        Ok(DataplaneProxyIngress::http_bearer(
            &context.dataplane_process().inner.id,
        ))
    }
    fn configure_egress(&self, context: &DataplaneContext) -> Outcome<DataplaneProxyEgress> {
        if let Some(dataplane_address) = context.forward_dataplane_address() {
            Ok(DataplaneProxyEgress::HttpProxy {
                path: dataplane_address.endpoint.clone(),
                token_type: dataplane_address.authorization_type.clone(),
                token: dataplane_address.authorization.clone(),
            })
        } else {
            Err(DataplaneError::MissingTransferContext {
                detail: "forward dataplane address".to_string(),
            }
            .into())
        }
    }
}

#[async_trait::async_trait]
impl DriverProxyConfiguratorTrait for HttpConsumerPushConfigurator {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "data-endpoint"))]
    async fn configure_proxy(&self, context: &DataplaneContext) -> Outcome<DataplaneContext> {
        let mut proxy = DataplaneProxy::new();
        let ingress = self.configure_ingress(context)?;
        let egress = self.configure_egress(context)?;
        proxy.set_ingress(ingress);
        proxy.set_egress(egress);
        let mut new_context = context.clone();
        new_context.set_proxy(proxy);
        Ok(new_context)
    }
}
