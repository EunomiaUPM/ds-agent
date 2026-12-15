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

//! The module that mounts `{api}/admin/extensions` next to the agent's own modules.

use std::sync::Arc;

use axum::Router;
use ymir_module_loader::service_module::ServiceModuleTrait;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::extensions::catalogue::Catalogue;
use crate::extensions::http::ExtensionsAdminRouter;

pub struct ExtensionsModule {
    catalogue: Arc<Catalogue>,
    base: String,
    validator: Arc<dyn OauthTokenValidatorTrait>,
}

impl ExtensionsModule {
    /// `api` is the API prefix, such as `/api/v1`; prints the boot table.
    pub fn new(
        catalogue: Arc<Catalogue>,
        api: &str,
        validator: Arc<dyn OauthTokenValidatorTrait>,
    ) -> Self {
        catalogue.log();
        Self {
            catalogue,
            base: format!("{api}/admin"),
            validator,
        }
    }
}

impl ServiceModuleTrait for ExtensionsModule {
    fn name(&self) -> &'static str {
        "extensions"
    }

    fn http(&self) -> Option<(String, Router)> {
        let router =
            ExtensionsAdminRouter::new(self.catalogue.clone()).router(self.validator.clone());
        Some((self.base.clone(), router))
    }
}
