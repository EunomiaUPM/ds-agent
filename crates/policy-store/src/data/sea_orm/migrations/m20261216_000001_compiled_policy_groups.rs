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

//! Creates `compiled_policy_groups` (with `runtime_state JSONB`) and `compiled_policies`.

use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[derive(DeriveIden)]
enum CompiledPolicyGroups {
    Table,
    GroupId,
    Family,
    Status,
    Assigner,
    Assignee,
    SignedAt,
    ValidFrom,
    ValidUntil,
    RuntimeState,
    Version,
    UpdatedAt,
}

#[derive(DeriveIden)]
enum CompiledPolicies {
    Table,
    Id,
    GroupId,
    Seq,
    SourceId,
    Engine,
    Plan,
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(CompiledPolicyGroups::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(CompiledPolicyGroups::GroupId)
                            .text()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(CompiledPolicyGroups::Family)
                            .text()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(CompiledPolicyGroups::Status)
                            .text()
                            .not_null(),
                    )
                    .col(ColumnDef::new(CompiledPolicyGroups::Assigner).text().null())
                    .col(ColumnDef::new(CompiledPolicyGroups::Assignee).text().null())
                    .col(
                        ColumnDef::new(CompiledPolicyGroups::SignedAt)
                            .timestamp_with_time_zone()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(CompiledPolicyGroups::ValidFrom)
                            .timestamp_with_time_zone()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(CompiledPolicyGroups::ValidUntil)
                            .timestamp_with_time_zone()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(CompiledPolicyGroups::RuntimeState)
                            .json_binary()
                            .not_null()
                            .default(Expr::cust("'{}'::jsonb")),
                    )
                    .col(
                        ColumnDef::new(CompiledPolicyGroups::Version)
                            .big_integer()
                            .not_null()
                            .default(1),
                    )
                    .col(
                        ColumnDef::new(CompiledPolicyGroups::UpdatedAt)
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::current_timestamp()),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(CompiledPolicies::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(CompiledPolicies::Id)
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(CompiledPolicies::GroupId).text().not_null())
                    .col(ColumnDef::new(CompiledPolicies::Seq).integer().not_null())
                    .col(ColumnDef::new(CompiledPolicies::SourceId).text().not_null())
                    .col(ColumnDef::new(CompiledPolicies::Engine).text().not_null())
                    .col(
                        ColumnDef::new(CompiledPolicies::Plan)
                            .json_binary()
                            .not_null(),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk_compiled_policies_group_id")
                            .from(CompiledPolicies::Table, CompiledPolicies::GroupId)
                            .to(CompiledPolicyGroups::Table, CompiledPolicyGroups::GroupId)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx_compiled_policies_group_seq")
                    .table(CompiledPolicies::Table)
                    .col(CompiledPolicies::GroupId)
                    .col(CompiledPolicies::Seq)
                    .unique()
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(CompiledPolicies::Table).to_owned())
            .await?;
        manager
            .drop_table(Table::drop().table(CompiledPolicyGroups::Table).to_owned())
            .await?;
        Ok(())
    }
}
