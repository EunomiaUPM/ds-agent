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

//! The auth agent of the process, with what hangs from it.

use auth::setup::{AuthModule, AuthSeeder};
use events::EventsModule;
use ymir_core::config::address::AddressConfigTrait;
use ymir_core::errors::Outcome;
use ymir_core::utils::read;
use ymir_keystore::{KeystoreListener, IDENTITY_KEY};
use ymir_module_loader::RootContext;

use crate::DsAgentConfig;

/// The GNAP client class every ds-agent presents itself with (RFC 9635 §2.3).
const CLASS_ID: &str = "eunomia-ds-agent";

pub(super) struct OwnAuth {
    pub module: AuthModule,
    /// Gives the wallet the new key when the certificate changes (`{api}/keystore/identity`).
    pub rebind: KeystoreListener,
    /// Onboards the agent's own wallet.
    pub onboarder: AuthSeeder,
}

impl OwnAuth {
    pub async fn compose(
        config: &DsAgentConfig,
        root: &RootContext,
        events: &EventsModule,
    ) -> Outcome<Self> {
        let module = AuthModule::compose(
            config.address(),
            CLASS_ID,
            config.auth(),
            read(config.openapi_path())?,
            root,
            events.event_sink(),
        )
        .await?;
        let wallet = module.wallet_handle();
        let rebind = KeystoreListener::new(
            "identity-rebind",
            events.event_bus(),
            IDENTITY_KEY,
            move || {
                let wallet = wallet.clone();
                async move { wallet.rebind_identity().await }
            },
        );
        let onboarder = module.seeder(events.node_identity());
        Ok(Self {
            module,
            rebind,
            onboarder,
        })
    }
}
