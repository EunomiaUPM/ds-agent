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

//! Agreement migrations.

use policy_store::PolicyStoreMigrations;
use sea_orm_migration::prelude::*;
mod m20251215_000001_agreements;

/// The tables of the agreements and of their compiled policy groups.
pub struct AgreementMigrations;

impl AgreementMigrations {
    /// In creation order.
    pub fn all() -> Vec<Box<dyn MigrationTrait>> {
        let mut migrations: Vec<Box<dyn MigrationTrait>> =
            vec![Box::new(m20251215_000001_agreements::Migration)];
        migrations.extend(PolicyStoreMigrations::all());
        migrations
    }
}
