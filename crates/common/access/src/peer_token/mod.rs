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

//! Calling a peer with the user's token: getting it (waiting while its grant is pending), sending
//! with it and refreshing it once when the peer answers 401. The same for every grants facade.

use std::future::Future;
use std::time::Duration;

use async_trait::async_trait;
use axum::http::{HeaderMap, StatusCode};
use tokio::time::Instant;
use ymir_core::errors::{Errors, Outcome, PetitionFailure};
use ymir_core::types::access::UserInfo;
use ymir_core::utils::bearer_headers;
use ymir_gnap::grant_request::access::AccessNeed;

use auth_api::{GrantsFacadeTrait, PeerToken};

/// How long a pending grant is waited for.
const PEER_TOKEN_WAIT: Duration = Duration::from_secs(20);
/// How often a pending grant is asked again.
const PEER_TOKEN_POLL: Duration = Duration::from_secs(1);

/// What every grants facade can do on top of its own methods, local or remote:
/// `grants.send_with_peer_token(...)` with this trait in scope.
#[async_trait]
pub trait GrantsFacadeExt: GrantsFacadeTrait {
    /// The token `user` presents to `participant_id`, waiting up to 20 seconds while its grant is
    /// pending; `None` if it is still pending then, and a forbidden error if the peer refuses it.
    async fn obtain_peer_token(
        &self,
        user: &UserInfo,
        participant_id: &str,
        need: &AccessNeed,
        requested: bool,
    ) -> Outcome<Option<String>> {
        let first = self
            .peer_token(user, participant_id.to_string(), need.clone(), requested)
            .await?;
        wait_peer_token(self, user, participant_id, need, first).await
    }

    /// Sends with the token towards `participant_id` (without one if it cannot be had) and, if the
    /// peer answers 401, once more with a refreshed one. If the peer refuses the access, nothing is
    /// sent: the error is its refusal.
    async fn send_with_peer_token<T, F, Fut>(
        &self,
        user: &UserInfo,
        participant_id: &str,
        need: &AccessNeed,
        requested: bool,
        mut send: F,
    ) -> Outcome<T>
    where
        T: Send,
        F: FnMut(Option<HeaderMap>) -> Fut + Send,
        Fut: Future<Output = Outcome<T>> + Send,
    {
        let token = match self
            .obtain_peer_token(user, participant_id, need, requested)
            .await
        {
            Ok(token) => token,
            Err(e) if is_refusal(&e) => return Err(e),
            Err(e) => {
                tracing::warn!("No token towards {participant_id}, sending without one: {e}");
                None
            }
        };
        let headers = token.as_deref().map(bearer_headers).transpose()?;
        let result = send(headers).await;
        if !matches!(&result, Err(e) if is_unauthorized(e)) {
            return result;
        }

        let refreshed = match self
            .refresh_peer_token(user, participant_id.to_string(), need.clone(), requested)
            .await
        {
            Ok(first) => wait_peer_token(self, user, participant_id, need, first).await,
            Err(e) => Err(e),
        };
        match refreshed {
            Ok(Some(token)) => send(Some(bearer_headers(&token)?)).await,
            Ok(None) => result,
            Err(e) if is_refusal(&e) => Err(e),
            Err(e) => {
                tracing::warn!("Could not refresh the token towards {participant_id}: {e}");
                result
            }
        }
    }

    /// Sends a read with the token `user` already holds: reading never widens a grant, so without
    /// one that covers `need` it fails.
    async fn read_with_peer_token<T, F, Fut>(
        &self,
        user: &UserInfo,
        participant_id: &str,
        need: &AccessNeed,
        send: F,
    ) -> Outcome<T>
    where
        T: Send,
        F: FnOnce(Option<HeaderMap>) -> Fut + Send,
        Fut: Future<Output = Outcome<T>> + Send,
    {
        let token = self
            .held_peer_token(user, participant_id.to_string(), need.clone())
            .await?;
        let Some(token) = token else {
            return Err(Errors::forbidden(format!(
                "no access to this at {participant_id}"
            )));
        };
        send(Some(bearer_headers(&token)?)).await
    }
}

impl<G: GrantsFacadeTrait + ?Sized> GrantsFacadeExt for G {}

/// Follows a pending grant every [`PEER_TOKEN_POLL`], up to [`PEER_TOKEN_WAIT`].
async fn wait_peer_token<G: GrantsFacadeTrait + ?Sized>(
    grants: &G,
    user: &UserInfo,
    participant_id: &str,
    need: &AccessNeed,
    first: PeerToken,
) -> Outcome<Option<String>> {
    let deadline = Instant::now() + PEER_TOKEN_WAIT;
    let mut state = first;
    loop {
        match state {
            PeerToken::Ready(token) => return Ok(Some(token)),
            PeerToken::Pending if Instant::now() + PEER_TOKEN_POLL <= deadline => {
                tokio::time::sleep(PEER_TOKEN_POLL).await;
                state = grants
                    .pending_peer_token(user, participant_id.to_string(), need.clone())
                    .await?;
            }
            PeerToken::Pending => return Ok(None),
        }
    }
}

/// Whether the peer refused the access, unlike a token that could not be asked for.
fn is_refusal(error: &Errors) -> bool {
    matches!(error, Errors::ForbiddenError { .. })
}

fn is_unauthorized(error: &Errors) -> bool {
    matches!(
        error,
        Errors::PetitionError {
            failure: PetitionFailure::HttpStatus(StatusCode::UNAUTHORIZED),
            ..
        }
    )
}

#[cfg(test)]
mod tests;
