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

//! A remote data plane as the freezer sees it, whatever its transport.

use std::sync::Arc;

use common::extensions::{DataPlaneConfig, DeclMeta, DeclTrait, ExtensionContext, Modality};
use dataplane_api::entities::TransferProfile;
use dataplane_api::extensions::DataPlaneSpec;
use dataplane_api::hooks::DataPlaneFacadeTrait;
use serde_json::json;
use ymir_core::errors::{Errors, Outcome};

use crate::signaling::{SignalingDataPlane, SignalingTransport};

pub struct RemoteDataPlaneDecl {
    pub(crate) config: DataPlaneConfig,
    /// Who wrote it and which version, for the catalogue.
    pub(crate) origin: &'static str,
    pub(crate) version: &'static str,
    pub(crate) modality: Modality,
    pub(crate) transport: Arc<dyn SignalingTransport>,
}

impl RemoteDataPlaneDecl {
    /// The profiles it serves; one we do not know stops the boot.
    fn profiles(&self) -> Outcome<Vec<TransferProfile>> {
        self.config
            .profiles
            .iter()
            .map(|name| {
                TransferProfile::of_name(name).ok_or_else(|| {
                    Errors::crazy(format!(
                        "dataplanes[{}] serves unknown profile {name}",
                        self.config.id
                    ))
                })
            })
            .collect()
    }
}

impl DeclTrait<DataPlaneSpec> for RemoteDataPlaneDecl {
    fn meta(&self) -> DeclMeta {
        DeclMeta {
            key: self.config.id.clone(),
            crate_name: self.origin,
            crate_version: self.version,
            modality: self.modality,
            replaces: false,
            description: "Data plane outside the process",
            details: json!({
                "endpoint": self.config.endpoint,
                "profiles": self.config.profiles,
                "labels": self.config.labels,
                "enforcesDataAccess": self.config.enforces_data_access,
            }),
        }
    }

    fn build(&self, _cx: &ExtensionContext) -> Outcome<Arc<DataPlaneSpec>> {
        let config = self.config.clone();
        let transport = self.transport.clone();
        Ok(Arc::new(DataPlaneSpec {
            profiles: self.profiles()?,
            labels: self.config.labels.clone(),
            enforces_data_access: self.config.enforces_data_access,
            build: Arc::new(move |_| {
                let plane = SignalingDataPlane::new(&config, transport.clone());
                Ok(Arc::new(plane) as Arc<dyn DataPlaneFacadeTrait>)
            }),
        }))
    }
}
