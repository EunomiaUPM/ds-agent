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

//! Loads what governance hides from the peer; the answer is the projection without it.

use std::sync::Arc;

use auth_api::VerifiedPeer;
use common_flow::{DspMessage, FlowCx, FlowTrait};
use serde_json::Value;
use ymir_core::errors::{Errors, Outcome};
use ymir_oauth::OwnerScope;

use crate::entities::resource_kind::ResourceKind;
use crate::protocols::dsp::entities::dsp_flow::{CatalogDspFacts, CatalogDspInput};
use crate::protocols::dsp::entities::message_types::CatalogDspMessageType;
use crate::protocols::dsp::services::dsp_catalog::DspCatalogServiceTrait;
use crate::setup::context::AppContext;

pub struct CatalogDspFlow {
    ctx: Arc<AppContext>,
    catalog: Arc<dyn DspCatalogServiceTrait>,
}

impl CatalogDspFlow {
    pub fn new(ctx: Arc<AppContext>, catalog: Arc<dyn DspCatalogServiceTrait>) -> Self {
        Self { ctx, catalog }
    }
}

#[async_trait::async_trait]
impl FlowTrait for CatalogDspFlow {
    type Key = CatalogDspMessageType;
    type Caller = VerifiedPeer;
    type Input = CatalogDspInput;
    type Facts = CatalogDspFacts;
    type Output = Value;

    const HEARS_PEERS: bool = true;

    fn heard(&self, peer: &VerifiedPeer, input: &CatalogDspInput) -> Option<DspMessage> {
        Some(input.heard_from(&peer.participant_id))
    }

    fn key(&self, input: &CatalogDspInput) -> CatalogDspMessageType {
        input.key()
    }

    async fn load(
        &self,
        cx: &FlowCx<'_, VerifiedPeer>,
        input: CatalogDspInput,
    ) -> Outcome<CatalogDspFacts> {
        let peer = cx.caller.participant_id.clone();
        let hidden = self.ctx.governance().hidden(&peer).await?;
        let dataset = match input {
            CatalogDspInput::Catalog(_) => None,
            CatalogDspInput::Dataset(id) => {
                let dataset = self
                    .ctx
                    .repos
                    .resource_repo()
                    .get_by_id(&OwnerScope::All, &id)
                    .await?
                    .filter(|r| r.kind() == ResourceKind::Dataset && r.catalog_id().is_some())
                    .ok_or_else(|| Errors::missing_resource(id.to_string(), "dataset not found"))?;
                Some(dataset.id().clone())
            }
        };
        Ok(CatalogDspFacts {
            peer,
            dataset,
            hidden,
        })
    }

    async fn apply(
        &self,
        _cx: &FlowCx<'_, VerifiedPeer>,
        facts: CatalogDspFacts,
        _reply: Option<Value>,
    ) -> Outcome<Value> {
        match &facts.dataset {
            Some(id) => self.catalog.dataset(id, &facts.hidden).await,
            None => self.catalog.catalog(&facts.hidden).await,
        }
    }
}
