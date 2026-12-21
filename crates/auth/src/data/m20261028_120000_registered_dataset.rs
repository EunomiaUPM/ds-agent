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
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(RegisteredDatasets::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(RegisteredDatasets::Id)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(RegisteredDatasets::CatalogId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(RegisteredDatasets::Location)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(RegisteredDatasets::Requirements)
                            .json_binary()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(RegisteredDatasets::OwnerUserId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(RegisteredDatasets::OwnerRole)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(RegisteredDatasets::OwnerVisibility)
                            .string_len(16)
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(RegisteredDatasets::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(RegisteredDatasets::Table).to_owned())
            .await
    }
}

#[derive(Iden)]
pub enum RegisteredDatasets {
    #[iden = "registered_datasets"]
    Table,
    Id,
    CatalogId,
    Location,
    Requirements,
    OwnerUserId,
    OwnerRole,
    OwnerVisibility,
    UpdatedAt,
}
