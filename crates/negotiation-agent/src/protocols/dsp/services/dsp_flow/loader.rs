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

//! The inbound flow's load step: the process, our role and the offers a typed message refers to.

use std::str::FromStr;
use std::sync::Arc;

use common::access::Caller;
use common::facades::catalog::CatalogOffer;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};

use crate::protocols::dsp::entities::context_common::NegotiationProcessSlot;
use crate::protocols::dsp::entities::context_dsp::{NegotiationDspDomain, NegotiationDspTyped};
use crate::protocols::dsp::entities::message_types::NegotiationMessageType;
use crate::protocols::dsp::entities::offer_terms::OfferTerms;
use crate::protocols::dsp::entities::role::NegotiationRole;
use crate::protocols::dsp::services::dsp_persistence::service::NegotiationDspPersistence;
use crate::setup::context::AppContext;

/// Loads the process an inbound message refers to, or makes room for the one it opens.
pub struct NegotiationDspLoader {
    ctx: Arc<AppContext>,
    persistence: NegotiationDspPersistence,
}

impl NegotiationDspLoader {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            persistence: NegotiationDspPersistence::new(ctx.clone()),
            ctx,
        }
    }

    /// Resolves the domain stage of a typed message.
    #[tracing::instrument(level = "info", skip_all, err)]
    pub async fn load(
        &self,
        caller: &Caller,
        typed: NegotiationDspTyped,
    ) -> Outcome<NegotiationDspDomain> {
        let actor = caller.actor()?;
        let process = self.process_slot(caller, &typed).await?;
        let (role, opening_target, last_offer) = match &process {
            NegotiationProcessSlot::Existing(p) => {
                let offers = self.persistence.negotiation_offers(p).await?;
                let opening_target = offers.first().and_then(|offer| {
                    offer
                        .offer_content
                        .get("target")?
                        .as_str()
                        .map(str::to_string)
                });
                let last_offer = offers.last().cloned();
                (p.role, opening_target, last_offer)
            }
            NegotiationProcessSlot::New { .. } => (
                Self::role_opened_by(typed.message),
                typed.fields.offer.as_ref().and_then(|o| o.target.clone()),
                None,
            ),
        };
        let catalog_offer = match (&process, role) {
            (NegotiationProcessSlot::New { .. }, NegotiationRole::Provider) => {
                let offer_id = typed.fields.offer.as_ref().and_then(|o| o.id.as_deref());
                self.published_offer(offer_id, &typed.peer().participant_id)
                    .await?
            }
            _ => None,
        };
        let counteroffer = match (&catalog_offer, typed.offer_content()) {
            (Some(published), Some(requested)) => {
                !OfferTerms::same(&published.odrl_offer, requested)
            }
            _ => false,
        };
        if counteroffer {
            tracing::info!("the request changes the published offer: left for review");
        }
        Ok(NegotiationDspDomain {
            typed,
            process,
            role,
            catalog_offer,
            counteroffer,
            opening_target,
            last_offer,
            actor,
        })
    }

    /// The existing process by either pid; an opening message on an initial route may start one.
    /// Whether the caller may act on it is the ownership rule's.
    async fn process_slot(
        &self,
        caller: &Caller,
        typed: &NegotiationDspTyped,
    ) -> Outcome<NegotiationProcessSlot> {
        let fields = &typed.fields;
        let pids = [
            fields.provider_pid.as_deref(),
            fields.consumer_pid.as_deref(),
        ];
        for pid in pids.into_iter().flatten() {
            let found = match caller.peer() {
                Ok(peer) => {
                    self.persistence
                        .hydrate_process_for_peer(&peer.participant_id, pid)
                        .await?
                }
                Err(_) => {
                    use common::dsp_common::persistence::DspPersistenceTrait;
                    self.persistence.hydrate_process(pid).await?
                }
            };
            if let Some(found) = found {
                return Ok(NegotiationProcessSlot::Existing(Box::new(found)));
            }
        }
        let opening = match typed.message {
            NegotiationMessageType::ContractRequestMessage if fields.provider_pid.is_none() => {
                fields.consumer_pid.clone()
            }
            NegotiationMessageType::ContractOfferMessage if fields.consumer_pid.is_none() => {
                fields.provider_pid.clone()
            }
            _ => None,
        };
        match (opening, typed.path_id()) {
            (Some(peer_pid), None) => Ok(NegotiationProcessSlot::New { peer_pid }),
            _ => {
                let pid = pids.into_iter().flatten().next().unwrap_or_default();
                Err(Errors::missing_resource(pid, "negotiation not found"))
            }
        }
    }

    /// A request opens a negotiation we provide; an offer, one we consume.
    fn role_opened_by(message: NegotiationMessageType) -> NegotiationRole {
        match message {
            NegotiationMessageType::ContractOfferMessage => NegotiationRole::Consumer,
            _ => NegotiationRole::Provider,
        }
    }

    /// The offer the catalog publishes under `offer_id`; none when it publishes no such offer
    /// or its governance hides from `peer` what the offer is on.
    async fn published_offer(
        &self,
        offer_id: Option<&str>,
        peer: &str,
    ) -> Outcome<Option<CatalogOffer>> {
        let Some(id) = offer_id.and_then(|id| Urn::from_str(id).ok()) else {
            return Ok(None);
        };
        let catalog = &self.ctx.ports.catalog;
        let offer = match catalog.get_offer(&id).await {
            Ok(offer) => offer,
            Err(Errors::MissingResourceError { .. }) => return Ok(None),
            Err(other) => return Err(other),
        };
        let on = Urn::from_str(&offer.entity)
            .map_err(|_| Errors::parse(format!("{} is not a URN", offer.entity)))?;
        if catalog.is_visible(&on, peer).await? {
            return Ok(Some(offer));
        }
        tracing::info!(offer = %id, peer, "the offer is on a resource hidden from the peer");
        Ok(None)
    }
}
