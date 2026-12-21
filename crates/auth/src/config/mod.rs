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

//! The `auth` section, and the config of the agent run on its own.

mod agent_config;
mod auth_config;
mod entity_client;
mod legal_person;

pub use agent_config::AuthAgentConfig;
pub use auth_config::AuthConfig;
pub use entity_client::{DisplayInfo, EntityClientConfig};
pub use legal_person::{AddressInfo, LegalPersonInfo};
