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
        "m20251111_000004_connector_instance_uses"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    /// The foreign key keeps an instance in use from being deleted, whoever asks at once.
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let to_instance = ForeignKey::create()
            .name("fk_instance_use")
            .from(
                ConnectorInstanceUses::Table,
                ConnectorInstanceUses::ConnectorInstanceId,
            )
            .to(ConnectorInstances::Table, ConnectorInstances::Id)
            .on_delete(ForeignKeyAction::Restrict)
            .to_owned();
        manager
            .create_table(
                Table::create()
                    .table(ConnectorInstanceUses::Table)
                    .col(
                        ColumnDef::new(ConnectorInstanceUses::ConnectorInstanceId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(ConnectorInstanceUses::TransferId)
                            .string()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(ConnectorInstanceUses::StartedAt)
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .primary_key(
                        Index::create()
                            .col(ConnectorInstanceUses::ConnectorInstanceId)
                            .col(ConnectorInstanceUses::TransferId),
                    )
                    .foreign_key(&mut to_instance.clone())
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = Table::drop().table(ConnectorInstanceUses::Table).to_owned();
        manager.drop_table(table).await
    }
}

#[derive(Iden)]
enum ConnectorInstanceUses {
    Table,
    ConnectorInstanceId,
    TransferId,
    StartedAt,
}

#[derive(Iden)]
enum ConnectorInstances {
    Table,
    Id,
}
