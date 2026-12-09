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

//! Negotiation process management service implementation.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

use urn::Urn;
use ymir_core::errors::NotFoundExt;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::oauth::UserInfo;
use ymir_data::batch_requests::BatchRequests;
use ymir_data::paginated_spec::Cursor;
use ymir_data::query::{MAX_BATCH_IDS, Page, Paginated, QueryFilter, Sort};
use ymir_oauth::{OwnedTrait, Owner, OwnerScope};

use crate::data::repo::negotiation_process::NegotiationProcessRepoTrait;
use crate::data::repo::negotiation_process_identifier::NegotiationIdentifierRepoTrait;
use crate::data::sea_orm::orm::negotiation_process::{
    EditNegotiationProcessModel, Model as NegotiationProcessModel, NewNegotiationProcessModel,
};
use crate::data::sea_orm::orm::negotiation_process_identifier::{
    EditNegotiationIdentifierModel, NewNegotiationIdentifierModel,
};
use crate::entities::filters::NegotiationProcessFilter;
use crate::entities::negotiation_process::{EditNegotiationProcessDto, NewNegotiationProcessDto};
use crate::services::negotiation_process::NegotiationProcessServiceTrait;
use crate::services::negotiation_process::views::NegotiationProcessView;
use crate::setup::NegotiationEvents;
use crate::setup::context::{AppContext, CtxRef};
use common::db::ScopedContextTrait;
use events::EventActor;

/// Process service over the context's repos, emitting `negotiations:` events.
pub struct NegotiationProcessService {
    ctx: CtxRef,
}

impl NegotiationProcessService {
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

    fn process_repo(&self) -> Arc<dyn NegotiationProcessRepoTrait> {
        self.ctx().repos.negotiation_process_repo()
    }

    fn identifiers_repo(&self) -> Arc<dyn NegotiationIdentifierRepoTrait> {
        self.ctx().repos.negotiation_identifier_repo()
    }

    async fn fetch_details(
        &self,
        process: NegotiationProcessModel,
    ) -> Outcome<NegotiationProcessView> {
        let process_urn = Urn::from_str(&process.id)
            .map_err(|e| Errors::format(BadFormat::Received, e.to_string(), None))?;

        let identifiers: HashMap<String, String> = self
            .identifiers_repo()
            .get_identifiers_by_process_id(&process_urn)
            .await?
            .into_iter()
            .filter_map(|i| i.id_value.map(|v| (i.id_key, v)))
            .collect();

        Ok(NegotiationProcessView::assemble(process, identifiers))
    }
}

#[async_trait::async_trait]
impl NegotiationProcessServiceTrait for NegotiationProcessService {
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_all(
        &self,
        user: &UserInfo,
        filters: &NegotiationProcessFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<NegotiationProcessView>> {
        filters.validate()?;

        let page = page.clamped();
        let (processes, total) = self
            .process_repo()
            .get_all_negotiation_processes(&OwnerScope::seeing(user), filters, &page, sort)
            .await?;

        let urns: Vec<Urn> = processes
            .iter()
            .filter_map(|p| Urn::from_str(&p.id).ok())
            .collect();

        let raw_identifiers = if urns.is_empty() {
            vec![]
        } else {
            self.identifiers_repo()
                .get_identifiers_by_batch_process_id(&urns)
                .await?
        };

        let mut grouped_ids: HashMap<String, HashMap<String, String>> = HashMap::new();
        for id in raw_identifiers {
            if let Some(val) = id.id_value {
                grouped_ids
                    .entry(id.negotiation_agent_process_id)
                    .or_default()
                    .insert(id.id_key, val);
            }
        }

        let items: Vec<NegotiationProcessView> = processes
            .into_iter()
            .map(|p| {
                let extra = grouped_ids.remove(&p.id).unwrap_or_default();
                NegotiationProcessView::assemble(p, extra)
            })
            .collect();

        Ok(Paginated::from_page(items, &page, total, |p| {
            Cursor::encode_composite(&p.created_at, &p.id)
        }))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), id = %id)
    )]
    async fn get_one(&self, user: &UserInfo, id: &Urn) -> Outcome<NegotiationProcessView> {
        let process = self
            .process_repo()
            .get_negotiation_process_by_id(&OwnerScope::seeing(user), id)
            .await?
            .or_not_found(id, "negotiation process")?;

        self.fetch_details(process).await
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), key_id = %key_id, id = %id)
    )]
    async fn get_by_key_id(
        &self,
        user: &UserInfo,
        key_id: &str,
        id: &Urn,
    ) -> Outcome<NegotiationProcessView> {
        let process = self
            .process_repo()
            .get_negotiation_process_by_key_id(&OwnerScope::seeing(user), key_id, id)
            .await?
            .or_not_found(id, "negotiation process")?;

        self.fetch_details(process).await
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), value = %value)
    )]
    async fn get_by_key_value(
        &self,
        user: &UserInfo,
        value: &str,
    ) -> Outcome<NegotiationProcessView> {
        let process = self
            .process_repo()
            .get_negotiation_process_by_key_value(&OwnerScope::seeing(user), value)
            .await?
            .or_not_found(value, "negotiation process")?;

        self.fetch_details(process).await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn batch(
        &self,
        user: &UserInfo,
        req: &BatchRequests,
    ) -> Outcome<Vec<NegotiationProcessView>> {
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

        let processes = self
            .process_repo()
            .get_batch_negotiation_processes(&OwnerScope::seeing(user), &req.ids)
            .await?;

        let urns: Vec<Urn> = processes
            .iter()
            .filter_map(|p| Urn::from_str(&p.id).ok())
            .collect();

        let raw_identifiers = if urns.is_empty() {
            vec![]
        } else {
            self.identifiers_repo()
                .get_identifiers_by_batch_process_id(&urns)
                .await?
        };

        let mut grouped_ids: HashMap<String, HashMap<String, String>> = HashMap::new();
        for id in raw_identifiers {
            if let Some(val) = id.id_value {
                grouped_ids
                    .entry(id.negotiation_agent_process_id)
                    .or_default()
                    .insert(id.id_key, val);
            }
        }

        let views = processes
            .into_iter()
            .map(|p| {
                let extra = grouped_ids.remove(&p.id).unwrap_or_default();
                NegotiationProcessView::assemble(p, extra)
            })
            .collect();

        Ok(views)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn create(
        &self,
        user: &UserInfo,
        cmd: &NewNegotiationProcessDto,
    ) -> Outcome<NegotiationProcessView> {
        let cmd = cmd.clone();
        let owner = Owner::for_new(user, cmd.owner.clone(), cmd.visibility.clone());
        let new_process_model: NewNegotiationProcessModel = cmd.clone().into_model(owner);
        let actor = EventActor::human(user);
        self.ctx()
            .atomically(|ctx| async move {
                let created_process = ctx
                    .repos
                    .negotiation_process_repo()
                    .create_negotiation_process(&new_process_model)
                    .await?;

                let process_urn = Urn::from_str(&created_process.id).map_err(|e| {
                    Errors::parse(format!("Generated ID is not a valid URN: {e}"), None)
                })?;

                if let Some(identifiers) = &cmd.identifiers {
                    let id_repo = ctx.repos.negotiation_identifier_repo();
                    for (key, urn_value) in identifiers {
                        let new_ident_model = NewNegotiationIdentifierModel {
                            id: None,
                            owner: created_process.owner(),
                            negotiation_agent_process_id: process_urn.clone(),
                            id_key: key.clone(),
                            id_value: Some(urn_value.to_string()),
                        };
                        id_repo.create_identifier(&new_ident_model).await?;
                    }
                }

                let identifiers = cmd.identifiers.unwrap_or_default();
                let view = NegotiationProcessView::assemble(created_process, identifiers);
                NegotiationEvents::process(
                    ctx.events.as_ref(),
                    &view,
                    "process.created",
                    Some(actor),
                )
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
        cmd: &EditNegotiationProcessDto,
    ) -> Outcome<NegotiationProcessView> {
        let edit_model: EditNegotiationProcessModel = cmd.clone().into();
        let scope = OwnerScope::acting(user);
        let actor = EventActor::human(user);
        let id = id.clone();
        let identifiers = cmd.identifiers.clone();
        self.ctx()
            .atomically(|ctx| async move {
                let updated_process = ctx
                    .repos
                    .negotiation_process_repo()
                    .put_negotiation_process(&scope, &id, &edit_model)
                    .await?;

                let process_urn = Urn::from_str(&updated_process.id).map_err(|e| {
                    Errors::parse(format!("Updated ID is not a valid URN: {e}"), None)
                })?;

                let id_repo = ctx.repos.negotiation_identifier_repo();
                if let Some(identifiers) = &identifiers {
                    for (key, urn_value) in identifiers {
                        let new_ident_model = EditNegotiationIdentifierModel {
                            id_key: Some(key.clone()),
                            id_value: Some(urn_value.to_string()),
                        };
                        let identifier_model =
                            id_repo.get_identifier_by_key(&process_urn, key).await?;
                        if let Some(existing) = identifier_model {
                            let id_urn_ident =
                                Urn::from_str(existing.id.as_str()).map_err(|e| {
                                    Errors::parse(format!("Identifier URN malformed: {e}"), None)
                                })?;
                            id_repo
                                .put_identifier(&id_urn_ident, &new_ident_model)
                                .await?;
                        } else {
                            id_repo
                                .create_identifier(&NewNegotiationIdentifierModel {
                                    id: Some(ymir_core::utils::get_urn(None)),
                                    owner: updated_process.owner(),
                                    negotiation_agent_process_id: process_urn.clone(),
                                    id_key: key.clone(),
                                    id_value: Some(urn_value.to_string()),
                                })
                                .await?;
                        }
                    }
                }

                let stored_ids: HashMap<String, String> = id_repo
                    .get_identifiers_by_process_id(&process_urn)
                    .await?
                    .into_iter()
                    .filter_map(|i| i.id_value.map(|v| (i.id_key, v)))
                    .collect();
                let view = NegotiationProcessView::assemble(updated_process, stored_ids);
                NegotiationEvents::process(
                    ctx.events.as_ref(),
                    &view,
                    "process.updated",
                    Some(actor),
                )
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
                    .negotiation_process_repo()
                    .delete_negotiation_process(&scope, &id)
                    .await?;
                NegotiationEvents::process_deleted(ctx.events.as_ref(), owner, &id, Some(actor))
                    .await;
                Ok(())
            })
            .await
    }
}
