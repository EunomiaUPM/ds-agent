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

//! DSP flows between a provider and a consumer composed in-process, each over its own Postgres
//! database. They need `DATABASE_URL`, and cache in Redis when `REDIS_URL` is set; run with
//! `task test:integration`.

#[path = "../support/mod.rs"]
mod support;

mod bff_gateway;
mod catalog;
mod composed_policies;
mod credentials;
mod dataflows;
mod dataplane_auth;
mod events_and_keystore;
mod inheritance;
mod negotiation;
mod transfer;
mod transfer_kafka;
mod transfer_push_lifecycle;
mod usage_limit;
