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

use std::sync::Arc;

use ymir_issuer::IssuerTrait;

use super::{GaiaSelfAttesterTrait, GaiaServicesTrait};

/// Gaia-X self-attestation and the local issuer that signs it: configured together, with the
/// legal person.
pub struct GaiaServices {
    attester: Arc<dyn GaiaSelfAttesterTrait>,
    issuer: Arc<dyn IssuerTrait>,
}

impl GaiaServices {
    pub fn new(attester: Arc<dyn GaiaSelfAttesterTrait>, issuer: Arc<dyn IssuerTrait>) -> Self {
        Self { attester, issuer }
    }
}

impl GaiaServicesTrait for GaiaServices {
    fn attester(&self) -> Arc<dyn GaiaSelfAttesterTrait> {
        self.attester.clone()
    }

    fn issuer(&self) -> Arc<dyn IssuerTrait> {
        self.issuer.clone()
    }
}
