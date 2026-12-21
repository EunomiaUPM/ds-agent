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

//! VerifierModule: checking a peer's presentation and closing its GNAP interaction with the
//! result, whether it passed or not.

use auth::errors::GrantConflict;
use auth::modules::VerifierModule;
use ymir_core::errors::Errors;
use ymir_crypto::Verified;
use ymir_gnap::finish::InteractionFinishResponse;
use ymir_gnap::GrantStatus;
use ymir_oid4vc::errors::AuthorizationErrorCode;
use ymir_oid4vc::verification::{DirectPostPayload, VerificationStatus};

use crate::support::builders::{recv_grant, recv_interaction, recv_verification, signed_vp};
use crate::support::mocks::Doubles;

fn payload() -> DirectPostPayload {
    DirectPostPayload::Presentation {
        vp_token: "vp-token".to_string(),
    }
}

/// The verification opened with `state-1`, for grant `g-1`.
fn opened(d: &mut Doubles) {
    d.repos
        .recv_verification
        .expect_get_by_state()
        .withf(|state| state == "state-1")
        .returning(|_| Ok(recv_verification("g-1", None)));
    d.repos
        .recv_interaction
        .expect_get_latest_by_grant()
        .withf(|id| id == "g-1")
        .returning(|id| Ok(recv_interaction(id)));
}

/// The verification is stored as the verifier left it and the interaction finishes with success.
#[tokio::test]
async fn valid_presentation_finishes_the_interaction() {
    let mut d = Doubles::default();
    opened(&mut d);
    d.verifier
        .expect_verify_all()
        .withf(|_, token| token == "vp-token")
        .returning(|verification, _| {
            verification.holder = Some("did:web:peer".to_string());
            verification.status = VerificationStatus::Verified;
            Ok(Verified::unchecked(signed_vp()))
        });
    d.repos
        .recv_verification
        .expect_update()
        .withf(|v| v.status == VerificationStatus::Verified && v.holder.is_some())
        .times(1)
        .returning(Ok);
    d.repos
        .recv_grant
        .expect_get_by_id()
        .returning(|id| Ok(recv_grant("/admin", id)));
    d.gatekeeper
        .expect_finish_interaction()
        .withf(|_, result| result.is_ok())
        .returning(|_, _| Ok(InteractionFinishResponse::Success(None)));

    let response = d
        .core()
        .verify("state-1".to_string(), payload())
        .await
        .unwrap();

    assert!(matches!(response, InteractionFinishResponse::Success(_)));
}

/// Replaying `verify` on an already processed verification is rejected with `409 Conflict`
/// without re-invoking the cryptographic verifier or finishing the interaction twice.
#[tokio::test]
async fn replayed_non_pending_verification_is_rejected_with_conflict() {
    for done_status in [
        VerificationStatus::Verified,
        VerificationStatus::Failed,
        VerificationStatus::Refused,
    ] {
        let mut d = Doubles::default();
        d.repos
            .recv_verification
            .expect_get_by_state()
            .returning(move |_| {
                let mut v = recv_verification("g-1", Some("did:web:peer"));
                v.status = done_status.clone();
                Ok(v)
            });
        d.verifier.expect_verify_all().never();
        d.gatekeeper.expect_finish_interaction().never();

        let Err(err) = d.core().verify("state-1".to_string(), payload()).await else {
            panic!("non-pending verification must reject replay");
        };
        let conflict = err.downcast::<GrantConflict>();
        assert!(matches!(
            conflict,
            Some(GrantConflict::AlreadyAnswered { .. })
        ));
    }
}

/// A rejected presentation is still stored and the peer's interaction finishes with the failure.
#[tokio::test]
async fn rejected_presentation_finishes_the_interaction_with_failure() {
    let mut d = Doubles::default();
    opened(&mut d);
    d.verifier
        .expect_verify_all()
        .returning(|_, _| Err(Errors::unauthorized("expired credential")));
    d.repos
        .recv_verification
        .expect_update()
        .times(1)
        .returning(Ok);
    d.repos
        .recv_grant
        .expect_get_by_id()
        .returning(|id| Ok(recv_grant("/admin", id)));
    d.repos
        .recv_grant
        .expect_update()
        .withf(|grant| grant.status == GrantStatus::Finalized && grant.ended_at.is_some())
        .times(1)
        .returning(Ok);
    d.gatekeeper
        .expect_finish_interaction()
        .withf(|_, result| result.is_err())
        .returning(|_, _| {
            Ok(InteractionFinishResponse::Failure {
                redirect: None,
                reason: None,
            })
        });

    let response = d
        .core()
        .verify("state-1".to_string(), payload())
        .await
        .unwrap();

    assert!(matches!(
        response,
        InteractionFinishResponse::Failure { .. }
    ));
}

/// A wallet that cannot present (OID4VP error response, e.g. it lacks the credentials) fails
/// the verification without checking anything, and the grant finishes like a rejected one.
#[tokio::test]
async fn wallet_refusal_fails_the_verification_and_finishes_the_grant() {
    let mut d = Doubles::default();
    opened(&mut d);
    d.verifier.expect_verify_all().never();
    d.repos
        .recv_verification
        .expect_update()
        .withf(|v| v.status == VerificationStatus::Refused && v.ended_at.is_some())
        .times(1)
        .returning(Ok);
    d.repos
        .recv_grant
        .expect_get_by_id()
        .returning(|id| Ok(recv_grant("/admin", id)));
    d.repos
        .recv_grant
        .expect_update()
        .withf(|grant| grant.status == GrantStatus::Finalized && grant.ended_at.is_some())
        .times(1)
        .returning(Ok);
    d.gatekeeper
        .expect_finish_interaction()
        .withf(|_, result| result.is_err())
        .returning(|_, _| {
            Ok(InteractionFinishResponse::Failure {
                redirect: None,
                reason: None,
            })
        });

    let refusal = DirectPostPayload::Refusal {
        error: AuthorizationErrorCode::AccessDenied,
        error_description: Some("no credential matches the presentation definition".to_string()),
    };
    let response = d
        .core()
        .verify("state-1".to_string(), refusal)
        .await
        .unwrap();

    assert!(matches!(
        response,
        InteractionFinishResponse::Failure { .. }
    ));
}
