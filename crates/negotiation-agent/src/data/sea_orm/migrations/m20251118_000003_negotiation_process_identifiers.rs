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

use sea_orm_migration::prelude::*;

pub struct Migration;
impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20251118_000003_negotiation_process_identifiers"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(NegotiationAgentIdentifiers::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(NegotiationAgentIdentifiers::Id)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentIdentifiers::UserId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentIdentifiers::UserRole)
                            .string_len(255)
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentIdentifiers::Visibility)
                            .string_len(16)
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentIdentifiers::NegotiationAgentProcessId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentIdentifiers::IdKey)
                            .string()
                            .not_null(),
                    )
                    .col(ColumnDef::new(NegotiationAgentIdentifiers::IdValue).string())
                    .foreign_key(
                        ForeignKey::create()
                            .name("fk-negotiation_identifiers-process_id")
                            .from(
                                NegotiationAgentIdentifiers::Table,
                                NegotiationAgentIdentifiers::NegotiationAgentProcessId,
                            )
                            .to(NegotiationAgentProcess::Table, NegotiationAgentProcess::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .unique()
                    .table(NegotiationAgentIdentifiers::Table)
                    .col(NegotiationAgentIdentifiers::NegotiationAgentProcessId)
                    .col(NegotiationAgentIdentifiers::IdKey)
                    .name("uk_negotiation_identifiers_process_key")
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .table(NegotiationAgentIdentifiers::Table)
                    .col(NegotiationAgentIdentifiers::IdValue)
                    .name("idx_negotiation_identifiers_value")
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(NegotiationAgentIdentifiers::Table)
                    .to_owned(),
            )
            .await
    }
}

#[derive(Iden)]
pub enum NegotiationAgentIdentifiers {
    Table,
    Id,
    UserId,
    UserRole,
    Visibility,
    NegotiationAgentProcessId,
    IdKey,
    IdValue,
}

#[derive(Iden)]
pub enum NegotiationAgentProcess {
    Table,
    Id,
}
