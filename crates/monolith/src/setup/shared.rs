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

//! What every agent of the process shares, beyond the config and the root context.

use common_dsp::routes::keystore;
use events::EventsModule;
use ymir_core::errors::Outcome;
use ymir_keystore::{ConfigSections, KeystoreModule, KeystoreStores};
use ymir_module_loader::RootContext;

use crate::{ConfigRouter, DsAgentConfig};

/// The single event bus, the parameters and secrets, and the sections editable at runtime.
pub(super) struct Shared {
    pub events: EventsModule,
    pub stores: KeystoreStores,
    sections: ConfigSections,
}

impl Shared {
    /// With what was saved of the editable sections already loaded.
    pub async fn compose(config: &DsAgentConfig, root: &RootContext) -> Outcome<Self> {
        let events = EventsModule::compose(root, config)?;
        let stores = KeystoreStores::build(root, events.event_sink());
        let sections = Self::sections(config, &stores);
        sections.load_saved(root.overwrite_config).await?;
        Ok(Self {
            events,
            stores,
            sections,
        })
    }

    /// What can change at runtime, under `{api}/keystore/live`; the legal person only with Gaia-X.
    fn sections(config: &DsAgentConfig, stores: &KeystoreStores) -> ConfigSections {
        let auth = config.auth();
        let sections = ConfigSections::new(stores.parameters.clone())
            .with("display", auth.display().clone())
            .with("requested_vcs", auth.requested_vcs().clone())
            .with("proxy", config.proxy().clone());
        match auth.legal_person() {
            Some(legal_person) => sections.with("legal_person", legal_person.clone()),
            None => sections,
        }
    }

    /// The keystore over all this (parameters and secrets, the agent's certificate, the editable
    /// sections and the config it booted with), and the bus for its own module.
    pub fn into_modules(
        self,
        config: &DsAgentConfig,
        root: &RootContext,
    ) -> Outcome<(EventsModule, KeystoreModule)> {
        let booted = ConfigRouter::new(config.to_json()?);
        let keystore = KeystoreModule::compose_with_stores(config, root, self.stores)
            .with_identity()
            .with_sections(self.sections)
            .with_routes(keystore::config::PREFIX, booted.router());
        Ok((self.events, keystore))
    }
}
