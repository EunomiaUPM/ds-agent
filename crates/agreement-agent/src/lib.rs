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

//! Agreement agent: the agreements negotiations sign, their lifecycle and validity, and the
//! monitor that expires them. Hosted by the negotiation process; others read it by facade.

pub mod data;
pub mod entities;
pub mod facades;
pub mod http;
pub mod services;
pub mod setup;
pub mod workers;

mod agreement_lifecycle;
mod errors;

pub use agreement_lifecycle::AgreementLifecyclePayload;
pub use errors::{AgreementConflict, AgreementErrors};

pub use data::sea_orm::migrations::get_agreement_agent_migrations;
pub use services::agreement::views::AgreementView;
