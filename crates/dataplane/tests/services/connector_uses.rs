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

//! What the connector hears of the transfers, over an in-memory repository of the uses.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use connector_api::MockConnectorInstanceFacadeTrait;
use dataplane::data::factory_trait::MockDataplaneRepoTrait;
use dataplane::data::repo::connector_use::{ConnectorUse, ConnectorUseRepoTrait};
use dataplane::services::connector_uses::{ConnectorUsesService, ConnectorUsesServiceTrait};
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};

/// Uses by transfer; every kept one counts as ended.
#[derive(Default)]
struct Kept(Mutex<BTreeMap<String, ConnectorUse>>);

#[async_trait::async_trait]
impl ConnectorUseRepoTrait for Kept {
    async fn keep(&self, used: &ConnectorUse) -> Outcome<()> {
        let transfer = used.transfer.to_string();
        self.0.lock().unwrap().insert(transfer, used.clone());
        Ok(())
    }

    async fn of_transfer(&self, transfer: &Urn) -> Outcome<Option<ConnectorUse>> {
        Ok(self.0.lock().unwrap().get(transfer.as_str()).cloned())
    }

    async fn ended(&self, limit: u64) -> Outcome<Vec<ConnectorUse>> {
        let limit = usize::try_from(limit).unwrap();
        Ok(self
            .0
            .lock()
            .unwrap()
            .values()
            .take(limit)
            .cloned()
            .collect())
    }

    async fn forget(&self, transfer: &Urn) -> Outcome<()> {
        self.0.lock().unwrap().remove(transfer.as_str());
        Ok(())
    }
}

fn transfer(n: u32) -> Urn {
    format!("urn:dataplane-transfer:{n}").parse().unwrap()
}

fn instance() -> Urn {
    "urn:connector-instance:1".parse().unwrap()
}

fn service(kept: &Arc<Kept>, connector: MockConnectorInstanceFacadeTrait) -> ConnectorUsesService {
    let mut repo = MockDataplaneRepoTrait::new();
    let uses: Arc<dyn ConnectorUseRepoTrait> = kept.clone();
    repo.expect_get_connector_uses_repo().return_const(uses);
    ConnectorUsesService::new(Arc::new(repo), Arc::new(connector))
}

/// A connector that hears every start, and the ends only while `hears`.
fn connector(hears: bool) -> MockConnectorInstanceFacadeTrait {
    let mut connector = MockConnectorInstanceFacadeTrait::new();
    connector.expect_start_use().returning(|_, _| Ok(()));
    connector
        .expect_end_use()
        .returning(move |_, _| match hears {
            true => Ok(()),
            false => Err(Errors::crazy("the catalog is down")),
        });
    connector
}

/// An end the connector does not hear is told again until it does, and then forgotten.
#[tokio::test]
async fn an_end_nobody_heard_is_told_again() {
    let kept = Arc::new(Kept::default());
    let deaf = service(&kept, connector(false));
    deaf.start(&instance(), &transfer(1)).await.unwrap();
    deaf.end(&transfer(1)).await;
    assert!(deaf.catch_up(10).await.is_err());
    assert_eq!(kept.0.lock().unwrap().len(), 1);

    let back = service(&kept, connector(true));
    assert_eq!(back.catch_up(10).await.unwrap(), 1);
    assert!(kept.0.lock().unwrap().is_empty());
    assert_eq!(back.catch_up(10).await.unwrap(), 0);
}

/// The end is told at once when the connector hears it; a transfer without a connector says
/// nothing.
#[tokio::test]
async fn an_end_is_told_at_once() {
    let kept = Arc::new(Kept::default());
    let mut hearing = MockConnectorInstanceFacadeTrait::new();
    hearing.expect_start_use().returning(|_, _| Ok(()));
    hearing
        .expect_end_use()
        .withf(|of, by| *of == instance() && *by == transfer(1))
        .times(1)
        .returning(|_, _| Ok(()));
    let uses = service(&kept, hearing);

    uses.start(&instance(), &transfer(1)).await.unwrap();
    uses.end(&transfer(2)).await;
    uses.end(&transfer(1)).await;

    assert!(kept.0.lock().unwrap().is_empty());
}

/// A refused start is still kept, so its end is told: the connector may have heard it.
#[tokio::test]
async fn a_start_without_an_answer_is_ended_later() {
    let kept = Arc::new(Kept::default());
    let mut lost = MockConnectorInstanceFacadeTrait::new();
    lost.expect_start_use()
        .returning(|_, _| Err(Errors::crazy("no answer")));
    let uses = service(&kept, lost);

    assert!(uses.start(&instance(), &transfer(1)).await.is_err());
    assert_eq!(kept.0.lock().unwrap().len(), 1);
}
