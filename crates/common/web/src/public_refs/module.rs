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

//! The public references as a module, mounted at `/open` of every agent process.

use std::sync::Arc;

use axum::Router;
use common_dsp::routes;
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostSetConfigTrait, Transport};
use ymir_module_loader::AgentModuleTrait;

use crate::public_refs::{PublicRefsRouter, PublicResolverTrait};

/// The public references of the agents in this process.
pub struct PublicRefsModule {
    router: Router,
}

impl PublicRefsModule {
    /// Canonical URLs hang from the exterior HTTP host of `address`, this process's.
    pub fn new(address: &ApiAddress, resolvers: Vec<Arc<dyn PublicResolverTrait>>) -> Self {
        let base = address.hosts().url(Transport::Http);
        Self {
            router: PublicRefsRouter::new(base, resolvers).router(),
        }
    }
}

impl AgentModuleTrait for PublicRefsModule {
    fn name(&self) -> &'static str {
        "public-refs"
    }

    fn http(&self) -> Option<(String, Router)> {
        Some((routes::public_refs::PREFIX.to_string(), self.router.clone()))
    }
}
