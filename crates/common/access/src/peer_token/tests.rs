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

//! Getting a peer's token and sending with it, over a mock of the grants facade.

use mockall::Sequence;
use ymir_core::errors::Errors;
use ymir_core::types::access::UserInfo;
use ymir_gnap::grant_request::access::AccessNeed;

use auth_api::{MockGrantsFacadeTrait, PeerToken};

use super::GrantsFacadeExt;

const PEER: &str = "did:web:peer";

fn need() -> AccessNeed {
    AccessNeed::Callback {
        base: "http://peer/dsp/current".to_string(),
    }
}

/// A facade whose first answer is that the grant is pending; it is asked for only once.
fn pending() -> MockGrantsFacadeTrait {
    let mut grants = MockGrantsFacadeTrait::new();
    grants
        .expect_peer_token()
        .times(1)
        .returning(|_, _, _, _| Ok(PeerToken::Pending));
    grants
}

/// Waiting for a pending grant follows it, without requesting it again at each poll.
#[tokio::test]
async fn waiting_for_a_grant_requests_it_once() {
    let mut grants = pending();
    let mut order = Sequence::new();
    for answer in [PeerToken::Pending, PeerToken::Ready("token".to_string())] {
        grants
            .expect_pending_peer_token()
            .times(1)
            .in_sequence(&mut order)
            .return_once(move |_, _, _| Ok(answer));
    }

    let token = grants
        .obtain_peer_token(&UserInfo::system(), PEER, &need(), false)
        .await
        .unwrap();

    assert_eq!(token.as_deref(), Some("token"));
}

/// A grant the peer refuses while it is waited for stops the wait, and nothing is sent.
#[tokio::test]
async fn refusal_while_waiting_sends_nothing() {
    let mut grants = pending();
    grants
        .expect_pending_peer_token()
        .times(1)
        .returning(|_, _, _| Err(Errors::forbidden("no credential")));

    let sent = grants
        .send_with_peer_token(&UserInfo::system(), PEER, &need(), false, |_| async {
            Ok("sent")
        })
        .await;

    let error = sent.expect_err("the refusal is the answer");
    assert!(matches!(error, Errors::ForbiddenError { .. }));
    assert_eq!(error.reason(), "no credential");
}

/// A token that cannot be asked for (an unknown peer) still sends without one: the peer decides.
#[tokio::test]
async fn unknown_peer_is_called_without_a_token() {
    let mut grants = MockGrantsFacadeTrait::new();
    grants
        .expect_peer_token()
        .returning(|_, id, _, _| Err(Errors::missing_resource(id, "unknown peer")));

    let had_token = grants
        .send_with_peer_token(
            &UserInfo::system(),
            PEER,
            &need(),
            false,
            |headers| async move { Ok(headers.is_some()) },
        )
        .await
        .unwrap();

    assert!(!had_token);
}
