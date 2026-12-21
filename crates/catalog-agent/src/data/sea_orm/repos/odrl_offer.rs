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

//! Offers in Postgres; an offer and the templates it was composed from are written together.

use sea_orm::{
    ColumnTrait, ConnectionTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder,
    QuerySelect, Select, SqlErr, TransactionTrait,
};
use urn::Urn;
use ymir_core::errors::{Errors, Outcome, RepoIntoErrors};
use ymir_data::paginated_spec::{Page, SelectCursorExt, Sort};
use ymir_data::repo::sea_orm::Executor;
use ymir_data::repo::sea_orm::OwnerScopeExt;
use ymir_oauth::OwnerScope;

use crate::data::repo::odrl_offer::{OdrlOfferRepoErrors, OdrlOfferRepoTrait};
use crate::data::sea_orm::orm::odrl_offer;
use crate::data::sea_orm::orm::offer_ref;
use crate::entities::errors::CatalogErrors;
use crate::entities::filters::OdrlPolicyFilter;
use crate::entities::odrl_offer::OdrlOffer;

pub struct SeaOrmOdrlOfferRepo {
    db: Executor,
}

impl SeaOrmOdrlOfferRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }

    fn scoped(scope: &OwnerScope) -> Select<odrl_offer::Entity> {
        odrl_offer::Entity::find().filter(scope.condition(
            odrl_offer::Column::UserId,
            odrl_offer::Column::UserRole,
            odrl_offer::Column::Visibility,
        ))
    }

    fn filtered(scope: &OwnerScope, filter: &OdrlPolicyFilter) -> Select<odrl_offer::Entity> {
        let mut q = Self::scoped(scope);
        if let Some(user_id) = &filter.user_id {
            q = q.filter(odrl_offer::Column::UserId.eq(user_id.as_str()));
        }
        if let Some(entity) = &filter.entity {
            q = q.filter(odrl_offer::Column::Entity.eq(entity.as_str()));
        }
        if let Some(entity_type) = &filter.entity_type {
            q = q.filter(odrl_offer::Column::EntityType.eq(entity_type.as_str()));
        }
        if let Some(template) = &filter.source_template_id {
            q = q.filter(odrl_offer::Column::SourceTemplateId.eq(template.as_str()));
        }
        if let Some(version) = &filter.source_template_version {
            q = q.filter(odrl_offer::Column::SourceTemplateVersion.eq(version.as_str()));
        }
        if let Some(after) = filter.created_after {
            q = q.filter(odrl_offer::Column::CreatedAt.gte(after));
        }
        if let Some(before) = filter.created_before {
            q = q.filter(odrl_offer::Column::CreatedAt.lte(before));
        }
        q
    }

    fn decode(models: Vec<odrl_offer::Model>) -> Outcome<Vec<OdrlOffer>> {
        models
            .into_iter()
            .map(odrl_offer::Model::into_domain)
            .collect()
    }

    fn fetch_err(e: DbErr) -> Errors {
        OdrlOfferRepoErrors::Fetching(Box::new(e)).into_errors()
    }

    fn create_err(e: DbErr) -> Errors {
        match e.sql_err() {
            Some(SqlErr::ForeignKeyConstraintViolation(detail)) => CatalogErrors::conflict(
                format!("the offer is on a resource or template that does not exist: {detail}"),
            ),
            _ => OdrlOfferRepoErrors::Creating(Box::new(e)).into_errors(),
        }
    }

    async fn insert_on<C: ConnectionTrait>(
        db: &C,
        offer: &OdrlOffer,
        references: &[(String, String)],
    ) -> Outcome<OdrlOffer> {
        let stored = odrl_offer::Entity::insert(odrl_offer::ActiveModel::from_domain(offer))
            .exec_with_returning(db)
            .await
            .map_err(Self::create_err)?
            .into_domain()?;
        if !references.is_empty() {
            let rows = references
                .iter()
                .map(|(id, version)| offer_ref::ActiveModel {
                    offer_id: sea_orm::ActiveValue::Set(stored.id.to_string()),
                    ref_id: sea_orm::ActiveValue::Set(id.clone()),
                    ref_version: sea_orm::ActiveValue::Set(version.clone()),
                });
            offer_ref::Entity::insert_many(rows)
                .on_conflict_do_nothing()
                .exec(db)
                .await
                .map_err(Self::create_err)?;
        }
        Ok(stored)
    }
}

#[async_trait::async_trait]
impl OdrlOfferRepoTrait for SeaOrmOdrlOfferRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_page(
        &self,
        scope: &OwnerScope,
        filter: &OdrlPolicyFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<OdrlOffer>> {
        let models = Self::filtered(scope, filter)
            .apply_cursor_pagination_with_tie_break(
                page,
                sort,
                odrl_offer::Column::CreatedAt,
                odrl_offer::Column::Id,
            )
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn count(&self, scope: &OwnerScope, filter: &OdrlPolicyFilter) -> Outcome<u64> {
        Self::filtered(scope, filter)
            .count(&self.db)
            .await
            .map_err(Self::fetch_err)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_batch(&self, scope: &OwnerScope, ids: &[Urn]) -> Outcome<Vec<OdrlOffer>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
        let models = Self::scoped(scope)
            .filter(odrl_offer::Column::Id.is_in(ids))
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_by_entities(
        &self,
        scope: &OwnerScope,
        entities: &[Urn],
    ) -> Outcome<Vec<OdrlOffer>> {
        if entities.is_empty() {
            return Ok(vec![]);
        }
        let entities: Vec<String> = entities.iter().map(ToString::to_string).collect();
        let models = Self::scoped(scope)
            .filter(odrl_offer::Column::Entity.is_in(entities))
            .order_by_asc(odrl_offer::Column::CreatedAt)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Self::decode(models)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_by_id(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Option<OdrlOffer>> {
        Self::scoped(scope)
            .filter(odrl_offer::Column::Id.eq(id.to_string()))
            .one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(odrl_offer::Model::into_domain)
            .transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn insert(
        &self,
        offer: &OdrlOffer,
        references: &[(String, String)],
    ) -> Outcome<OdrlOffer> {
        match &self.db {
            Executor::Tx(_) => Self::insert_on(&self.db, offer, references).await,
            Executor::Pool(pool) => {
                let txn = pool.begin().await.map_err(Self::create_err)?;
                let stored = Self::insert_on(&txn, offer, references).await?;
                txn.commit().await.map_err(Self::create_err)?;
                Ok(stored)
            }
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn using_template(
        &self,
        scope: &OwnerScope,
        id: &str,
        version: &str,
    ) -> Outcome<Vec<Urn>> {
        let offer_ids: Vec<String> = offer_ref::Entity::find()
            .select_only()
            .column(offer_ref::Column::OfferId)
            .filter(offer_ref::Column::RefId.eq(id))
            .filter(offer_ref::Column::RefVersion.eq(version))
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        if offer_ids.is_empty() {
            return Ok(vec![]);
        }
        let models = Self::scoped(scope)
            .filter(odrl_offer::Column::Id.is_in(offer_ids))
            .order_by_asc(odrl_offer::Column::CreatedAt)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(Self::decode(models)?.into_iter().map(|o| o.id).collect())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete(&self, scope: &OwnerScope, id: &Urn) -> Outcome<OdrlOffer> {
        odrl_offer::Entity::delete_many()
            .filter(odrl_offer::Column::Id.eq(id.to_string()))
            .filter(scope.condition(
                odrl_offer::Column::UserId,
                odrl_offer::Column::UserRole,
                odrl_offer::Column::Visibility,
            ))
            .exec_with_returning(&self.db)
            .await
            .map_err(|e| OdrlOfferRepoErrors::Deleting(Box::new(e)).into_errors())?
            .into_iter()
            .next()
            .ok_or_else(|| OdrlOfferRepoErrors::NotFound.into_errors())?
            .into_domain()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_by_entity(&self, scope: &OwnerScope, entity: &Urn) -> Outcome<Vec<OdrlOffer>> {
        let models = odrl_offer::Entity::delete_many()
            .filter(odrl_offer::Column::Entity.eq(entity.to_string()))
            .filter(scope.condition(
                odrl_offer::Column::UserId,
                odrl_offer::Column::UserRole,
                odrl_offer::Column::Visibility,
            ))
            .exec_with_returning(&self.db)
            .await
            .map_err(|e| OdrlOfferRepoErrors::Deleting(Box::new(e)).into_errors())?;
        Self::decode(models)
    }
}
