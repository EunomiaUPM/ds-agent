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

use std::sync::Arc;
use common_flow::CtxRef;
use urn::Urn;
use ymir_core::errors::NotFoundExt;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_data::paginated_spec::Cursor;
use ymir_data::paginated_spec::{Page, Paginated, Sort};
use ymir_data::query::QueryFilter;
use ymir_oauth::{Owner, OwnerScope};

use crate::data::repo::transfer_message::TransferMessageRepoTrait;
use crate::entities::commands::NewTransferMessageCommand;
use crate::entities::filters::TransferMessageFilter;
use crate::services::transfer_message::TransferMessageServiceTrait;
use crate::services::transfer_message::views::TransferMessageView;
use crate::setup::TransferEvents;
use crate::setup::context::AppContext;
use events::EventActor;
use ymir_data::repo::sea_orm::ScopedContextTrait;

pub struct TransferMessageService {
    ctx: CtxRef<AppContext>,
}

impl TransferMessageService {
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

    fn message_repo(&self) -> Arc<dyn TransferMessageRepoTrait> {
        self.ctx().repos.transfer_message_repo()
    }

    // Refactors

    /// Validates the date window and
    /// clamps the page size — the normalization shared by both list endpoints.
    fn scoped_query(
        filters: &TransferMessageFilter,
        page: &Page,
    ) -> Outcome<(TransferMessageFilter, Page)> {
        filters.validate()?;
        let page = page.clamped();
        Ok((filters.clone(), page))
    }
}

#[async_trait::async_trait]
impl TransferMessageServiceTrait for TransferMessageService {
    /// Get all TransferMessage entities
    /// Listed within what the caller sees
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_all(
        &self,
        user: &UserInfo,
        filters: &TransferMessageFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<TransferMessageView>> {
        // Ensure access or 403
        let (filters, page) = Self::scoped_query(filters, page)?;
        // Hit db concurrently
        let scope = OwnerScope::seeing(user);
        let repo = self.message_repo();
        let (messages, total) = tokio::try_join!(
            repo.get_all_transfer_messages(&scope, &filters, &page, sort),
            repo.count_transfer_messages(&scope, &filters),
        )?;
        // Assemble into view
        let items = messages
            .into_iter()
            .map(TransferMessageView::assemble)
            .collect();
        Ok(Paginated::from_page(items, &page, Some(total), |m| {
            Cursor::encode(&m.occurred_at, m.id.as_urn().as_str())
        }))
    }

    /// Get single transfer message entity
    /// Not found unless the caller sees it
    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), process_id = %process_id)
    )]
    async fn get_all_by_process(
        &self,
        user: &UserInfo,
        process_id: &Urn,
        filters: &TransferMessageFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<TransferMessageView>> {
        // Ensure access or 403
        let (filters, page) = Self::scoped_query(filters, page)?;
        // Hit db concurrently
        let scope = OwnerScope::seeing(user);
        let repo = self.message_repo();
        let (messages, total) = tokio::try_join!(
            repo.get_messages_by_process_id(&scope, process_id, &filters, &page, sort),
            repo.count_transfer_messages(&scope, &filters),
        )?;
        // Assemble into view
        let items = messages
            .into_iter()
            .map(TransferMessageView::assemble)
            .collect();
        Ok(Paginated::from_page(items, &page, Some(total), |m| {
            Cursor::encode(&m.occurred_at, m.id.as_urn().as_str())
        }))
    }

    /// Create a new transfer message entity
    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), id = %id)
    )]
    async fn get_one(&self, user: &UserInfo, id: &Urn) -> Outcome<TransferMessageView> {
        let message = self
            .message_repo()
            .get_transfer_message_by_id(&OwnerScope::seeing(user), id)
            .await?
            .or_not_found(id, "transfer message")?;

        Ok(TransferMessageView::assemble(message))
    }

    /// Edit a transfer message
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn create(
        &self,
        user: &UserInfo,
        cmd: &NewTransferMessageCommand,
    ) -> Outcome<TransferMessageView> {
        let mut cmd = cmd.clone();
        cmd.owner = Some(Owner::for_new(
            user,
            cmd.owner.take(),
            cmd.visibility.clone(),
        ));
        let actor = EventActor::human(user);
        self.ctx()
            .atomically(|ctx| async move {
                let message = ctx
                    .repos
                    .transfer_message_repo()
                    .create_transfer_message(&cmd)
                    .await?;
                let owner = message.owner().clone();
                let view = TransferMessageView::assemble(message);
                TransferEvents::message(ctx.events.as_ref(), owner, &view, Some(actor)).await;
                Ok(view)
            })
            .await
    }

    /// Delete a transfer message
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
                    .transfer_message_repo()
                    .delete_transfer_message(&scope, &id)
                    .await?;
                TransferEvents::message_deleted(ctx.events.as_ref(), owner, &id, Some(actor)).await;
                Ok(())
            })
            .await
    }
}
