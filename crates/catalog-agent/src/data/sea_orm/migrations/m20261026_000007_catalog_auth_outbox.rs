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

//! The outbox towards auth: the latest projection of each dataset and whether it arrived.

use sea_orm_migration::prelude::*;

use crate::data::sea_orm::migrations::m20261026_000001_catalog_resources::CatalogResources;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261026_000007_catalog_auth_outbox"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(CatalogAuthOutbox::Table)
                    .col(
                        ColumnDef::new(CatalogAuthOutbox::ResourceId)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(CatalogAuthOutbox::Requirements)
                            .json_binary()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(CatalogAuthOutbox::Version)
                            .big_integer()
                            .not_null()
                            .default(1),
                    )
                    .col(
                        ColumnDef::new(CatalogAuthOutbox::Attempts)
                            .integer()
                            .not_null()
                            .default(0),
                    )
                    .col(
                        ColumnDef::new(CatalogAuthOutbox::NextAttemptAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new(CatalogAuthOutbox::SentAt).timestamp_with_time_zone())
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_catalog_auth_outbox_resource")
                            .from(CatalogAuthOutbox::Table, CatalogAuthOutbox::ResourceId)
                            .to(CatalogResources::Table, CatalogResources::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("idx_catalog_auth_outbox_due")
                    .table(CatalogAuthOutbox::Table)
                    .col(CatalogAuthOutbox::SentAt)
                    .col(CatalogAuthOutbox::NextAttemptAt)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(CatalogAuthOutbox::Table).to_owned())
            .await
    }
}

#[derive(Iden)]
pub enum CatalogAuthOutbox {
    #[iden = "catalog_auth_outbox"]
    Table,
    ResourceId,
    Requirements,
    Version,
    Attempts,
    NextAttemptAt,
    SentAt,
}
