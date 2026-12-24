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

//! Offer service over the repository.

use std::sync::Arc;

use common_flow::CtxRef;
use urn::Urn;
use ymir_core::errors::NotFoundExt;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_data::BatchRequests;
use ymir_data::MAX_BATCH_IDS;
use ymir_data::paginated_spec::Cursor;
use ymir_data::paginated_spec::{Page, Paginated, Sort};
use ymir_data::query::QueryFilter;
use ymir_oauth::{Owner, OwnerScope};

use crate::data::repo::offer::OfferRepoTrait;
use crate::data::sea_orm::orm::offer::NewOfferModel;
use crate::entities::filters::OfferFilter;
use crate::entities::offer::NewOfferDto;
use crate::services::offer::OfferServiceTrait;
use crate::services::offer::views::OfferView;
use crate::setup::NegotiationEvents;
use crate::setup::context::AppContext;
use events::EventActor;
use ymir_data::repo::sea_orm::ScopedContextTrait;

/// Offer service over the context's repos, emitting `negotiations:` events.
pub struct OfferService {
    ctx: CtxRef<AppContext>,
}

impl OfferService {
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

    fn offer_repo(&self) -> Arc<dyn OfferRepoTrait> {
        self.ctx().repos.offer_repo()
    }
}

#[async_trait::async_trait]
impl OfferServiceTrait for OfferService {
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_all(
        &self,
        user: &UserInfo,
        filters: &OfferFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<OfferView>> {
        filters.validate()?;

        let page = page.clamped();
        let (offers, total) = self
            .offer_repo()
            .get_all_offers(&OwnerScope::seeing(user), filters, &page, sort)
            .await?;

        let items: Vec<OfferView> = offers.into_iter().map(OfferView::assemble).collect();

        Ok(Paginated::from_page(items, &page, total, |o| {
            Cursor::encode(&o.inner.created_at, &o.inner.id)
        }))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), id = %id)
    )]
    async fn get_one(&self, user: &UserInfo, id: &Urn) -> Outcome<OfferView> {
        let offer = self
            .offer_repo()
            .get_offer_by_id(&OwnerScope::seeing(user), id)
            .await?
            .or_not_found(id, "offer")?;

        Ok(OfferView::assemble(offer))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), message_id = %message_id)
    )]
    async fn get_by_negotiation_message(
        &self,
        user: &UserInfo,
        message_id: &Urn,
    ) -> Outcome<OfferView> {
        let offer = self
            .offer_repo()
            .get_offer_by_negotiation_message(&OwnerScope::seeing(user), message_id)
            .await?
            .or_not_found(message_id, "offer")?;

        Ok(OfferView::assemble(offer))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), offer_id = %offer_id)
    )]
    async fn get_by_offer_id(&self, user: &UserInfo, offer_id: &Urn) -> Outcome<OfferView> {
        let offer = self
            .offer_repo()
            .get_offer_by_offer_id(&OwnerScope::seeing(user), offer_id)
            .await?
            .or_not_found(offer_id, "offer")?;

        Ok(OfferView::assemble(offer))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), process_id = %process_id)
    )]
    async fn get_by_process(&self, user: &UserInfo, process_id: &Urn) -> Outcome<Vec<OfferView>> {
        let offers = self
            .offer_repo()
            .get_offers_by_negotiation_process(&OwnerScope::seeing(user), process_id)
            .await?;

        Ok(offers.into_iter().map(OfferView::assemble).collect())
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), process_id = %process_id)
    )]
    async fn get_last_by_process(&self, user: &UserInfo, process_id: &Urn) -> Outcome<OfferView> {
        let offer = self
            .offer_repo()
            .get_last_offer_by_negotiation_process(&OwnerScope::seeing(user), process_id)
            .await?
            .or_not_found(process_id, "offer")?;
        Ok(OfferView::assemble(offer))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn batch(&self, user: &UserInfo, req: &BatchRequests) -> Outcome<Vec<OfferView>> {
        if req.ids.len() > MAX_BATCH_IDS {
            return Err(Errors::format(
                BadFormat::Received,
                format!("batch request exceeds the maximum of {MAX_BATCH_IDS} ids"),
            ));
        }
        if req.ids.is_empty() {
            return Ok(vec![]);
        }

        let offers = self
            .offer_repo()
            .get_batch_offers(&OwnerScope::seeing(user), &req.ids)
            .await?;

        Ok(offers.into_iter().map(OfferView::assemble).collect())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn create(&self, user: &UserInfo, cmd: &NewOfferDto) -> Outcome<OfferView> {
        let owner = Owner::for_new(user, cmd.owner.clone(), cmd.visibility.clone());
        let new_model: NewOfferModel = cmd.clone().into_model(owner);
        let actor = EventActor::human(user);
        self.ctx()
            .atomically(|ctx| async move {
                let created = ctx.repos.offer_repo().create_offer(&new_model).await?;
                let view = OfferView::assemble(created);
                NegotiationEvents::offer_created(ctx.events.as_ref(), &view, Some(actor)).await;
                Ok(view)
            })
            .await
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), id = %id)
    )]
    async fn delete(&self, user: &UserInfo, id: &Urn) -> Outcome<()> {
        let scope = OwnerScope::acting(user);
        let actor = EventActor::human(user);
        let id = id.clone();
        self.ctx()
            .atomically(|ctx| async move {
                let owner = ctx.repos.offer_repo().delete_offer(&scope, &id).await?;
                NegotiationEvents::offer_deleted(ctx.events.as_ref(), owner, &id, Some(actor))
                    .await;
                Ok(())
            })
            .await
    }
}
