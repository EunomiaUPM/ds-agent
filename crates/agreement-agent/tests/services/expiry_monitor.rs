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

//! ExpiryMonitor sweeps over a mocked agreement service.

use std::sync::Arc;

use agreement_agent::services::agreement::MockAgreementServiceTrait;
use agreement_agent::workers::ExpiryMonitor;
use mockall::Sequence;
use ymir_core::errors::Errors;

/// A full batch asks for another one; a short batch ends the sweep.
#[tokio::test]
async fn sweep_runs_until_a_batch_is_short() {
    let mut service = MockAgreementServiceTrait::new();
    let mut seq = Sequence::new();
    service
        .expect_expire_due()
        .times(1)
        .in_sequence(&mut seq)
        .returning(|_, limit| Ok(usize::try_from(limit).unwrap()));
    service
        .expect_expire_due()
        .times(1)
        .in_sequence(&mut seq)
        .returning(|_, _| Ok(3));

    assert_eq!(ExpiryMonitor::new(Arc::new(service)).sweep().await, 103);
}

/// A failing batch stops the sweep until the next tick.
#[tokio::test]
async fn sweep_stops_on_failure() {
    let mut service = MockAgreementServiceTrait::new();
    service
        .expect_expire_due()
        .times(1)
        .returning(|_, _| Err(Errors::db("busy")));

    assert_eq!(ExpiryMonitor::new(Arc::new(service)).sweep().await, 0);
}
