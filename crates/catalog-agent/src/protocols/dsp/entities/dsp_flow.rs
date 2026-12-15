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

use policy_api::checkpoint::PolicySubjectTrait;
use policy_api::entities::{EvalContextBuilder, PeerContext, PolicyTarget};
use urn::Urn;

use crate::protocols::dsp::entities::message_types::CatalogDspMessageType;
use crate::protocols::dsp::entities::protocol_fields::CatalogProtocolFields;

pub enum CatalogDspInput {
    Catalog(CatalogProtocolFields),
    Dataset(Urn),
}

impl CatalogDspInput {
    pub fn key(&self) -> CatalogDspMessageType {
        match self {
            Self::Catalog(_) => CatalogDspMessageType::CatalogRequestMessage,
            Self::Dataset(_) => CatalogDspMessageType::DatasetRequestMessage,
        }
    }
}

pub struct CatalogDspFacts {
    pub peer: String,
    /// The dataset asked for, if any, and whether some governance policy rules over it.
    pub dataset: Option<(Urn, bool)>,
    /// Resources whose own governance hides them from this peer.
    pub hidden: HashSet<String>,
}

impl PolicySubjectTrait for CatalogDspFacts {
    /// A dataset no policy governs is open to every peer the auth layer let in.
    fn target(&self) -> Option<PolicyTarget> {
        match &self.dataset {
            Some((id, true)) => Some(PolicyTarget::Resource(id.to_string())),
            _ => None,
        }
    }

    fn context(&self, cx: &mut EvalContextBuilder) {
        cx.peer(PeerContext {
            id: self.peer.clone(),
            dataspace: None,
        });
    }
}
