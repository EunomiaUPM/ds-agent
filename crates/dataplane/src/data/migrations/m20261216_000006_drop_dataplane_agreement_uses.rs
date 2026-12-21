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

//! Drops `dataplane_agreement_uses`, superseded by `compiled_policy_groups.runtime_state`.

use sea_orm_migration::prelude::*;

use crate::data::migrations::m20251215_000005_dataplane_agreement_uses::DataplaneAgreementUses;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261216_000006_drop_dataplane_agreement_uses"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(DataplaneAgreementUses::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(DataplaneAgreementUses::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(DataplaneAgreementUses::AgreementId)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(DataplaneAgreementUses::Uses)
                            .big_integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(DataplaneAgreementUses::UsageLimit).big_integer())
                    .col(
                        ColumnDef::new(DataplaneAgreementUses::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .to_owned(),
            )
            .await
    }
}
