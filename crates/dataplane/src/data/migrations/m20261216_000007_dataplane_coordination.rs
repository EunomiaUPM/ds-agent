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

//! Creates `dataplane_delivery_state` and `dataplane_kafka_leases` so multi-replica `FINITE`
//! quotas, retry budgets, and Kafka push leases coordinate in PostgreSQL without requiring Redis.

use sea_orm_migration::prelude::*;

pub struct Migration;

impl MigrationName for Migration {
    fn name(&self) -> &str {
        "m20261216_000007_dataplane_coordination"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(DataplaneDeliveryState::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(DataplaneDeliveryState::DataplaneId)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(DataplaneDeliveryState::FiniteSlot).string())
                    .col(
                        ColumnDef::new(DataplaneDeliveryState::ConsecutiveFailures)
                            .integer()
                            .not_null()
                            .default(0),
                    )
                    .col(
                        ColumnDef::new(DataplaneDeliveryState::UpdatedAt)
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
                    .table(DataplaneKafkaLeases::Table)
                    .if_not_exists()
                    .col(
                        ColumnDef::new(DataplaneKafkaLeases::DataplaneId)
                            .string()
                            .not_null()
                            .primary_key(),
                    )
                    .col(
                        ColumnDef::new(DataplaneKafkaLeases::OwnerToken)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(DataplaneKafkaLeases::ExpiresAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(DataplaneKafkaLeases::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await?;
        manager
            .drop_table(
                Table::drop()
                    .table(DataplaneDeliveryState::Table)
                    .if_exists()
                    .to_owned(),
            )
            .await
    }
}

#[derive(Iden)]
enum DataplaneDeliveryState {
    Table,
    DataplaneId,
    FiniteSlot,
    ConsecutiveFailures,
    UpdatedAt,
}

#[derive(Iden)]
enum DataplaneKafkaLeases {
    Table,
    DataplaneId,
    OwnerToken,
    ExpiresAt,
}
