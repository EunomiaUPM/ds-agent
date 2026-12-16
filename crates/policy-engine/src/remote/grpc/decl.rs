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

//! A left operand a gRPC service declared, as the freezer sees it.

use std::sync::Arc;
use std::time::Duration;

use common::extensions::{DeclMeta, DeclTrait, ExtensionContext, GrpcExtensionConfig, Modality};
use policy_api::entities::{ContextPart, ValueKind};
use policy_api::extensions::LeftOperandTrait;
use serde_json::json;
use tonic::transport::Channel;
use ymir_core::errors::{Errors, Outcome};

use crate::remote::grpc::operand::GrpcLeftOperand;
use crate::remote::grpc::proto::policy_extension_client::PolicyExtensionClient;
use crate::remote::grpc::proto::{self, LeftOperandInfo};

pub struct GrpcLeftOperandDecl {
    /// The service name and the version it reported: its origin in the catalogue.
    name: &'static str,
    version: &'static str,
    info: LeftOperandInfo,
    replaces: bool,
    timeout: Duration,
    client: PolicyExtensionClient<Channel>,
}

impl GrpcLeftOperandDecl {
    pub fn new(
        service: &GrpcExtensionConfig,
        version: &str,
        info: LeftOperandInfo,
        client: PolicyExtensionClient<Channel>,
    ) -> Self {
        // Built once per boot; the catalogue keeps origins as static strings.
        let name: &'static str = Box::leak(service.name.clone().into_boxed_str());
        let version: &'static str = Box::leak(version.to_string().into_boxed_str());
        Self {
            replaces: service.replaces.contains(&info.key),
            name,
            version,
            info,
            timeout: Duration::from_millis(service.timeout_ms),
            client,
        }
    }

    fn kind(&self) -> Outcome<ValueKind> {
        match proto::ValueKind::try_from(self.info.kind) {
            Ok(proto::ValueKind::Number) => Ok(ValueKind::Number),
            Ok(proto::ValueKind::DateTime) => Ok(ValueKind::DateTime),
            Ok(proto::ValueKind::Duration) => Ok(ValueKind::Duration),
            Ok(proto::ValueKind::Text) => Ok(ValueKind::Text),
            Ok(proto::ValueKind::Bool) => Ok(ValueKind::Bool),
            Ok(proto::ValueKind::Concept) => Ok(ValueKind::Concept),
            _ => Err(Errors::crazy(format!(
                "grpc[{}] declares {} without a value kind",
                self.name, self.info.key
            ))),
        }
    }

    fn needs(&self) -> Outcome<&'static [ContextPart]> {
        let parts = self
            .info
            .needs
            .iter()
            .map(|n| match proto::ContextPart::try_from(*n) {
                Ok(proto::ContextPart::Clock) => Ok(ContextPart::Clock),
                Ok(proto::ContextPart::Peer) => Ok(ContextPart::Peer),
                Ok(proto::ContextPart::Grant) => Ok(ContextPart::Grant),
                Ok(proto::ContextPart::Offer) => Ok(ContextPart::Offer),
                Ok(proto::ContextPart::Agreement) => Ok(ContextPart::Agreement),
                Ok(proto::ContextPart::Request) => Ok(ContextPart::Request),
                Ok(proto::ContextPart::Usage) => Ok(ContextPart::Usage),
                Ok(proto::ContextPart::Credentials) => Ok(ContextPart::Credentials),
                Ok(proto::ContextPart::Dataspace) => Ok(ContextPart::Dataspace),
                Ok(proto::ContextPart::Claims) => Ok(ContextPart::Claims),
                _ => Err(Errors::crazy(format!(
                    "grpc[{}] declares an unknown context part for {}",
                    self.name, self.info.key
                ))),
            })
            .collect::<Outcome<Vec<_>>>()?;
        Ok(Box::leak(parts.into_boxed_slice()))
    }
}

impl DeclTrait<dyn LeftOperandTrait> for GrpcLeftOperandDecl {
    fn meta(&self) -> DeclMeta {
        let needs: Vec<String> = self
            .needs()
            .map(|parts| parts.iter().map(|p| format!("{p:?}")).collect())
            .unwrap_or_default();
        DeclMeta {
            key: self.info.key.clone(),
            crate_name: self.name,
            crate_version: self.version,
            modality: Modality::Grpc,
            replaces: self.replaces,
            description: Box::leak(self.info.description.clone().into_boxed_str()),
            details: json!({
                "kind": self.kind().ok(),
                "needs": needs,
                "cache_ttl_ms": self.info.cache_ttl_ms,
            }),
        }
    }

    fn build(&self, _cx: &ExtensionContext) -> Outcome<Arc<dyn LeftOperandTrait>> {
        Ok(Arc::new(GrpcLeftOperand::new(
            self.info.key.clone(),
            self.kind()?,
            self.needs()?,
            self.timeout,
            Duration::from_millis(self.info.cache_ttl_ms.into()),
            self.client.clone(),
        )))
    }
}
