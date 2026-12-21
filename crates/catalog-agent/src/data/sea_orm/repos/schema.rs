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

//! Hosted schemas in Postgres.

use sea_orm::sea_query::Expr;
use sea_orm::{ColumnTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Select};
use ymir_core::errors::{Errors, Outcome, RepoIntoErrors};
use ymir_data::paginated_spec::{Page, SelectCursorExt, Sort};
use ymir_data::repo::sea_orm::Executor;
use ymir_data::repo::sea_orm::OwnerScopeExt;
use ymir_oauth::OwnerScope;

use crate::data::repo::schema::{SchemaRepoErrors, SchemaRepoTrait};
use crate::data::sea_orm::orm::schema;
use crate::entities::commands::NewSchemaVersionCommand;
use crate::entities::filters::SchemaFilter;
use crate::entities::schemas::DataSchema;

pub struct SeaOrmSchemaRepo {
    db: Executor,
}

impl SeaOrmSchemaRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }

    fn scoped(scope: &OwnerScope) -> Select<schema::Entity> {
        schema::Entity::find().filter(scope.condition(
            schema::Column::UserId,
            schema::Column::UserRole,
            schema::Column::Visibility,
        ))
    }

    fn filtered(scope: &OwnerScope, filter: &SchemaFilter) -> Select<schema::Entity> {
        let mut q = Self::scoped(scope);
        if let Some(id) = &filter.id {
            q = q.filter(schema::Column::Id.eq(id.as_str()));
        }
        if let Some(title) = &filter.title {
            let escaped = title
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            q = q.filter(Expr::cust_with_values(
                "catalog_schemas.title ILIKE $1",
                [format!("%{escaped}%")],
            ));
        }
        if let Some(after) = filter.created_after {
            q = q.filter(schema::Column::CreatedAt.gte(after));
        }
        if let Some(before) = filter.created_before {
            q = q.filter(schema::Column::CreatedAt.lte(before));
        }
        q
    }

    fn fetch_err(e: DbErr) -> Errors {
        SchemaRepoErrors::Fetching(Box::new(e)).into_errors()
    }
}

#[async_trait::async_trait]
impl SchemaRepoTrait for SeaOrmSchemaRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_page(
        &self,
        scope: &OwnerScope,
        filter: &SchemaFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<DataSchema>> {
        let models = Self::filtered(scope, filter)
            .apply_cursor_pagination_with_tie_break(
                page,
                sort,
                schema::Column::CreatedAt,
                schema::Column::Id,
            )
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(models.into_iter().map(schema::Model::into_domain).collect())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn count(&self, scope: &OwnerScope, filter: &SchemaFilter) -> Outcome<u64> {
        Self::filtered(scope, filter)
            .count(&self.db)
            .await
            .map_err(Self::fetch_err)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_versions(&self, scope: &OwnerScope, id: &str) -> Outcome<Vec<DataSchema>> {
        let models = Self::scoped(scope)
            .filter(schema::Column::Id.eq(id))
            .order_by_desc(schema::Column::Version)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(models.into_iter().map(schema::Model::into_domain).collect())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_version(
        &self,
        scope: &OwnerScope,
        id: &str,
        version: i32,
    ) -> Outcome<Option<DataSchema>> {
        Ok(Self::scoped(scope)
            .filter(schema::Column::Id.eq(id))
            .filter(schema::Column::Version.eq(version))
            .one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(schema::Model::into_domain))
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_latest(&self, scope: &OwnerScope, id: &str) -> Outcome<Option<DataSchema>> {
        Ok(Self::scoped(scope)
            .filter(schema::Column::Id.eq(id))
            .order_by_desc(schema::Column::Version)
            .one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(schema::Model::into_domain))
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn insert(&self, command: &NewSchemaVersionCommand) -> Outcome<DataSchema> {
        Ok(
            schema::Entity::insert(schema::ActiveModel::from_command(command))
                .exec_with_returning(&self.db)
                .await
                .map_err(|e| SchemaRepoErrors::Creating(Box::new(e)).into_errors())?
                .into_domain(),
        )
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete(&self, scope: &OwnerScope, id: &str, version: Option<i32>) -> Outcome<()> {
        let mut query = schema::Entity::delete_many()
            .filter(schema::Column::Id.eq(id))
            .filter(scope.condition(
                schema::Column::UserId,
                schema::Column::UserRole,
                schema::Column::Visibility,
            ));
        if let Some(version) = version {
            query = query.filter(schema::Column::Version.eq(version));
        }
        let deleted = query
            .exec(&self.db)
            .await
            .map_err(|e| SchemaRepoErrors::Deleting(Box::new(e)).into_errors())?;
        if deleted.rows_affected == 0 {
            return Err(SchemaRepoErrors::NotFound.into_errors());
        }
        Ok(())
    }
}
