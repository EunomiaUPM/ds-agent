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

//! `transfer.dataplane`: who moves the data of a transfer. Each entry says which profiles it
//! serves; the specs freeze at boot and the data planes are built once the composition hands
//! over what they need (the native one, its manager).

use std::collections::BTreeMap;
use std::sync::Arc;

use common::extensions::linkme::distributed_slice;
use common::extensions::{ExtensionContext, Finding, FindingCode, Freezer, NativeDecl, Table};
use ymir_core::errors::Outcome;

use crate::entities::TransferProfile;
use crate::hooks::DataPlaneFacadeTrait;

/// What a data plane declares; tag its hooks impl with
/// `#[dataplane("eunomia-native", profiles = [HTTP_PULL], enforces_data_access)]`.
pub struct DataPlaneSpec {
    pub profiles: &'static [TransferProfile],
    /// Tell apart two data planes that serve one profile.
    pub labels: &'static [&'static str],
    /// Whether it enforces the `DataAccess` phase of a policy itself.
    pub enforces_data_access: bool,
    pub build: fn(&ExtensionContext) -> Outcome<Arc<dyn DataPlaneFacadeTrait>>,
}

pub type DataPlaneDecl = NativeDecl<DataPlaneSpec>;

#[distributed_slice]
pub static DATAPLANES: [DataPlaneDecl];

/// One data plane, built.
pub struct BuiltDataPlane {
    pub id: String,
    pub spec: Arc<DataPlaneSpec>,
    pub facade: Arc<dyn DataPlaneFacadeTrait>,
}

/// The frozen `transfer.dataplane` point.
pub struct DataPlanes {
    table: Table<DataPlaneSpec>,
    cx: ExtensionContext,
}

impl DataPlanes {
    pub const POINT: &'static str = "transfer.dataplane";

    /// Freezes the point; two data planes on one profile with the same labels is an error.
    pub fn freeze(freezer: &mut Freezer) -> Self {
        let table = freezer.table(Self::POINT, DATAPLANES.iter());
        let mut by_profile: BTreeMap<(TransferProfile, Vec<&str>), &str> = BTreeMap::new();
        for entry in table.iter() {
            let mut labels = entry.piece.labels.to_vec();
            labels.sort_unstable();
            for profile in entry.piece.profiles {
                if let Some(other) = by_profile.insert((*profile, labels.clone()), &entry.meta.key)
                {
                    freezer.finding(Finding::error(
                        FindingCode::DataplaneAmbiguous,
                        Self::POINT,
                        &entry.meta.key,
                        format!("{other} also serves {profile} with the same labels"),
                    ));
                }
            }
        }
        Self {
            table,
            cx: freezer.context().clone(),
        }
    }

    /// Builds every data plane, handing them `service` (the native one takes its manager).
    pub fn build<S: Send + Sync + 'static>(&self, service: Arc<S>) -> Outcome<Vec<BuiltDataPlane>> {
        let cx = self.cx.with_service(service);
        self.table
            .iter()
            .map(|entry| {
                Ok(BuiltDataPlane {
                    id: entry.meta.key.clone(),
                    spec: entry.piece.clone(),
                    facade: (entry.piece.build)(&cx)?,
                })
            })
            .collect()
    }
}
