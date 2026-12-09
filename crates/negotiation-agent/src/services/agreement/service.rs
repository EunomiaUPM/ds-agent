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

//! Agreement management service implementation.

use std::sync::Arc;

use common::dsp_common::context_field::CONTEXT;
use serde_json::{Map, Value};
use urn::Urn;
use ymir_core::errors::NotFoundExt;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::oauth::UserInfo;
use ymir_core::types::participants::Visibility;
use ymir_data::batch_requests::BatchRequests;
use ymir_data::paginated_spec::Cursor;
use ymir_data::query::{MAX_BATCH_IDS, Page, Paginated, QueryFilter, Sort};
use ymir_oauth::{Owner, OwnerScope};

use crate::data::repo::agreement::AgreementRepoTrait;
use crate::data::sea_orm::orm::agreement::{EditAgreementModel, NewAgreementModel};
use crate::entities::agreement::{EditAgreementDto, NewAgreementDto};
use crate::entities::filters::AgreementFilter;
use crate::services::agreement::AgreementServiceTrait;
use crate::services::agreement::views::AgreementView;
use crate::setup::NegotiationEvents;
use crate::setup::context::{AppContext, CtxRef};
use common::db::ScopedContextTrait;
use events::EventActor;

/// Agreement service over the context's repos, emitting `negotiations:` events.
pub struct AgreementService {
    ctx: CtxRef,
}

impl AgreementService {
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

    /// Stored content is compacted against the DSP context but does not carry it.
    fn with_context(content: Value) -> Value {
        let Value::Object(members) = content else {
            return content;
        };
        if members.contains_key("@context") {
            return Value::Object(members);
        }
        let mut document = Map::new();
        document.insert("@context".into(), Value::String(CONTEXT.into()));
        document.extend(members);
        Value::Object(document)
    }

    fn agreement_repo(&self) -> Arc<dyn AgreementRepoTrait> {
        self.ctx().repos.agreement_repo()
    }
}

#[async_trait::async_trait]
impl AgreementServiceTrait for AgreementService {
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_all(
        &self,
        user: &UserInfo,
        filters: &AgreementFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<AgreementView>> {
        filters.validate()?;

        let page = page.clamped();
        let (agreements, total) = self
            .agreement_repo()
            .get_all_agreements(&OwnerScope::seeing(user), filters, &page, sort)
            .await?;

        let items: Vec<AgreementView> = agreements
            .into_iter()
            .map(AgreementView::assemble)
            .collect();

        Ok(Paginated::from_page(items, &page, total, |a| {
            Cursor::encode_composite(&a.inner.created_at, &a.inner.id)
        }))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), id = %id)
    )]
    async fn get_one(&self, user: &UserInfo, id: &Urn) -> Outcome<AgreementView> {
        let agreement = self
            .agreement_repo()
            .get_agreement_by_id(&OwnerScope::seeing(user), id)
            .await?
            .or_not_found(id, "agreement")?;

        Ok(AgreementView::assemble(agreement))
    }

    #[tracing::instrument(level = "debug", skip_all, err, fields(id = %id))]
    async fn public(&self, id: &Urn) -> Outcome<Option<Value>> {
        let agreement = self
            .agreement_repo()
            .get_agreement_by_id(&OwnerScope::All, id)
            .await?;
        let active_state =
            crate::protocols::dsp::services::dsp_persistence::service::NegotiationDspPersistence::AGREEMENT_ACTIVE;
        Ok(agreement
            .filter(|a| a.visibility == Visibility::Public && a.state == active_state)
            .map(|a| Self::with_context(a.agreement_content)))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), process_id = %process_id)
    )]
    async fn get_by_process(&self, user: &UserInfo, process_id: &Urn) -> Outcome<AgreementView> {
        let agreement = self
            .agreement_repo()
            .get_agreement_by_negotiation_process(&OwnerScope::seeing(user), process_id)
            .await?
            .or_not_found(process_id, "agreement")?;

        Ok(AgreementView::assemble(agreement))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), message_id = %message_id)
    )]
    async fn get_by_message(&self, user: &UserInfo, message_id: &Urn) -> Outcome<AgreementView> {
        let agreement = self
            .agreement_repo()
            .get_agreement_by_negotiation_message(&OwnerScope::seeing(user), message_id)
            .await?
            .or_not_found(message_id, "agreement")?;

        Ok(AgreementView::assemble(agreement))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), assignee = %assignee)
    )]
    async fn get_by_assignee(
        &self,
        user: &UserInfo,
        assignee: &str,
    ) -> Outcome<Vec<AgreementView>> {
        let agreements = self
            .agreement_repo()
            .get_agreements_by_assignee(&OwnerScope::seeing(user), assignee)
            .await?;

        Ok(agreements
            .into_iter()
            .map(AgreementView::assemble)
            .collect())
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), assigner = %assigner)
    )]
    async fn get_by_assigner(
        &self,
        user: &UserInfo,
        assigner: &str,
    ) -> Outcome<Vec<AgreementView>> {
        let agreements = self
            .agreement_repo()
            .get_agreements_by_assigner(&OwnerScope::seeing(user), assigner)
            .await?;

        Ok(agreements
            .into_iter()
            .map(AgreementView::assemble)
            .collect())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn batch(&self, user: &UserInfo, req: &BatchRequests) -> Outcome<Vec<AgreementView>> {
        if req.ids.len() > MAX_BATCH_IDS {
            return Err(Errors::format(
                BadFormat::Received,
                format!("batch request exceeds the maximum of {MAX_BATCH_IDS} ids"),
                None,
            ));
        }
        if req.ids.is_empty() {
            return Ok(vec![]);
        }

        let agreements = self
            .agreement_repo()
            .get_batch_agreements(&OwnerScope::seeing(user), &req.ids)
            .await?;

        Ok(agreements
            .into_iter()
            .map(AgreementView::assemble)
            .collect())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn create(&self, user: &UserInfo, cmd: &NewAgreementDto) -> Outcome<AgreementView> {
        let owner = Owner::for_new(user, cmd.owner.clone(), cmd.visibility.clone());
        let new_model: NewAgreementModel = cmd.clone().into_model(owner);
        let actor = EventActor::human(user);
        self.ctx()
            .atomically(|ctx| async move {
                let created = ctx
                    .repos
                    .agreement_repo()
                    .create_agreement(&new_model)
                    .await?;
                let view = AgreementView::assemble(created);
                NegotiationEvents::agreement(ctx.events.as_ref(), &view, "created", Some(actor))
                    .await;
                Ok(view)
            })
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn edit(
        &self,
        user: &UserInfo,
        id: &Urn,
        cmd: &EditAgreementDto,
    ) -> Outcome<AgreementView> {
        let edit_model: EditAgreementModel = cmd.clone().into();
        let scope = OwnerScope::acting(user);
        let actor = EventActor::human(user);
        let id = id.clone();
        self.ctx()
            .atomically(|ctx| async move {
                let updated = ctx
                    .repos
                    .agreement_repo()
                    .put_agreement(&scope, &id, &edit_model)
                    .await?;
                let view = AgreementView::assemble(updated);
                NegotiationEvents::agreement(ctx.events.as_ref(), &view, "updated", Some(actor))
                    .await;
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
                let owner = ctx
                    .repos
                    .agreement_repo()
                    .delete_agreement(&scope, &id)
                    .await?;
                NegotiationEvents::agreement_deleted(ctx.events.as_ref(), owner, &id, Some(actor))
                    .await;
                Ok(())
            })
            .await
    }
}
