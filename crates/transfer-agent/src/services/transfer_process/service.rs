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

use common_flow::CtxRef;
use std::collections::HashMap;
use std::sync::Arc;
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

use crate::data::repo::transfer_process::TransferProcessRepoTrait;
use crate::data::repo::transfer_process_identifier::TransferIdentifierRepoTrait;
use crate::entities::commands::{EditTransferProcessCommand, NewTransferProcessCommand};
use crate::entities::filters::TransferProcessFilter;
use crate::entities::transfer_process_identifier::TransferProcessIdentifier;
use crate::services::events::TransferAction;
use crate::services::transfer_process::TransferProcessServiceTrait;
use crate::services::transfer_process::views::TransferProcessView;
use crate::setup::context::AppContext;
use events::EventActor;
use ymir_data::repo::sea_orm::ScopedContextTrait;

pub struct TransferProcessService {
    ctx: CtxRef<AppContext>,
}

impl TransferProcessService {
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

    fn process_repo(&self) -> Arc<dyn TransferProcessRepoTrait> {
        self.ctx().repos.transfer_process_repo()
    }

    fn identifiers_repo(&self) -> Arc<dyn TransferIdentifierRepoTrait> {
        self.ctx().repos.transfer_identifier_repo()
    }
}

#[async_trait::async_trait]
impl TransferProcessServiceTrait for TransferProcessService {
    /// Get all TransferProcess services
    /// Listed within what the caller sees
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_all(
        &self,
        user: &UserInfo,
        filters: &TransferProcessFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<TransferProcessView>> {
        filters.validate()?;
        // pagination
        let page = page.clamped();
        // get entities
        let scope = OwnerScope::seeing(user);
        let repo = self.process_repo();
        let (processes, total) = tokio::try_join!(
            repo.get_all_transfer_processes(&scope, filters, &page, sort),
            repo.count_transfer_processes(&scope, filters),
        )?;
        // get urns
        let urns: Vec<Urn> = processes.iter().map(|p| p.id().as_urn().clone()).collect();
        // get extra identifiers
        let raw_identifiers = if urns.is_empty() {
            vec![]
        } else {
            self.identifiers_repo()
                .get_identifiers_by_batch_process_id(&urns)
                .await?
        };
        // zip extra identifiers into entities
        let mut grouped: HashMap<Urn, HashMap<String, String>> = HashMap::new();
        for id in raw_identifiers {
            grouped
                .entry(id.transfer_process_id)
                .or_default()
                .insert(id.key, id.value.unwrap_or_default());
        }
        // assemble transfer process view
        let items = processes
            .into_iter()
            .map(|p| {
                let extra = grouped.remove(p.id().as_urn()).unwrap_or_default();
                TransferProcessView::assemble(p, extra)
            })
            .collect();
        Ok(Paginated::from_page(items, &page, Some(total), |p| {
            Cursor::encode(
                sort.pick(&p.created_at, &p.updated_at),
                p.id.as_urn().as_str(),
            )
        }))
    }

    /// Get single transfer process entity
    /// Not found unless the caller sees it
    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), id = %id)
    )]
    async fn get_one(&self, user: &UserInfo, id: &Urn) -> Outcome<TransferProcessView> {
        let process = self
            .process_repo()
            .get_transfer_process_by_id(&OwnerScope::seeing(user), id)
            .await?
            .or_not_found(id, "transfer process")?;

        let raw_identifiers = self
            .identifiers_repo()
            .get_identifiers_by_process_id(id)
            .await?;

        let extra: HashMap<String, String> = raw_identifiers
            .into_iter()
            .filter_map(|i| i.value.map(|v| (i.key, v)))
            .collect();

        Ok(TransferProcessView::assemble(process, extra))
    }

    /// Batch transfer processes
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn batch(
        &self,
        user: &UserInfo,
        batch_request: &BatchRequests,
    ) -> Outcome<Vec<TransferProcessView>> {
        // Validate max batch
        if batch_request.ids.len() > MAX_BATCH_IDS {
            return Err(Errors::format(
                BadFormat::Received,
                format!("batch request exceeds the maximum of {MAX_BATCH_IDS} ids"),
            ));
        }
        if batch_request.ids.is_empty() {
            return Ok(vec![]);
        }
        // Get data from db, within what the caller sees
        let processes = self
            .process_repo()
            .get_batch_transfer_processes(&OwnerScope::seeing(user), &batch_request.ids)
            .await?;
        // Fetch extra identifiers
        let urns: Vec<Urn> = processes.iter().map(|p| p.id().as_urn().clone()).collect();
        let raw_identifiers = if urns.is_empty() {
            vec![]
        } else {
            self.identifiers_repo()
                .get_identifiers_by_batch_process_id(&urns)
                .await?
        };
        // Zip extra identifiers
        let mut grouped: HashMap<Urn, HashMap<String, String>> = HashMap::new();
        for id in raw_identifiers {
            grouped
                .entry(id.transfer_process_id)
                .or_default()
                .insert(id.key, id.value.unwrap_or_default());
        }
        // Assemble TransferProcessView
        let views = processes
            .into_iter()
            .map(|p| {
                let extra = grouped.remove(p.id().as_urn()).unwrap_or_default();
                TransferProcessView::assemble(p, extra)
            })
            .collect();
        Ok(views)
    }

    /// Create a new transfer process entity
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn create(
        &self,
        user: &UserInfo,
        cmd: &NewTransferProcessCommand,
    ) -> Outcome<TransferProcessView> {
        let mut cmd = cmd.clone();
        cmd.owner = Some(Owner::for_new(
            user,
            cmd.owner.take(),
            cmd.visibility.clone(),
        ));
        let actor = EventActor::human(user);
        self.ctx()
            .atomically(|ctx| async move {
                let process = ctx
                    .repos
                    .transfer_process_repo()
                    .create_transfer_process(&cmd)
                    .await?;
                if let Some(identifiers) = &cmd.identifiers {
                    let id_repo = ctx.repos.transfer_identifier_repo();
                    for (key, value) in identifiers {
                        let identifier = TransferProcessIdentifier::with_owner(
                            process.owner().clone(),
                            process.id().as_urn().clone(),
                            key.clone(),
                            Some(value.clone()),
                        );
                        id_repo
                            .upsert_identifier(process.id().as_urn(), &identifier)
                            .await?;
                    }
                }
                let extra: HashMap<String, String> = cmd.identifiers.unwrap_or_default();
                let owner = process.owner().clone();
                let view = TransferProcessView::assemble(process, extra);
                ctx.events
                    .process(owner, &view, TransferAction::Create, Some(actor))
                    .await;
                Ok(view)
            })
            .await
    }

    /// Edit a transfer process
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn edit(
        &self,
        user: &UserInfo,
        id: &Urn,
        cmd: &EditTransferProcessCommand,
    ) -> Outcome<TransferProcessView> {
        let scope = OwnerScope::acting(user);
        let actor = EventActor::human(user);
        let id = id.clone();
        let cmd = cmd.clone();
        self.ctx()
            .atomically(|ctx| async move {
                let process = ctx
                    .repos
                    .transfer_process_repo()
                    .put_transfer_process(&scope, &id, &cmd)
                    .await?;
                let id_repo = ctx.repos.transfer_identifier_repo();
                if let Some(identifiers) = &cmd.identifiers {
                    for (key, value) in identifiers {
                        let identifier = TransferProcessIdentifier::with_owner(
                            process.owner().clone(),
                            id.clone(),
                            key.clone(),
                            Some(value.clone()),
                        );
                        id_repo.upsert_identifier(&id, &identifier).await?;
                    }
                }
                let raw_identifiers = id_repo.get_identifiers_by_process_id(&id).await?;
                let extra: HashMap<String, String> = raw_identifiers
                    .into_iter()
                    .filter_map(|i| i.value.map(|v| (i.key, v)))
                    .collect();
                let owner = process.owner().clone();
                let view = TransferProcessView::assemble(process, extra);
                ctx.events
                    .process(owner, &view, TransferAction::Edit, Some(actor))
                    .await;
                Ok(view)
            })
            .await
    }

    /// Delete a transfer process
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
                    .transfer_process_repo()
                    .delete_transfer_process(&scope, &id)
                    .await?;
                ctx.events.process_deleted(owner, &id, Some(actor)).await;
                Ok(())
            })
            .await
    }
}
