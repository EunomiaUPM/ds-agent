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

//! Resources in Postgres. Filters on the description run as `jsonb` containment over the GIN
//! index; a resource and its links are written in one transaction.

use sea_orm::sea_query::{Condition, Expr};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder,
    Select, SqlErr, TransactionTrait,
};
use serde_json::json;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome, RepoIntoErrors};
use ymir_data::paginated_spec::{Page, SelectCursorExt, Sort};
use ymir_data::repo::sea_orm::Executor;
use ymir_data::repo::sea_orm::OwnerScopeExt;
use ymir_oauth::OwnerScope;

use crate::data::repo::resource::{ImportWrite, ResourceRepoErrors, ResourceRepoTrait};
use crate::data::sea_orm::orm::resource;
use crate::data::sea_orm::orm::resource_link;
use crate::entities::errors::CatalogErrors;
use crate::entities::filters::ResourceFilter;
use crate::entities::resource::CatalogResource;
use crate::entities::resource_kind::ResourceKind;
use crate::entities::vocab::Vocab;

pub struct SeaOrmResourceRepo {
    db: Executor,
}

impl SeaOrmResourceRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }

    fn scoped(scope: &OwnerScope) -> Select<resource::Entity> {
        resource::Entity::find().filter(scope.condition(
            resource::Column::UserId,
            resource::Column::UserRole,
            resource::Column::Visibility,
        ))
    }

    fn filtered(scope: &OwnerScope, filter: &ResourceFilter) -> Select<resource::Entity> {
        let mut q = Self::scoped(scope);
        if let Some(kind) = filter.kind {
            q = q.filter(resource::Column::Kind.eq(kind.as_str()));
        }
        if let Some(user_id) = &filter.user_id {
            q = q.filter(resource::Column::UserId.eq(user_id.as_str()));
        }
        if let Some(catalog_id) = &filter.catalog_id {
            q = q.filter(resource::Column::CatalogId.eq(catalog_id.as_str()));
        }
        if let Some(dataset_id) = &filter.dataset_id {
            q = q.filter(resource::Column::DatasetId.eq(dataset_id.as_str()));
        }
        if let Some(title) = &filter.title {
            q = q.filter(Expr::cust_with_values(
                "catalog_resources.title ILIKE $1",
                [format!("%{}%", Self::like_escaped(title))],
            ));
        }
        if let Some(keyword) = &filter.keyword {
            q = q.filter(Self::contains_literal(Vocab::DCAT_KEYWORD, keyword));
        }
        let iri_filters = [
            (Vocab::DCAT_THEME, &filter.theme),
            (Vocab::DCT_CREATOR, &filter.creator),
            (Vocab::DCT_PUBLISHER, &filter.publisher),
            (Vocab::DCT_CONFORMS_TO, &filter.conforms_to),
            (Vocab::EUNOMIA_SCHEMA, &filter.schema),
            (Vocab::DSPACE_PARTICIPANT_ID, &filter.participant_id),
            (Vocab::DCAT_ACCESS_SERVICE, &filter.access_service),
            (Vocab::DCAT_ENDPOINT_URL, &filter.endpoint_url),
        ];
        for (predicate, value) in iri_filters {
            if let Some(value) = value {
                q = q.filter(
                    Condition::any()
                        .add(Self::contains_iri(predicate, value))
                        .add(Self::contains_literal(predicate, value)),
                );
            }
        }
        if let Some(format) = &filter.format {
            q = q.filter(Self::format_is(format));
        }
        if let Some(main) = filter.main {
            q = q.filter(resource::Column::IsMain.eq(main));
        }
        if let Some(after) = filter.created_after {
            q = q.filter(resource::Column::Issued.gte(after));
        }
        if let Some(before) = filter.created_before {
            q = q.filter(resource::Column::Issued.lte(before));
        }
        q
    }

    /// `dct:format` is a literal (`http+pull`) or an IRI (a file-type concept).
    fn format_is(format: &str) -> Condition {
        Condition::any()
            .add(Self::contains_literal(Vocab::DCT_FORMAT, format))
            .add(Self::contains_iri(Vocab::DCT_FORMAT, format))
    }

    fn contains_literal(predicate: &str, value: &str) -> sea_orm::sea_query::SimpleExpr {
        Expr::cust_with_values(
            "catalog_resources.description @> $1",
            [json!({ predicate: [{ "@value": value }] })],
        )
    }

    fn contains_iri(predicate: &str, iri: &str) -> sea_orm::sea_query::SimpleExpr {
        Expr::cust_with_values(
            "catalog_resources.description @> $1",
            [json!({ predicate: [{ "@id": iri }] })],
        )
    }

    fn like_escaped(text: &str) -> String {
        text.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    }

    fn decode(models: Vec<resource::Model>) -> Outcome<Vec<CatalogResource>> {
        models
            .into_iter()
            .map(resource::Model::into_domain)
            .collect()
    }

    fn fetch_err(e: DbErr) -> Errors {
        ResourceRepoErrors::Fetching(Box::new(e)).into_errors()
    }

    /// Key violations are the caller's to fix (409); anything else is ours.
    fn write_err(
        e: DbErr,
        fallback: fn(Box<dyn std::error::Error + Send + Sync>) -> ResourceRepoErrors,
    ) -> Errors {
        match e.sql_err() {
            Some(SqlErr::ForeignKeyConstraintViolation(detail)) => CatalogErrors::conflict(format!(
                "the resource links to one that does not exist, or one that is linked cannot go: {detail}"
            )),
            Some(SqlErr::UniqueConstraintViolation(detail)) => {
                CatalogErrors::conflict(format!("the resource exists already: {detail}"))
            }
            _ => fallback(Box::new(e)).into_errors(),
        }
    }

    async fn insert_links<C: ConnectionTrait>(
        db: &C,
        resource: &CatalogResource,
    ) -> Result<(), DbErr> {
        let rows = resource_link::ActiveModel::from_domain(resource);
        if rows.is_empty() {
            return Ok(());
        }
        resource_link::Entity::insert_many(rows)
            .exec(db)
            .await
            .map(|_| ())
    }

    async fn insert_on<C: ConnectionTrait>(
        db: &C,
        resource: &CatalogResource,
    ) -> Outcome<CatalogResource> {
        let model = resource::Entity::insert(resource::ActiveModel::from_domain(resource))
            .exec_with_returning(db)
            .await
            .map_err(|e| Self::write_err(e, ResourceRepoErrors::Creating))?;
        Self::insert_links(db, resource)
            .await
            .map_err(|e| Self::write_err(e, ResourceRepoErrors::Creating))?;
        model.into_domain()
    }

    async fn replace_on<C: ConnectionTrait>(
        db: &C,
        scope: &OwnerScope,
        resource: &CatalogResource,
        expected: i64,
    ) -> Outcome<CatalogResource> {
        let id = resource.id().to_string();
        let updated = resource::Entity::update_many()
            .set(resource::ActiveModel::from_domain(resource))
            .filter(resource::Column::Id.eq(id.as_str()))
            .filter(resource::Column::Version.eq(expected))
            .filter(scope.condition(
                resource::Column::UserId,
                resource::Column::UserRole,
                resource::Column::Visibility,
            ))
            .exec(db)
            .await
            .map_err(|e| Self::write_err(e, ResourceRepoErrors::Updating))?;
        if updated.rows_affected == 0 {
            return Err(CatalogErrors::stale(format!(
                "{id} is no longer at version {expected}"
            )));
        }
        resource_link::Entity::delete_many()
            .filter(resource_link::Column::Subject.eq(id.as_str()))
            .exec(db)
            .await
            .map_err(|e| Self::write_err(e, ResourceRepoErrors::Updating))?;
        Self::insert_links(db, resource)
            .await
            .map_err(|e| Self::write_err(e, ResourceRepoErrors::Updating))?;
        Ok(resource.clone())
    }

    async fn import_on<C: ConnectionTrait>(
        db: &C,
        scope: &OwnerScope,
        writes: &[ImportWrite],
    ) -> Outcome<()> {
        for write in writes {
            let resource = &write.resource;
            let id = resource.id().to_string();
            match write.expected {
                None => {
                    resource::Entity::insert(resource::ActiveModel::from_domain(resource))
                        .exec_without_returning(db)
                        .await
                        .map_err(|e| Self::write_err(e, ResourceRepoErrors::Creating))?;
                }
                Some(expected) => {
                    let updated = resource::Entity::update_many()
                        .set(resource::ActiveModel::from_domain(resource))
                        .filter(resource::Column::Id.eq(id.as_str()))
                        .filter(resource::Column::Version.eq(expected))
                        .filter(scope.condition(
                            resource::Column::UserId,
                            resource::Column::UserRole,
                            resource::Column::Visibility,
                        ))
                        .exec(db)
                        .await
                        .map_err(|e| Self::write_err(e, ResourceRepoErrors::Updating))?;
                    if updated.rows_affected == 0 {
                        return Err(CatalogErrors::stale(format!(
                            "{id} is no longer at version {expected}"
                        )));
                    }
                }
            }
        }
        let subjects: Vec<String> = writes.iter().map(|w| w.resource.id().to_string()).collect();
        resource_link::Entity::delete_many()
            .filter(resource_link::Column::Subject.is_in(subjects))
            .exec(db)
            .await
            .map_err(|e| Self::write_err(e, ResourceRepoErrors::Updating))?;
        for write in writes {
            Self::insert_links(db, &write.resource)
                .await
                .map_err(|e| Self::write_err(e, ResourceRepoErrors::Creating))?;
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl ResourceRepoTrait for SeaOrmResourceRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_page(
        &self,
        scope: &OwnerScope,
        filter: &ResourceFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<CatalogResource>> {
        let models = Self::filtered(scope, filter)
            .apply_cursor_pagination_with_tie_break(
                page,
                sort,
                resource::Column::Issued,
                resource::Column::Id,
            )
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn count(&self, scope: &OwnerScope, filter: &ResourceFilter) -> Outcome<u64> {
        Self::filtered(scope, filter)
            .count(&self.db)
            .await
            .map_err(Self::fetch_err)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_all(
        &self,
        scope: &OwnerScope,
        filter: &ResourceFilter,
    ) -> Outcome<Vec<CatalogResource>> {
        let models = Self::filtered(scope, filter)
            .order_by_asc(resource::Column::Issued)
            .order_by_asc(resource::Column::Id)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_batch(&self, scope: &OwnerScope, ids: &[Urn]) -> Outcome<Vec<CatalogResource>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
        let models = Self::scoped(scope)
            .filter(resource::Column::Id.is_in(ids))
            .order_by_asc(resource::Column::Issued)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_by_id(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Option<CatalogResource>> {
        Self::scoped(scope)
            .filter(resource::Column::Id.eq(id.to_string()))
            .one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(resource::Model::into_domain)
            .transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_main(&self, kind: ResourceKind) -> Outcome<Option<CatalogResource>> {
        resource::Entity::find()
            .filter(resource::Column::Kind.eq(kind.as_str()))
            .filter(resource::Column::IsMain.eq(true))
            .one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(resource::Model::into_domain)
            .transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_children(
        &self,
        scope: &OwnerScope,
        kind: Option<ResourceKind>,
        parents: &[Urn],
    ) -> Outcome<Vec<CatalogResource>> {
        if parents.is_empty() {
            return Ok(vec![]);
        }
        let parents: Vec<String> = parents.iter().map(ToString::to_string).collect();
        let mut q = Self::scoped(scope).filter(
            Condition::any()
                .add(resource::Column::CatalogId.is_in(parents.clone()))
                .add(resource::Column::DatasetId.is_in(parents)),
        );
        if let Some(kind) = kind {
            q = q.filter(resource::Column::Kind.eq(kind.as_str()));
        }
        let models = q
            .order_by_asc(resource::Column::Issued)
            .order_by_asc(resource::Column::Id)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_distribution_by_format(
        &self,
        scope: &OwnerScope,
        dataset_id: &Urn,
        format: &str,
    ) -> Outcome<Option<CatalogResource>> {
        Self::scoped(scope)
            .filter(resource::Column::Kind.eq(ResourceKind::Distribution.as_str()))
            .filter(resource::Column::DatasetId.eq(dataset_id.to_string()))
            .filter(Self::format_is(format))
            .order_by_asc(resource::Column::Issued)
            .one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(resource::Model::into_domain)
            .transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn insert(&self, resource: &CatalogResource) -> Outcome<CatalogResource> {
        match &self.db {
            Executor::Tx(_) => Self::insert_on(&self.db, resource).await,
            Executor::Pool(pool) => {
                let txn = pool.begin().await.map_err(Self::fetch_err)?;
                let stored = Self::insert_on(&txn, resource).await?;
                txn.commit()
                    .await
                    .map_err(|e| ResourceRepoErrors::Creating(Box::new(e)).into_errors())?;
                Ok(stored)
            }
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn replace(
        &self,
        scope: &OwnerScope,
        resource: &CatalogResource,
        expected: i64,
    ) -> Outcome<CatalogResource> {
        match &self.db {
            Executor::Tx(_) => Self::replace_on(&self.db, scope, resource, expected).await,
            Executor::Pool(pool) => {
                let txn = pool.begin().await.map_err(Self::fetch_err)?;
                let stored = Self::replace_on(&txn, scope, resource, expected).await?;
                txn.commit()
                    .await
                    .map_err(|e| ResourceRepoErrors::Updating(Box::new(e)).into_errors())?;
                Ok(stored)
            }
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err, fields(writes = writes.len()))]
    async fn import(&self, scope: &OwnerScope, writes: &[ImportWrite]) -> Outcome<()> {
        match &self.db {
            Executor::Tx(_) => Self::import_on(&self.db, scope, writes).await,
            Executor::Pool(pool) => {
                let txn = pool.begin().await.map_err(Self::fetch_err)?;
                Self::import_on(&txn, scope, writes).await?;
                txn.commit()
                    .await
                    .map_err(|e| ResourceRepoErrors::Creating(Box::new(e)).into_errors())
            }
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete(&self, scope: &OwnerScope, id: &Urn) -> Outcome<CatalogResource> {
        let deleted = resource::Entity::delete_many()
            .filter(resource::Column::Id.eq(id.to_string()))
            .filter(scope.condition(
                resource::Column::UserId,
                resource::Column::UserRole,
                resource::Column::Visibility,
            ))
            .exec_with_returning(&self.db)
            .await
            .map_err(|e| Self::write_err(e, ResourceRepoErrors::Deleting))?;
        deleted
            .into_iter()
            .next()
            .ok_or_else(|| ResourceRepoErrors::NotFound.into_errors())?
            .into_domain()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn referrers(&self, id: &Urn) -> Outcome<Vec<(String, String)>> {
        Ok(resource_link::Entity::find()
            .filter(resource_link::Column::Object.eq(id.to_string()))
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .into_iter()
            .map(|link| (link.subject, link.predicate))
            .collect())
    }
}
