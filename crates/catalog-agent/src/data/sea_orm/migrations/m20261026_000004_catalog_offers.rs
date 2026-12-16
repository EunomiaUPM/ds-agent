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

//! ODRL offers, each on one resource through a real foreign key, on the template version it was
//! made from, if any, and on every template version its composition used; and the clauses each
//! catalog adds to the offers below it.

use sea_orm_migration::prelude::*;

use crate::data::sea_orm::migrations::m20261026_000001_catalog_resources::CatalogResources;
use crate::data::sea_orm::migrations::m20261026_000003_catalog_policy_templates::CatalogPolicyTemplates;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261026_000004_catalog_offers"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(CatalogOffers::Table)
                    .col(
                        ColumnDef::new(CatalogOffers::Id)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(CatalogOffers::UserId).string().not_null())
                    .col(
                        ColumnDef::new(CatalogOffers::UserRole)
                            .string_len(255)
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(CatalogOffers::Visibility)
                            .string_len(16)
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(CatalogOffers::OdrlOffer)
                            .json_binary()
                            .not_null()
                            .default("{}"),
                    )
                    .col(ColumnDef::new(CatalogOffers::Entity).string().not_null())
                    .col(
                        ColumnDef::new(CatalogOffers::EntityType)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(CatalogOffers::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(CatalogOffers::SourceTemplateId)
                            .string()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(CatalogOffers::SourceTemplateVersion)
                            .string()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(CatalogOffers::InstantiationParameters)
                            .json_binary()
                            .null(),
                    )
                    .col(ColumnDef::new(CatalogOffers::Description).text().null())
                    .col(
                        ColumnDef::new(CatalogOffers::Composition)
                            .json_binary()
                            .null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_catalog_offers_entity")
                            .from(CatalogOffers::Table, CatalogOffers::Entity)
                            .to(CatalogResources::Table, CatalogResources::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        let db = manager.get_connection();
        // Templates are unique by id and version, whoever owns them (and an offer may come from a
        // template of someone else it sees, like the connector's library).
        db.execute_unprepared(
            "ALTER TABLE catalog_offers \
             ADD CONSTRAINT fk_catalog_offers_template \
             FOREIGN KEY (source_template_id, source_template_version) \
             REFERENCES catalog_policy_templates (id, version) \
             ON DELETE SET NULL (source_template_id, source_template_version) \
             ON UPDATE CASCADE",
        )
        .await?;
        db.execute_unprepared("CREATE INDEX ix_catalog_offers_entity ON catalog_offers (entity)")
            .await?;
        // An offer is a flat snapshot: losing a template only loses the record of having used it.
        manager
            .create_table(
                Table::create()
                    .table(CatalogOfferRefs::Table)
                    .col(
                        ColumnDef::new(CatalogOfferRefs::OfferId)
                            .string()
                            .not_null(),
                    )
                    .col(ColumnDef::new(CatalogOfferRefs::RefId).string().not_null())
                    .col(
                        ColumnDef::new(CatalogOfferRefs::RefVersion)
                            .string()
                            .not_null(),
                    )
                    .primary_key(
                        Index::create()
                            .name("pk_catalog_offer_refs")
                            .col(CatalogOfferRefs::OfferId)
                            .col(CatalogOfferRefs::RefId)
                            .col(CatalogOfferRefs::RefVersion),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_catalog_offer_refs_offer")
                            .from(CatalogOfferRefs::Table, CatalogOfferRefs::OfferId)
                            .to(CatalogOffers::Table, CatalogOffers::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_catalog_offer_refs_ref")
                            .from_tbl(CatalogOfferRefs::Table)
                            .from_col(CatalogOfferRefs::RefId)
                            .from_col(CatalogOfferRefs::RefVersion)
                            .to_tbl(CatalogPolicyTemplates::Table)
                            .to_col(CatalogPolicyTemplates::Id)
                            .to_col(CatalogPolicyTemplates::Version)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        db.execute_unprepared(
            "CREATE INDEX ix_catalog_offer_refs_ref ON catalog_offer_refs (ref_id, ref_version)",
        )
        .await?;
        manager
            .create_table(
                Table::create()
                    .table(CatalogClauses::Table)
                    .col(
                        ColumnDef::new(CatalogClauses::CatalogId)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(CatalogClauses::Content)
                            .json_binary()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(CatalogClauses::Version)
                            .big_integer()
                            .not_null()
                            .default(1),
                    )
                    .col(
                        ColumnDef::new(CatalogClauses::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_catalog_clauses_catalog")
                            .from(CatalogClauses::Table, CatalogClauses::CatalogId)
                            .to(CatalogResources::Table, CatalogResources::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(CatalogClauses::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(CatalogOfferRefs::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(CatalogOffers::Table).to_owned())
            .await
    }
}

#[derive(Iden)]
pub enum CatalogOffers {
    Table,
    Id,
    UserId,
    UserRole,
    Visibility,
    OdrlOffer,
    Entity,
    EntityType,
    CreatedAt,
    SourceTemplateId,
    SourceTemplateVersion,
    InstantiationParameters,
    Description,
    Composition,
}

#[derive(Iden)]
pub enum CatalogOfferRefs {
    Table,
    OfferId,
    RefId,
    RefVersion,
}

#[derive(Iden)]
pub enum CatalogClauses {
    Table,
    CatalogId,
    Content,
    Version,
    UpdatedAt,
}
