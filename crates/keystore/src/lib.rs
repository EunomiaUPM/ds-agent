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

//! Keystore: `ymir-keystore` (versioned parameters and secrets, per user and of the system) plus
//! this agent's application config, served read-only under `{api}/keystore/config`.
//!
//! Modules: [`data`], [`services`], [`http`] (the config) and [`setup`].

pub mod data;
pub mod http;
pub mod services;
pub mod setup;

pub use setup::KeystoreModule;
pub use ymir_keystore::{
    CertificateInfo, Entry, IDENTITY_KEY, IdentityStore, Key, KeyPrefix, KeystoreListener,
    LiveConfig, LiveConfigEdit, LiveConfigView, ParameterStore, SecretEntry, SecretStore,
    SecretValue, entities, get_keystore_migrations,
};
