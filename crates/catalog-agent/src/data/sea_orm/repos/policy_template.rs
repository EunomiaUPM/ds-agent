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

//! Policy templates in Postgres; a version and its references are written in one transaction.

use sea_orm::sea_query::Expr;
use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter,
    QueryOrder, Select, SqlErr, TransactionTrait,
};
use ymir_core::errors::{Errors, Outcome, RepoIntoErrors};
use ymir_data::paginated_spec::{Page, SelectCursorExt, Sort};
use ymir_data::repo::sea_orm::Executor;
use ymir_data::repo::sea_orm::OwnerScopeExt;
use ymir_oauth::OwnerScope;

use crate::data::repo::policy_template::{PolicyTemplateRepoErrors, PolicyTemplateRepoTrait};
use crate::data::sea_orm::orm::policy_template;
use crate::data::sea_orm::orm::policy_template_ref;
use crate::entities::commands::NewPolicyTemplateCommand;
use crate::entities::errors::CatalogErrors;
use crate::entities::filters::PolicyTemplateFilter;
use crate::entities::policy_templates::PolicyTemplateDto;

pub struct SeaOrmPolicyTemplateRepo {
    db: Executor,
}

impl SeaOrmPolicyTemplateRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }

    fn scoped(scope: &OwnerScope) -> Select<policy_template::Entity> {
        policy_template::Entity::find().filter(scope.condition(
            policy_template::Column::UserId,
            policy_template::Column::UserRole,
            policy_template::Column::Visibility,
        ))
    }

    fn filtered(
        scope: &OwnerScope,
        filter: &PolicyTemplateFilter,
    ) -> Select<policy_template::Entity> {
        let mut q = Self::scoped(scope);
        if let Some(user_id) = &filter.user_id {
            q = q.filter(policy_template::Column::UserId.eq(user_id.as_str()));
        }
        if let Some(id) = &filter.id {
            q = q.filter(policy_template::Column::Id.eq(id.as_str()));
        }
        if let Some(version) = &filter.version {
            q = q.filter(policy_template::Column::Version.eq(version.as_str()));
        }
        if let Some(author) = &filter.author {
            q = q.filter(policy_template::Column::Author.eq(author.as_str()));
        }
        if let Some(kind) = filter.kind {
            q = q.filter(policy_template::Column::Kind.eq(kind.as_str()));
        }
        if let Some(point) = filter.control_point {
            q = q.filter(Expr::cust_with_values(
                "catalog_policy_templates.control_points @> $1",
                [serde_json::json!([point])],
            ));
        }
        if let Some(after) = filter.created_after {
            q = q.filter(policy_template::Column::Date.gte(after));
        }
        if let Some(before) = filter.created_before {
            q = q.filter(policy_template::Column::Date.lte(before));
        }
        q
    }

    fn decode(models: Vec<policy_template::Model>) -> Outcome<Vec<PolicyTemplateDto>> {
        models
            .into_iter()
            .map(policy_template::Model::into_domain)
            .collect()
    }

    fn fetch_err(e: DbErr) -> Errors {
        PolicyTemplateRepoErrors::Fetching(Box::new(e)).into_errors()
    }

    fn create_err(command: &NewPolicyTemplateCommand, e: DbErr) -> Errors {
        match e.sql_err() {
            Some(SqlErr::UniqueConstraintViolation(_)) => CatalogErrors::conflict(format!(
                "policy template {}@{} exists already",
                command.id.as_deref().unwrap_or_default(),
                command.version.as_deref().unwrap_or_default()
            )),
            _ => PolicyTemplateRepoErrors::Creating(Box::new(e)).into_errors(),
        }
    }

    async fn insert_on<C: ConnectionTrait>(
        db: &C,
        command: &NewPolicyTemplateCommand,
    ) -> Outcome<PolicyTemplateDto> {
        let stored =
            policy_template::Entity::insert(policy_template::ActiveModel::from_command(command))
                .exec_with_returning(db)
                .await
                .map_err(|e| Self::create_err(command, e))?
                .into_domain()?;
        if !command.references.is_empty() {
            let rows =
                command
                    .references
                    .iter()
                    .map(|(id, version)| policy_template_ref::ActiveModel {
                        template_id: sea_orm::ActiveValue::Set(stored.id.clone()),
                        template_version: sea_orm::ActiveValue::Set(stored.version.clone()),
                        ref_id: sea_orm::ActiveValue::Set(id.clone()),
                        ref_version: sea_orm::ActiveValue::Set(version.clone()),
                    });
            policy_template_ref::Entity::insert_many(rows)
                .on_conflict_do_nothing()
                .exec(db)
                .await
                .map_err(|e| Self::create_err(command, e))?;
        }
        Ok(stored)
    }
}

#[async_trait::async_trait]
impl PolicyTemplateRepoTrait for SeaOrmPolicyTemplateRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_page(
        &self,
        scope: &OwnerScope,
        filter: &PolicyTemplateFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<PolicyTemplateDto>> {
        let models = Self::filtered(scope, filter)
            .apply_cursor_pagination_with_tie_break(
                page,
                sort,
                policy_template::Column::Date,
                policy_template::Column::Id,
            )
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn count(&self, scope: &OwnerScope, filter: &PolicyTemplateFilter) -> Outcome<u64> {
        Self::filtered(scope, filter)
            .count(&self.db)
            .await
            .map_err(Self::fetch_err)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_batch(
        &self,
        scope: &OwnerScope,
        ids: &[String],
    ) -> Outcome<Vec<PolicyTemplateDto>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let models = Self::scoped(scope)
            .filter(policy_template::Column::Id.is_in(ids.to_vec()))
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_versions(&self, scope: &OwnerScope, id: &str) -> Outcome<Vec<PolicyTemplateDto>> {
        let models = Self::scoped(scope)
            .filter(policy_template::Column::Id.eq(id))
            .order_by_desc(policy_template::Column::Date)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_version(
        &self,
        scope: &OwnerScope,
        id: &str,
        version: &str,
    ) -> Outcome<Option<PolicyTemplateDto>> {
        Self::scoped(scope)
            .filter(policy_template::Column::Id.eq(id))
            .filter(policy_template::Column::Version.eq(version))
            .one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(policy_template::Model::into_domain)
            .transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_by_keys(
        &self,
        scope: &OwnerScope,
        keys: &[(String, String)],
    ) -> Outcome<Vec<PolicyTemplateDto>> {
        if keys.is_empty() {
            return Ok(vec![]);
        }
        let any = keys.iter().fold(Condition::any(), |any, (id, version)| {
            any.add(
                Condition::all()
                    .add(policy_template::Column::Id.eq(id.as_str()))
                    .add(policy_template::Column::Version.eq(version.as_str())),
            )
        });
        let models = Self::scoped(scope)
            .filter(any)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn insert(&self, command: &NewPolicyTemplateCommand) -> Outcome<PolicyTemplateDto> {
        match &self.db {
            Executor::Tx(_) => Self::insert_on(&self.db, command).await,
            Executor::Pool(pool) => {
                let txn = pool
                    .begin()
                    .await
                    .map_err(|e| Self::create_err(command, e))?;
                let stored = Self::insert_on(&txn, command).await?;
                txn.commit()
                    .await
                    .map_err(|e| Self::create_err(command, e))?;
                Ok(stored)
            }
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn dependents(&self, id: &str, version: &str) -> Outcome<Vec<String>> {
        let rows = policy_template_ref::Entity::find()
            .filter(policy_template_ref::Column::RefId.eq(id))
            .filter(policy_template_ref::Column::RefVersion.eq(version))
            .order_by_asc(policy_template_ref::Column::TemplateId)
            .order_by_asc(policy_template_ref::Column::TemplateVersion)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(rows
            .into_iter()
            .map(|r| format!("{}@{}", r.template_id, r.template_version))
            .collect())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_version(&self, scope: &OwnerScope, id: &str, version: &str) -> Outcome<()> {
        let deleted = policy_template::Entity::delete_many()
            .filter(policy_template::Column::Id.eq(id))
            .filter(policy_template::Column::Version.eq(version))
            .filter(scope.condition(
                policy_template::Column::UserId,
                policy_template::Column::UserRole,
                policy_template::Column::Visibility,
            ))
            .exec(&self.db)
            .await
            .map_err(|e| PolicyTemplateRepoErrors::Deleting(Box::new(e)).into_errors())?;
        if deleted.rows_affected == 0 {
            return Err(PolicyTemplateRepoErrors::NotFound.into_errors());
        }
        Ok(())
    }
}
