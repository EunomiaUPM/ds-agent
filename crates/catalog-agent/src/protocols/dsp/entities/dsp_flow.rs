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

//! What a peer asks of the catalog and what is known before answering it.

use std::collections::HashSet;

use common_flow::DspMessage;
use common_rdf::RdfMessage;
use policy_core::{Governed, PolicySubjectTrait, PolicyTarget};
use policy_spi::entities::{EvalContextBuilder, PeerContext};
use serde_json::Value;
use urn::Urn;

use crate::protocols::dsp::entities::message_types::CatalogDspMessageType;
use crate::protocols::dsp::entities::rdf_extractor_dsp::DspCatalog;

#[derive(Clone)]
pub enum CatalogDspInput {
    Catalog(RdfMessage<DspCatalog>),
    /// A GET: it has no body.
    Dataset(Urn),
}

impl CatalogDspInput {
    pub fn key(&self) -> CatalogDspMessageType {
        match self {
            Self::Catalog(_) => CatalogDspMessageType::CatalogRequestMessage,
            Self::Dataset(_) => CatalogDspMessageType::DatasetRequestMessage,
        }
    }

    pub fn heard_from(&self, peer: &str) -> DspMessage {
        let (json, expanded) = match self {
            Self::Catalog(message) => (message.json.clone(), message.expanded.clone()),
            Self::Dataset(_) => (Value::Null, Value::Null),
        };
        DspMessage {
            peer: peer.to_string(),
            json,
            expanded,
        }
    }
}

pub struct CatalogDspFacts {
    pub peer: String,
    /// The dataset asked for, if any.
    pub dataset: Option<Urn>,
    /// Resources whose own governance hides them from this peer.
    pub hidden: HashSet<String>,
}

impl PolicySubjectTrait for CatalogDspFacts {
    /// A dataset request asks governance whether the peer may discover it; the catalog listing
    /// already left out what the peer may not.
    fn governed(&self) -> Option<Governed> {
        self.dataset.as_ref().map(|id| Governed {
            resource: id.to_string(),
            peer: self.peer.clone(),
        })
    }

    /// The catalog decides no contract.
    fn contract(&self) -> Option<PolicyTarget> {
        None
    }

    fn context(&self, cx: &mut EvalContextBuilder) {
        cx.peer(PeerContext {
            id: self.peer.clone(),
            dataspace: None,
        });
    }
}
