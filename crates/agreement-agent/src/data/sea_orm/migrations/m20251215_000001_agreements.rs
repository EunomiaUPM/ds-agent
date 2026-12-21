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
        "m20251215_000001_agreements"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(AgreementAgentAgreements::Table)
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::Id)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::UserId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::UserRole)
                            .string_len(255)
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::Visibility)
                            .string_len(16)
                            .not_null(),
                    )
                    // No FK: the negotiation is another context.
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::NegotiationAgentProcessId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::NegotiationAgentMessageId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::ConsumerParticipantId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::ProviderParticipantId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::AgreementContent)
                            .json_binary()
                            .not_null(),
                    )
                    .col(ColumnDef::new(AgreementAgentAgreements::ContentDigest).string())
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::Target)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::State)
                            .string_len(16)
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::Published)
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::SignedAt)
                            .timestamp_with_time_zone(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::ValidUntil)
                            .timestamp_with_time_zone(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::EndedAt)
                            .timestamp_with_time_zone(),
                    )
                    .col(ColumnDef::new(AgreementAgentAgreements::EndReason).string())
                    .col(ColumnDef::new(AgreementAgentAgreements::VocabularyVersion).string())
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::Version)
                            .integer()
                            .not_null()
                            .default(1),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::CreatedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(AgreementAgentAgreements::UpdatedAt)
                            .timestamp_with_time_zone(),
                    )
                    .to_owned(),
            )
            .await?;
        // The monitor finds the agreements that are due in one query.
        manager
            .create_index(
                Index::create()
                    .name("idx-agreement_agent_agreements-state-valid_until")
                    .table(AgreementAgentAgreements::Table)
                    .col(AgreementAgentAgreements::State)
                    .col(AgreementAgentAgreements::ValidUntil)
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(AgreementAgentAgreements::Table)
                    .to_owned(),
            )
            .await
    }
}

#[derive(Iden)]
pub enum AgreementAgentAgreements {
    Table,
    Id,
    UserId,
    UserRole,
    Visibility,
    NegotiationAgentProcessId,
    NegotiationAgentMessageId,
    ConsumerParticipantId,
    ProviderParticipantId,
    AgreementContent,
    ContentDigest,
    Target,
    State,
    Published,
    SignedAt,
    ValidUntil,
    EndedAt,
    EndReason,
    VocabularyVersion,
    Version,
    CreatedAt,
    UpdatedAt,
}
