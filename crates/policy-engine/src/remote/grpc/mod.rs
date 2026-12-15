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

//! gRPC policy extensions: each configured service is asked at boot which left operands it
//! measures (`Describe`), and those become pieces of the registry like any native one.

pub mod decl;
pub mod operand;

/// The generated `eunomia.policy.v1` contract.
pub mod proto {
    tonic::include_proto!("eunomia.policy.v1");
}

use std::time::Duration;

use common::extensions::{DeclTrait, GrpcExtensionConfig};
use policy_api::extensions::LeftOperandTrait;
use tonic::transport::Endpoint;
use ymir_core::errors::{Errors, Outcome};

use crate::remote::grpc::decl::GrpcLeftOperandDecl;
use crate::remote::grpc::proto::policy_extension_client::PolicyExtensionClient;
use crate::remote::grpc::proto::DescribeRequest;

/// The declarations the configured gRPC services bring, ready for the freezer.
pub struct GrpcExtensions;

impl GrpcExtensions {
    /// How long a service has to answer `Describe` before the pod refuses to start.
    const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(2);

    /// Asks every service what it measures; one that does not answer stops the boot.
    pub async fn describe(
        services: &[GrpcExtensionConfig],
    ) -> Outcome<Vec<Box<dyn DeclTrait<dyn LeftOperandTrait>>>> {
        let mut decls: Vec<Box<dyn DeclTrait<dyn LeftOperandTrait>>> = Vec::new();
        for service in services {
            let failed = |e: &dyn std::fmt::Display| {
                Errors::crazy(format!(
                    "EXT_GRPC_DESCRIBE: grpc[{}] did not answer Describe: {e}",
                    service.name
                ))
            };
            let channel = Endpoint::from_shared(service.endpoint.clone())
                .map_err(|e| failed(&e))?
                .connect_timeout(Self::DESCRIBE_TIMEOUT)
                .timeout(Duration::from_millis(service.timeout_ms))
                .connect_lazy();
            let mut client = PolicyExtensionClient::new(channel);
            let reply =
                tokio::time::timeout(Self::DESCRIBE_TIMEOUT, client.describe(DescribeRequest {}))
                    .await
                    .map_err(|e| failed(&e))?
                    .map_err(|e| failed(&e))?
                    .into_inner();
            for info in reply.operands {
                decls.push(Box::new(GrpcLeftOperandDecl::new(
                    service,
                    &reply.version,
                    info,
                    client.clone(),
                )));
            }
        }
        Ok(decls)
    }
}
