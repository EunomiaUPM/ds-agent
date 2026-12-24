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

pub mod m20251128_0000001_dataplane_transfers;
pub mod m20251128_0000002_dataplane_fields;
pub mod m20251128_0000003_transfer_events;
pub mod m20251128_000004_dataplane_transfer_logs;
pub mod m20251215_000005_dataplane_agreement_uses;
pub mod m20261216_000006_drop_dataplane_agreement_uses;
pub mod m20261216_000007_dataplane_coordination;
pub mod m20261224_000008_dataplane_connector_uses;

/// The dataplane tables.
pub struct DataplaneMigrations;

impl DataplaneMigrations {
    /// In creation order.
    pub fn all() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20251128_0000001_dataplane_transfers::Migration),
            Box::new(m20251128_0000002_dataplane_fields::Migration),
            Box::new(m20251128_0000003_transfer_events::Migration),
            Box::new(m20251128_000004_dataplane_transfer_logs::Migration),
            Box::new(m20251215_000005_dataplane_agreement_uses::Migration),
            Box::new(m20261216_000006_drop_dataplane_agreement_uses::Migration),
            Box::new(m20261216_000007_dataplane_coordination::Migration),
            Box::new(m20261224_000008_dataplane_connector_uses::Migration),
        ]
    }
}
