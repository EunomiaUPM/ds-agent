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

//! Rules written with `controlplane_spi` alone, over a fake flow: they run on the message the peer
//! sent, before anything is loaded, and only where a peer is heard.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common_extensions::{checkpoint, ExtensionContext, ExtensionsConfig, FindingCode, Freezer};
use common_flow::{
    CheckpointDecl, CheckpointExtensions, FlowCx, FlowError, FlowRunner, FlowTrait, CHECKPOINTS,
    RULES,
};
use serde_json::{json, Value};
use ymir_core::errors::Outcome;
use ymir_data::repo::sea_orm::AutocommitUnitOfWorkFactory;

/// What a package writes: only this crate in its imports.
mod package {
    use controlplane_spi::{rules, DspMessage, Validator};

    struct Dataspace;

    #[rules]
    impl Dataspace {
        /// Every participant is a `did:web`.
        #[rule("test.heard.*", stage = Profile)]
        fn did_web() -> Validator<DspMessage> {
            Validator::new().ensure("peer", "not a did:web", |m: &DspMessage| {
                m.peer.starts_with("did:web:")
            })
        }

        /// The message says what it is for, whatever alias the peer gives to the term.
        #[rule("test.heard.open", stage = Profile)]
        fn purpose() -> Validator<DspMessage> {
            Validator::new().ensure("purpose", "missing", |m: &DspMessage| {
                m.expanded.get("https://example.org/purpose").is_some()
            })
        }
    }
}

/// Hears a peer, or not, as `PEERS` says.
#[derive(Default)]
struct Fake<const PEERS: bool> {
    loads: AtomicUsize,
}

#[async_trait::async_trait]
impl<const PEERS: bool> FlowTrait for Fake<PEERS> {
    type Key = &'static str;
    type Caller = String;
    type Input = Value;
    type Facts = ();
    type Output = ();

    const HEARS_PEERS: bool = PEERS;

    fn heard(&self, peer: &String, input: &Value) -> Option<controlplane_spi::DspMessage> {
        PEERS.then(|| controlplane_spi::DspMessage {
            peer: peer.clone(),
            json: input.clone(),
            expanded: input.clone(),
        })
    }

    fn key(&self, _: &Value) -> &'static str {
        "open"
    }

    async fn load(&self, _: &FlowCx<'_, String>, _: Value) -> Outcome<()> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn apply(&self, _: &FlowCx<'_, String>, _: (), _: Option<Value>) -> Outcome<()> {
        Ok(())
    }
}

type Hearing = Fake<true>;

checkpoint!("test.heard.open", flow = Hearing, key = "open");

struct Fixture;

impl Fixture {
    fn freeze(checkpoints: &[&CheckpointDecl]) -> Result<CheckpointExtensions, Vec<FindingCode>> {
        let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
        let frozen = CheckpointExtensions::freeze_from(
            &mut freezer,
            checkpoints.iter().copied(),
            RULES.iter(),
        );
        match freezer.finish() {
            Ok(_) => Ok(frozen),
            Err(found) => Err(found.iter().map(|f| f.code).collect()),
        }
    }

    async fn run(peer: &str, body: Value) -> (Result<(), FlowError>, usize) {
        let flow = Arc::new(Fake::<true>::default());
        let frozen = Self::freeze(&CHECKPOINTS.iter().collect::<Vec<_>>()).unwrap();
        let uow = Arc::new(AutocommitUnitOfWorkFactory);
        let runner = FlowRunner::from_checkpoints(flow.clone(), uow, &frozen)
            .unwrap()
            .build();
        let result = runner.run(&peer.to_string(), body).await;
        (result, flow.loads.load(Ordering::SeqCst))
    }
}

/// A message every rule accepts goes on as if there were no package.
#[tokio::test]
async fn a_good_message_passes() {
    let body = json!({ "https://example.org/purpose": "research" });
    let (result, loads) = Fixture::run("did:web:good", body).await;
    assert!(result.is_ok());
    assert_eq!(loads, 1);
}

/// Both rules answer at once, and nothing was loaded for the message.
#[tokio::test]
async fn a_bad_message_stops_before_loading() {
    let (result, loads) = Fixture::run("did:key:other", json!({})).await;
    let reasons = result.unwrap_err().reasons();
    assert!(reasons.iter().any(|r| r.contains("did:web")), "{reasons:?}");
    assert!(reasons.iter().any(|r| r.contains("purpose")), "{reasons:?}");
    assert_eq!(loads, 0);
}

/// On a flow that hears no peer the rule would never run, so the boot stops.
#[test]
fn a_rule_where_no_peer_is_heard_is_a_finding() {
    let open = CHECKPOINTS.iter().next().unwrap();
    let deaf = CheckpointDecl {
        hears_peers: Fake::<false>::HEARS_PEERS,
        ..*open
    };
    let found = Fixture::freeze(&[&deaf]).err().unwrap();
    assert_eq!(found, vec![FindingCode::RuleSubject; 2]);
}
