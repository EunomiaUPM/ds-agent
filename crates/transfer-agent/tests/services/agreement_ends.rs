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

//! AgreementEndsWorker over a mocked transfer process repository, without a gate.

use std::sync::Arc;

use common_access::facades::agreement::notices::NoAgreementNotices;
use common_access::facades::agreement::{AgreementChange, AgreementState};
use dataplane_api::entities::TransferRole;
use transfer_agent::data::repo::transfer_process::MockTransferProcessRepoTrait;
use transfer_agent::protocols::dsp::services::agreement_ends::AgreementEndsWorker;
use transfer_agent::protocols::dsp::setup::DspContext;

use crate::support::context::TestContext;
use crate::support::extensions::TestExtensions;

const AGREEMENT: &str = "urn:uuid:44444444-4444-4444-4444-000000000001";

fn worker(repo: MockTransferProcessRepoTrait) -> AgreementEndsWorker {
    let ctx = TestContext::new().process_repo(repo).build();
    let (dsp, _) = DspContext::build(ctx.clone(), &TestExtensions::frozen()).unwrap();
    AgreementEndsWorker::new(
        Arc::new(NoAgreementNotices),
        None,
        ctx,
        dsp.outbound.clone(),
    )
}

fn change(state: AgreementState) -> AgreementChange {
    AgreementChange {
        agreement_id: AGREEMENT.into(),
        state,
    }
}

/// A non-final state touches no transfer.
#[tokio::test]
async fn active_change_is_ignored() {
    worker(MockTransferProcessRepoTrait::new())
        .on_change(&change(AgreementState::Active))
        .await;
}

/// A revoked agreement looks up our provider transfers in every live state.
#[tokio::test]
async fn revocation_looks_up_live_provider_transfers() {
    let mut repo = MockTransferProcessRepoTrait::new();
    repo.expect_get_all_transfer_processes()
        .withf(|_, filter, _, _| {
            filter.role == Some(TransferRole::Provider)
                && filter.agreement_id.as_ref().map(|a| a.to_string()) == Some(AGREEMENT.into())
        })
        .times(3)
        .returning(|_, _, _, _| Ok(Vec::new()));

    worker(repo)
        .on_change(&change(AgreementState::Revoked))
        .await;
}
