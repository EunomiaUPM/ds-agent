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

//! How transfer and the dataplane it mounts talk to each other. Transfer drives it through a
//! facade; it signals back how each transfer goes, and asks which policies decide an access.

use std::sync::Arc;

use dataplane::facade::DataPlaneLocalFacade;
use dataplane::setup::{DataAccessPorts, DataplaneModule, DataplanePorts};
use dataplane::{DEFAULT_SIGNAL_CHANNEL_CAPACITY, DataplaneSignalReceiver, DataplaneSignalSender};
use dataplane_remote::dps::DpsControlPlane;
use dataplane_spi::hooks::DataPlaneFacadeTrait;
use ymir_core::errors::Outcome;
use ymir_module_loader::RootContext;

use crate::data::factory::DataFactory;
use crate::data::sea_orm::factory::SeaOrmDataFactory;
use crate::protocols::dsp::facades::dataplane_facade::DataPlaneRouter;
use crate::protocols::dsp::setup::DspLinks;
use crate::services::data_access::DataAccessAgreements;
use crate::services::dataflows::{DataflowService, DataflowServiceTrait, ExternalFlows};
use crate::services::policy_store::AgreementPolicyStore;
use crate::setup::context::AppContext;
use crate::setup::extensions::{AgentExtensions, DataplanePoints};
use crate::setup::ports::AgentPorts;

/// Our end of the links, until the dataplane and the context exist.
pub(super) struct DataplaneLinks {
    signals: DataplaneSignalReceiver,
    callbacks: Option<DataplaneSignalSender>,
    /// The flows other control planes open, when the configuration serves them.
    flows: Option<Arc<ExternalFlows>>,
}

impl DataplaneLinks {
    /// The ports of the dataplane, with the other end of each link.
    pub fn compose(
        root: &RootContext,
        ports: &AgentPorts,
        extensions: &AgentExtensions,
    ) -> (DataplanePorts, Self) {
        let AgentExtensions { frozen, points } = extensions;
        let (sender, signals) = DataplaneSignalSender::open(DEFAULT_SIGNAL_CHANNEL_CAPACITY);
        let flows = points.serve_dataflows.then(|| {
            Arc::new(ExternalFlows::new(
                Arc::new(DpsControlPlane),
                frozen.compiler.clone(),
            ))
        });
        let policies = DataAccessAgreements::new(
            SeaOrmDataFactory::new(root.db.clone()).transfer_process_repo(),
            ports.agreements.clone(),
            Arc::new(AgreementPolicyStore::over(ports, frozen)),
            flows.clone(),
        );
        let dataplane = DataplanePorts {
            connector: ports.connectors.clone(),
            signals: sender.clone(),
            bindings: points.bindings.clone(),
            access: DataAccessPorts {
                policies: Arc::new(policies),
                pdp: frozen.pdp.clone(),
                credentials: frozen.credentials.clone(),
            },
            keystore: ports.keystore.clone(),
        };
        let links = Self {
            signals,
            callbacks: points.dataplanes.has_remote().then_some(sender),
            flows,
        };
        (dataplane, links)
    }

    /// Every data plane behind one facade: ours, already mounted, and the ones outside.
    pub fn facade(
        &self,
        dataplane: &DataplaneModule,
        points: &DataplanePoints,
    ) -> Outcome<Arc<dyn DataPlaneFacadeTrait>> {
        if let Some(flows) = &self.flows {
            flows.bind(dataplane.transfers());
        }
        let planes = points.dataplanes.build(dataplane.local_manager())?;
        Ok(Arc::new(DataPlaneRouter::new(planes)))
    }

    /// What the DSP plane acts on, once there is a context.
    pub fn into_dsp(self, ctx: &Arc<AppContext>, dataplane: &DataplaneModule) -> DspLinks {
        let dataflows = self.flows.map(|flows| {
            let native = Arc::new(DataPlaneLocalFacade::new(dataplane.local_manager()));
            Arc::new(DataflowService::new(ctx.clone(), native, flows))
                as Arc<dyn DataflowServiceTrait>
        });
        DspLinks {
            signals: self.signals,
            callbacks: self.callbacks,
            dataflows,
            gate: dataplane.gate(),
        }
    }
}
