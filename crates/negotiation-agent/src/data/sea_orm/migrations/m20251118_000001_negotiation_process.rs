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
        "m20251118_000001_negotiation_process"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(NegotiationAgentProcess::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::Id)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::UserId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::UserRole)
                            .string_len(255)
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::Visibility)
                            .string_len(16)
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::State)
                            .string()
                            .not_null(),
                    )
                    .col(ColumnDef::new(NegotiationAgentProcess::StateAttribute).string())
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::AssociatedAgentPeer)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::Protocol)
                            .string()
                            .not_null(),
                    )
                    .col(ColumnDef::new(NegotiationAgentProcess::CallbackAddress).string())
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::Role)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::Properties)
                            .json_binary()
                            .not_null(),
                    )
                    .col(ColumnDef::new(NegotiationAgentProcess::ErrorDetails).json_binary())
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::Version)
                            .big_integer()
                            .not_null()
                            .default(0),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(NegotiationAgentProcess::UpdatedAt)
                            .timestamp_with_time_zone(),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .name("idx-negotiation_agent_process-properties_gin")
                    .table(NegotiationAgentProcess::Table)
                    .col(NegotiationAgentProcess::Properties)
                    .index_type(IndexType::Custom(DynIden::new("GIN")))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(DspIdempotencyRecords::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(DspIdempotencyRecords::Agent)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(DspIdempotencyRecords::Key)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(DspIdempotencyRecords::CanonicalHash)
                            .binary()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(DspIdempotencyRecords::FirstSeenAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(DspIdempotencyRecords::ProcessVersionAtClaim)
                            .big_integer()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(DspIdempotencyRecords::ProcessVersionAfter)
                            .big_integer()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(DspIdempotencyRecords::Response)
                            .json_binary()
                            .null(),
                    )
                    .col(
                        ColumnDef::new(DspIdempotencyRecords::ExpiresAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .primary_key(
                        Index::create()
                            .col(DspIdempotencyRecords::Agent)
                            .col(DspIdempotencyRecords::Key),
                    )
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .if_not_exists()
                    .table(DspIdempotencyRecords::Table)
                    .col(DspIdempotencyRecords::Agent)
                    .col(DspIdempotencyRecords::ExpiresAt)
                    .name("idx_dsp_idempotency_expires")
                    .to_owned(),
            )
            .await?;

        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_index(
                Index::drop()
                    .name("idx-negotiation_agent_process-properties_gin")
                    .table(NegotiationAgentProcess::Table)
                    .to_owned(),
            )
            .await?;
        manager
            .drop_table(
                Table::drop()
                    .table(NegotiationAgentProcess::Table)
                    .to_owned(),
            )
            .await
    }
}

#[derive(Iden)]
enum DspIdempotencyRecords {
    Table,
    Agent,
    Key,
    CanonicalHash,
    FirstSeenAt,
    ProcessVersionAtClaim,
    ProcessVersionAfter,
    Response,
    ExpiresAt,
}

#[derive(Iden)]
pub enum NegotiationAgentProcess {
    Table,
    Id,
    UserId,
    UserRole,
    Visibility,
    State,
    StateAttribute,
    AssociatedAgentPeer,
    Protocol,
    CallbackAddress,
    Role,
    Properties,
    ErrorDetails,
    Version,
    CreatedAt,
    UpdatedAt,
}
