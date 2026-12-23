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

//! Management plane of the catalog agent: the `{api}/catalog-agent` HTTP API and its gRPC mirror.

use std::sync::Arc;

use axum::Router;
use common_access::Access;
use common_dsp::routes::catalog;
use tonic::service::RoutesBuilder;
use ymir_core::config::address::AddressConfigTrait;
use ymir_module_loader::AgentModuleTrait;

use crate::entities::resource_kind::ResourceKind;
use crate::grpc::api::catalog_agent::catalog_resource_service_server::CatalogResourceServiceServer;
use crate::grpc::api::catalog_agent::odrl_offer_service_server::OdrlOfferServiceServer;
use crate::grpc::api::catalog_agent::policy_template_service_server::PolicyTemplateServiceServer;
use crate::grpc::api::FILE_DESCRIPTOR_SET;
use crate::grpc::odrl_offers::OdrlOfferGrpc;
use crate::grpc::policy_templates::PolicyTemplateGrpc;
use crate::grpc::resources::CatalogResourceGrpc;
use crate::http::catalog_exchange::CatalogExchangeRouter;
use crate::http::clauses::ClauseRouter;
use crate::http::dataset_offerings::DatasetOfferingRouter;
use crate::http::federation::FederationRouter;
use crate::http::governance::GovernanceRouter;
use crate::http::odrl_policies::OdrlOfferEntityRouter;
use crate::http::peer_catalogs::PeerCatalogRouter;
use crate::http::policy_templates::PolicyTemplateEntityRouter;
use crate::http::resource_policies::ResourcePoliciesRouter;
use crate::http::resources::ResourceRouter;
use crate::http::schemas::{PublicSchemaRouter, SchemaRouter};
use crate::setup::context::AppContext;
use crate::SERVICE_NAME;

pub struct CatalogAdminModule {
    ctx: Arc<AppContext>,
}

impl CatalogAdminModule {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    /// Mount prefix of this agent's own API, e.g. `/api/v1/catalog-agent`.
    fn base_path(&self) -> String {
        format!("{}/{SERVICE_NAME}", self.ctx.config.address().api_path())
    }

    /// The prefix and router of each kind of resource.
    fn resources(&self) -> Vec<(&'static str, Router)> {
        [
            (catalog::catalogs::PREFIX, ResourceKind::Catalog),
            (catalog::datasets::PREFIX, ResourceKind::Dataset),
            (catalog::dataset_series::PREFIX, ResourceKind::DatasetSeries),
            (catalog::distributions::PREFIX, ResourceKind::Distribution),
            (catalog::data_services::PREFIX, ResourceKind::DataService),
            (catalog::agents::PREFIX, ResourceKind::Agent),
            (
                catalog::catalog_records::PREFIX,
                ResourceKind::CatalogRecord,
            ),
        ]
        .into_iter()
        .map(|(prefix, kind)| (prefix, ResourceRouter::new(self.ctx.clone(), kind).router()))
        .collect()
    }
}

impl AgentModuleTrait for CatalogAdminModule {
    fn name(&self) -> &'static str {
        "catalog-admin"
    }

    fn http(&self) -> Option<(String, Router)> {
        let ctx = &self.ctx;
        let mut router = Router::new();
        for (prefix, mut resources) in self.resources() {
            if prefix == catalog::catalogs::PREFIX {
                resources = resources.merge(CatalogExchangeRouter::new(ctx.clone()).router());
            }
            router = router.nest(prefix, resources);
        }
        let router = router
            .nest(
                catalog::odrl_policies::PREFIX,
                OdrlOfferEntityRouter::new(ctx.clone()).router(),
            )
            .nest(
                catalog::policy_templates::PREFIX,
                PolicyTemplateEntityRouter::new(ctx.clone()).router(),
            )
            .nest(
                catalog::peer_catalogs::PREFIX,
                PeerCatalogRouter::new(ctx.clone()).router(),
            )
            .nest(
                catalog::federation::PREFIX,
                FederationRouter::new(ctx.clone()).router(),
            )
            .nest(
                catalog::dataset_offerings::PREFIX,
                DatasetOfferingRouter::new(ctx.clone()).router(),
            )
            .nest(
                catalog::schemas::PREFIX,
                SchemaRouter::new(ctx.clone()).router(),
            )
            .nest(
                catalog::governance::PREFIX,
                GovernanceRouter::new(ctx.clone()).router(),
            )
            .nest(
                catalog::clauses::PREFIX,
                ClauseRouter::new(ctx.clone()).router(),
            )
            .nest(
                catalog::resource_policies::PREFIX,
                ResourcePoliciesRouter::new(ctx.clone()).router(),
            )
            .route_layer(Access::management(ctx.oauth_validator.clone()))
            // Merged after the auth layer: schema URLs are dereferenced by anyone.
            .nest(
                catalog::public::PREFIX,
                PublicSchemaRouter::new(ctx.clone()).router(),
            );
        Some((self.base_path(), router))
    }

    fn grpc(&self, routes: &mut RoutesBuilder) {
        routes
            .add_service(CatalogResourceServiceServer::new(CatalogResourceGrpc::new(
                self.ctx.clone(),
            )))
            .add_service(OdrlOfferServiceServer::new(OdrlOfferGrpc::new(
                self.ctx.clone(),
            )))
            .add_service(PolicyTemplateServiceServer::new(PolicyTemplateGrpc::new(
                self.ctx.clone(),
            )));
    }

    fn grpc_descriptors(&self) -> Vec<&'static [u8]> {
        vec![FILE_DESCRIPTOR_SET]
    }
}
