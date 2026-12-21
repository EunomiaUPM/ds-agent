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

use crate::data::repo::negotiation_process::{
    NegotiationProcessRepoErrors, NegotiationProcessRepoTrait,
};
use crate::data::sea_orm::orm::negotiation_process;
use crate::data::sea_orm::orm::negotiation_process::{
    EditNegotiationProcessModel, Model, NewNegotiationProcessModel,
};
use crate::data::sea_orm::orm::negotiation_process_identifier;
use crate::entities::filters::NegotiationProcessFilter;
use sea_orm::{
    ActiveValue, ColumnTrait, EntityTrait, JoinType, PaginatorTrait, QueryFilter, QuerySelect,
    RelationTrait, Select,
};
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_data::paginated_spec::{Cursor, Page, SelectCursorExt, Sort};
use ymir_data::query::FilterApplier;
use ymir_data::repo::sea_orm::Executor;
use ymir_data::repo::sea_orm::OwnerScopeExt;
use ymir_oauth::{OwnedTrait, Owner, OwnerScope};

impl FilterApplier<Select<negotiation_process::Entity>> for NegotiationProcessFilter {
    fn apply_to(
        &self,
        mut q: Select<negotiation_process::Entity>,
    ) -> Select<negotiation_process::Entity> {
        if let Some(ref id) = self.id {
            q = q.filter(negotiation_process::Column::Id.eq(id));
        }
        if let Some(ref user_id) = self.user_id {
            q = q.filter(negotiation_process::Column::UserId.eq(user_id));
        }
        if let Some(ref state) = self.state {
            let normalized = state.replace("dspace:", "");
            let dspace_state = format!("dspace:{normalized}");
            q = q.filter(
                negotiation_process::Column::State
                    .eq(state.as_str())
                    .or(negotiation_process::Column::State.eq(normalized.as_str()))
                    .or(negotiation_process::Column::State.eq(dspace_state.as_str())),
            );
        }
        if let Some(ref role) = self.role {
            q = q.filter(
                negotiation_process::Column::Role
                    .eq(role.as_str())
                    .or(negotiation_process::Column::Role.eq(role.to_lowercase())),
            );
        }
        if let Some(ref protocol) = self.protocol {
            q = q.filter(negotiation_process::Column::Protocol.eq(protocol));
        }
        if let Some(ref associated_agent_peer) = self.associated_agent_peer {
            q = q
                .filter(negotiation_process::Column::AssociatedAgentPeer.eq(associated_agent_peer));
        }
        if let Some(after) = self.created_after {
            q = q.filter(negotiation_process::Column::CreatedAt.gte(after));
        }
        if let Some(before) = self.created_before {
            q = q.filter(negotiation_process::Column::CreatedAt.lte(before));
        }
        q
    }
}

pub struct NegotiationProcessRepoForSql {
    db_connection: Executor,
}

impl NegotiationProcessRepoForSql {
    pub fn new(db_connection: Executor) -> Self {
        Self { db_connection }
    }
}

#[async_trait::async_trait]
impl NegotiationProcessRepoTrait for NegotiationProcessRepoForSql {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_all_negotiation_processes(
        &self,
        scope: &OwnerScope,
        filters: &NegotiationProcessFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<(Vec<Model>, Option<u64>)> {
        if let Some(cursor) = &page.cursor {
            Cursor::decode(cursor)
                .map_err(|_| NegotiationProcessRepoErrors::InvalidCursor.into_errors())?;
        }
        let mut q = negotiation_process::Entity::find().filter(scope.condition(
            negotiation_process::Column::UserId,
            negotiation_process::Column::UserRole,
            negotiation_process::Column::Visibility,
        ));
        q = filters.apply_to(q);

        let total = q.clone().count(&self.db_connection).await.map_err(|e| {
            NegotiationProcessRepoErrors::ErrorFetchingNegotiationProcess(e.into()).into_errors()
        })?;

        let items = q
            .apply_cursor_pagination_with_tie_break(
                page,
                sort,
                negotiation_process::Column::CreatedAt,
                negotiation_process::Column::Id,
            )
            .all(&self.db_connection)
            .await
            .map_err(|e| {
                NegotiationProcessRepoErrors::ErrorFetchingNegotiationProcess(e.into())
                    .into_errors()
            })?;

        Ok((items, Some(total)))
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_batch_negotiation_processes(
        &self,
        scope: &OwnerScope,
        ids: &[Urn],
    ) -> Outcome<Vec<Model>> {
        let negotiation_ids = ids.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let negotiation_process = negotiation_process::Entity::find()
            .filter(scope.condition(
                negotiation_process::Column::UserId,
                negotiation_process::Column::UserRole,
                negotiation_process::Column::Visibility,
            ))
            .filter(negotiation_process::Column::Id.is_in(negotiation_ids))
            .all(&self.db_connection)
            .await;
        match negotiation_process {
            Ok(negotiation_process) => Ok(negotiation_process),
            Err(e) => Err(
                NegotiationProcessRepoErrors::ErrorFetchingNegotiationProcess(e.into())
                    .into_errors(),
            ),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_negotiation_process_by_id(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<Model>> {
        let pid = id.to_string();
        let negotiation_process = negotiation_process::Entity::find_by_id(pid)
            .filter(scope.condition(
                negotiation_process::Column::UserId,
                negotiation_process::Column::UserRole,
                negotiation_process::Column::Visibility,
            ))
            .one(&self.db_connection)
            .await;
        match negotiation_process {
            Ok(negotiation_process) => Ok(negotiation_process),
            Err(e) => Err(
                NegotiationProcessRepoErrors::ErrorFetchingNegotiationProcess(e.into())
                    .into_errors(),
            ),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_negotiation_process_by_key_id(
        &self,
        scope: &OwnerScope,
        key_id: &str,
        id: &Urn,
    ) -> Outcome<Option<Model>> {
        let id_str = id.to_string();
        let mut q = negotiation_process::Entity::find()
            .join(
                JoinType::InnerJoin,
                negotiation_process::Relation::Identifiers.def(),
            )
            .filter(negotiation_process_identifier::Column::IdKey.eq(key_id))
            .filter(
                negotiation_process_identifier::Column::IdValue
                    .eq(&id_str)
                    .or(negotiation_process::Column::Id.eq(&id_str)),
            );
        q = q.filter(scope.condition(
            negotiation_process::Column::UserId,
            negotiation_process::Column::UserRole,
            negotiation_process::Column::Visibility,
        ));
        let negotiation_process = q.one(&self.db_connection).await;
        match negotiation_process {
            Ok(negotiation_process) => Ok(negotiation_process),
            Err(e) => Err(
                NegotiationProcessRepoErrors::ErrorFetchingNegotiationProcess(e.into())
                    .into_errors(),
            ),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_negotiation_process_by_key_value(
        &self,
        scope: &OwnerScope,
        value: &str,
    ) -> Outcome<Option<Model>> {
        let id_str = value.to_string();
        let mut q = negotiation_process::Entity::find()
            .join(
                JoinType::LeftJoin,
                negotiation_process::Relation::Identifiers.def(),
            )
            .filter(
                negotiation_process::Column::Id
                    .eq(&id_str)
                    .or(negotiation_process_identifier::Column::IdValue.eq(&id_str)),
            );
        q = q.filter(scope.condition(
            negotiation_process::Column::UserId,
            negotiation_process::Column::UserRole,
            negotiation_process::Column::Visibility,
        ));
        let negotiation_process = q.one(&self.db_connection).await;
        match negotiation_process {
            Ok(negotiation_process) => Ok(negotiation_process),
            Err(e) => Err(
                NegotiationProcessRepoErrors::ErrorFetchingNegotiationProcess(e.into())
                    .into_errors(),
            ),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_negotiation_process_by_peer_and_key_value(
        &self,
        scope: &OwnerScope,
        peer_id: &str,
        value: &str,
    ) -> Outcome<Option<Model>> {
        let id_str = value.to_string();
        let mut q = negotiation_process::Entity::find()
            .join(
                JoinType::LeftJoin,
                negotiation_process::Relation::Identifiers.def(),
            )
            .filter(negotiation_process::Column::AssociatedAgentPeer.eq(peer_id))
            .filter(
                negotiation_process::Column::Id
                    .eq(&id_str)
                    .or(negotiation_process_identifier::Column::IdValue.eq(&id_str)),
            );
        q = q.filter(scope.condition(
            negotiation_process::Column::UserId,
            negotiation_process::Column::UserRole,
            negotiation_process::Column::Visibility,
        ));
        let negotiation_process = q.one(&self.db_connection).await;
        match negotiation_process {
            Ok(negotiation_process) => Ok(negotiation_process),
            Err(e) => Err(
                NegotiationProcessRepoErrors::ErrorFetchingNegotiationProcess(e.into())
                    .into_errors(),
            ),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn create_negotiation_process(
        &self,
        new_model: &NewNegotiationProcessModel,
    ) -> Outcome<Model> {
        let model: negotiation_process::ActiveModel = new_model.clone().into();
        let negotiation_process = negotiation_process::Entity::insert(model)
            .exec_with_returning(&self.db_connection)
            .await;
        match negotiation_process {
            Ok(negotiation_process) => Ok(negotiation_process),
            Err(e) => Err(
                NegotiationProcessRepoErrors::ErrorCreatingNegotiationProcess(e.into())
                    .into_errors(),
            ),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn put_negotiation_process(
        &self,
        scope: &OwnerScope,
        id: &Urn,
        edit_model: &EditNegotiationProcessModel,
    ) -> Outcome<Model> {
        let id_str = id.to_string();
        let old_model = negotiation_process::Entity::find_by_id(&id_str)
            .filter(scope.condition(
                negotiation_process::Column::UserId,
                negotiation_process::Column::UserRole,
                negotiation_process::Column::Visibility,
            ))
            .one(&self.db_connection)
            .await;
        let old_model = match old_model {
            Ok(Some(old_model)) => old_model,
            Ok(None) => {
                return Err(NegotiationProcessRepoErrors::NegotiationProcessNotFound.into_errors());
            }
            Err(e) => {
                return Err(
                    NegotiationProcessRepoErrors::ErrorFetchingNegotiationProcess(e.into())
                        .into_errors(),
                );
            }
        };
        let expected_version = old_model.version;
        let next_version = expected_version.saturating_add(1);
        let now: sea_orm::prelude::DateTimeWithTimeZone = chrono::Utc::now().into();

        let mut updated = old_model.clone();
        let mut active = negotiation_process::ActiveModel {
            version: ActiveValue::Set(next_version),
            updated_at: ActiveValue::Set(Some(now)),
            ..Default::default()
        };
        updated.version = next_version;
        updated.updated_at = Some(now);

        if let Some(state) = &edit_model.state {
            active.state = ActiveValue::Set(state.clone());
            updated.state = state.clone();
        }
        if let Some(state_attribute) = &edit_model.state_attribute {
            active.state_attribute = ActiveValue::Set(Some(state_attribute.clone()));
            updated.state_attribute = Some(state_attribute.clone());
        }
        if let Some(properties) = &edit_model.properties {
            active.properties = ActiveValue::Set(properties.clone());
            updated.properties = properties.clone();
        }
        if let Some(error_details) = &edit_model.error_details {
            active.error_details = ActiveValue::Set(Some(error_details.clone()));
            updated.error_details = Some(error_details.clone());
        }

        let res = negotiation_process::Entity::update_many()
            .set(active)
            .filter(negotiation_process::Column::Id.eq(&id_str))
            .filter(negotiation_process::Column::Version.eq(expected_version))
            .exec(&self.db_connection)
            .await
            .map_err(|e| {
                NegotiationProcessRepoErrors::ErrorUpdatingNegotiationProcess(e.into())
                    .into_errors()
            })?;
        if res.rows_affected == 0 {
            return Err(NegotiationProcessRepoErrors::VersionConflict.into_errors());
        }
        Ok(updated)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_negotiation_process(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner> {
        let id_str = id.to_string();
        let delete_result = negotiation_process::Entity::delete_many()
            .filter(negotiation_process::Column::Id.eq(&id_str))
            .filter(scope.condition(
                negotiation_process::Column::UserId,
                negotiation_process::Column::UserRole,
                negotiation_process::Column::Visibility,
            ))
            .exec_with_returning(&self.db_connection)
            .await;
        match delete_result {
            Ok(rows) => rows
                .into_iter()
                .next()
                .map(|row| row.owner())
                .ok_or_else(|| {
                    NegotiationProcessRepoErrors::NegotiationProcessNotFound.into_errors()
                }),
            Err(e) => Err(
                NegotiationProcessRepoErrors::ErrorDeletingNegotiationProcess(e.into())
                    .into_errors(),
            ),
        }
    }
}
