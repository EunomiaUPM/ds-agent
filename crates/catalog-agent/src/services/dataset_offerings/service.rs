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

//! Offering service over the resource and offer services.

use std::sync::Arc;

use common::db::ScopedContextTrait;
use serde_json::json;
use urn::Urn;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::oauth::UserInfo;
use ymir_core::types::participants::Visibility;

use crate::entities::admin_document::AdminDocument;
use crate::entities::commands::{NewOdrlOfferCommand, NewResourceCommand};
use crate::entities::dataset_offering::{NewDatasetOfferingCommand, PolicyOfferingInput};
use crate::entities::graph::ResourceGraph;
use crate::entities::odrl_offer::CatalogEntityTypes;
use crate::entities::resource::CatalogResource;
use crate::entities::resource_kind::ResourceKind;
use crate::entities::vocab::Vocab;
use crate::services::dataset_offerings::{DatasetOffering, DatasetOfferingServiceTrait};
use crate::setup::context::{AppContext, CtxRef};

pub struct DatasetOfferingService {
    ctx: CtxRef,
}

impl DatasetOfferingService {
    const ODRL_USE: &'static str = "http://www.w3.org/ns/odrl/2/use";
    const ODRL_PROFILE: &'static str = "http://www.w3.org/ns/odrl/2/";

    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            ctx: CtxRef::Root(ctx),
        }
    }

    pub(crate) fn new_scoped(ctx: &Arc<AppContext>) -> Self {
        Self {
            ctx: CtxRef::Scoped(Arc::downgrade(ctx)),
        }
    }

    fn ctx(&self) -> Arc<AppContext> {
        self.ctx.upgrade()
    }

    /// The document as a resource of `kind`, or a malformed body.
    async fn read(body: &serde_json::Value, kind: ResourceKind) -> Outcome<AdminDocument> {
        let document = AdminDocument::read(body.clone()).await?;
        if document.kind != kind {
            return Err(Errors::format(
                BadFormat::Received,
                format!(
                    "the {} of an offering must be a {}",
                    kind.term(),
                    kind.term()
                ),
                None,
            ));
        }
        Ok(document)
    }

    /// The main resource of `kind`, which an offering falls back to.
    async fn main_on(ctx: &AppContext, kind: ResourceKind) -> Outcome<Urn> {
        ctx.resources()
            .main(kind)
            .await?
            .map(|r| r.id().clone())
            .ok_or_else(|| {
                Errors::missing_resource(
                    "main",
                    format!("the connector has no main {}", kind.term()),
                    None,
                )
            })
    }

    fn policy_command(
        policy: &PolicyOfferingInput,
        dataset: &CatalogResource,
    ) -> Outcome<NewOdrlOfferCommand> {
        let offer = json!({
            "profile": [policy.profile.as_deref().unwrap_or(Self::ODRL_PROFILE)],
            "permission": [{
                "action": policy.action.as_deref().unwrap_or(Self::ODRL_USE),
                "constraint": policy.constraints.clone().unwrap_or_default(),
            }],
        });
        Ok(NewOdrlOfferCommand {
            id: None,
            visibility: Some(dataset.owner().visibility.clone()),
            owner: Some(dataset.owner().clone()),
            odrl_offer: serde_json::from_value(offer)
                .map_err(|e| Errors::format(BadFormat::Received, e.to_string(), None))?,
            entity_id: dataset.id().clone(),
            entity_type: CatalogEntityTypes::Dataset,
            source_template_id: None,
            source_template_version: None,
            instantiation_parameters: None,
            description: Some(
                policy
                    .description
                    .clone()
                    .unwrap_or_else(|| "Dataset Usage Policy".to_string()),
            ),
            composition: None,
            references: Vec::new(),
        })
    }
}

#[async_trait::async_trait]
impl DatasetOfferingServiceTrait for DatasetOfferingService {
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn create_offering(
        &self,
        user: &UserInfo,
        offering: &NewDatasetOfferingCommand,
        visibility: Option<Visibility>,
    ) -> Outcome<DatasetOffering> {
        let dataset_doc = Self::read(&offering.dataset, ResourceKind::Dataset).await?;
        let mut distribution_doc =
            Self::read(&offering.distribution, ResourceKind::Distribution).await?;

        let root_ctx = self.ctx();
        let catalog = match dataset_doc.parent {
            Some(catalog) => catalog,
            None => Self::main_on(&root_ctx, ResourceKind::Catalog).await?,
        };
        let served = [
            Vocab::DCAT_ACCESS_SERVICE,
            Vocab::DCAT_ACCESS_URL,
            Vocab::DCAT_DOWNLOAD_URL,
        ];
        if !served.iter().any(|p| distribution_doc.description.has(p)) {
            let service = Self::main_on(&root_ctx, ResourceKind::DataService).await?;
            distribution_doc.description.put(
                Vocab::DCAT_ACCESS_SERVICE,
                vec![ResourceGraph::iri(service.as_ref())],
            );
        }

        let user = user.clone();
        let policy_input = offering.policy.clone();
        let created = root_ctx
            .atomically(|tx_ctx| async move {
                let dataset = tx_ctx
                    .resources()
                    .create(
                        &user,
                        &NewResourceCommand {
                            kind: ResourceKind::Dataset,
                            id: dataset_doc.id,
                            owner: None,
                            visibility,
                            parent: Some(catalog),
                            description: dataset_doc.description,
                        },
                    )
                    .await?;
                if distribution_doc
                    .parent
                    .as_ref()
                    .is_some_and(|p| p != dataset.id())
                {
                    return Err(Errors::format(
                        BadFormat::Received,
                        "the distribution of an offering belongs to its dataset",
                        None,
                    ));
                }
                let distribution = tx_ctx
                    .resources()
                    .create(
                        &user,
                        &NewResourceCommand {
                            kind: ResourceKind::Distribution,
                            id: distribution_doc.id,
                            owner: Some(dataset.owner().clone()),
                            visibility: Some(dataset.owner().visibility.clone()),
                            parent: Some(dataset.id().clone()),
                            description: distribution_doc.description,
                        },
                    )
                    .await?;
                let policy = match &policy_input {
                    Some(policy) => Some(
                        tx_ctx
                            .offers()
                            .create(&user, &Self::policy_command(policy, &dataset)?)
                            .await?,
                    ),
                    None => None,
                };
                Ok(DatasetOffering {
                    dataset,
                    distribution,
                    policy,
                })
            })
            .await?;

        if !root_ctx.defer_side_effects {
            root_ctx.cache.invalidate().await;
            root_ctx.registry().sync_saved(&created.dataset).await;
        }
        Ok(created)
    }
}
