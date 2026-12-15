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

//! The doors behind each `Access`: how each kind of entry turns a request into a `Caller`.

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use async_trait::async_trait;
use axum::body::{to_bytes, Body};
use axum::extract::{OriginalUri, Request};
use axum::http::request::Parts;
use axum::response::Response;
use serde_json::Value;
use tower::Service;
use urn::Urn;
use ymir_core::types::oauth::UserInfo;
use ymir_gnap::grant_request::access::AccessNeed;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;
use ymir_oauth::OauthHttpMiddleware;

use crate::access::caller::Caller;
use crate::access::failure::{DoorFailure, EntryKind};
use crate::facades::grants_facade::GrantsFacadeTrait;
use crate::facades::mates_facade::MatesFacadeTrait;

/// Doors 1 and 2 of one kind of entry: admits a request with its `Caller` inside, or fails.
#[async_trait]
pub trait DoorTrait: Send + Sync {
    fn entry(&self) -> EntryKind;

    async fn admit(&self, request: Request) -> Result<Request, DoorFailure>;

    /// Touches every response that went through this door.
    fn seal(&self, _response: &mut Response) {}
}

/// Checks the token of one transfer on the dataplane; the dataplane implements it.
#[mockall::automock]
#[async_trait]
pub trait TransferTokenVerifierTrait: Send + Sync {
    /// The transfer whose token the request carries; may leave what it loaded in `parts`.
    async fn verify(&self, parts: &mut Parts) -> Result<Urn, DoorFailure>;
}

/// The tower service of an `Access` layer: the door first, then the route.
#[derive(Clone)]
pub struct AccessService<S> {
    pub(crate) door: Arc<dyn DoorTrait>,
    pub(crate) inner: S,
}

impl<S> Service<Request> for AccessService<S>
where
    S: Service<Request, Response = Response, Error = Infallible> + Clone + Send + 'static,
    S::Future: Send + 'static,
{
    type Response = Response;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request) -> Self::Future {
        // The ready clone serves this call; a fresh one waits for the next.
        let fresh = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, fresh);
        let door = self.door.clone();
        Box::pin(async move {
            let mut response = match door.admit(request).await {
                Ok(request) => inner.call(request).await?,
                Err(failure) => {
                    tracing::debug!(entry = ?door.entry(), ?failure, "door turned a request away");
                    failure.respond(door.entry())
                }
            };
            door.seal(&mut response);
            Ok(response)
        })
    }
}

/// A peer over DSP: its GNAP token, the grant covering the endpoint, then its participant.
pub struct PeerDoor {
    pub(crate) grants: Arc<dyn GrantsFacadeTrait>,
    pub(crate) mates: Arc<dyn MatesFacadeTrait>,
    pub(crate) entry: EntryKind,
}

#[async_trait]
impl DoorTrait for PeerDoor {
    fn entry(&self) -> EntryKind {
        self.entry
    }

    async fn admit(&self, request: Request) -> Result<Request, DoorFailure> {
        let token = OauthHttpMiddleware::bearer(request.headers())
            .map(str::to_owned)
            .map_err(|e| DoorFailure::Identity(e.to_string()))?;
        let (mut request, need) = Self::need(request).await?;
        let verified = match need {
            Some(need) => self.grants.authorize(token, need).await,
            None => self.grants.verify_token(token).await,
        };
        let peer = verified.map_err(|e| DoorFailure::from_error(&e))?;
        let mate = self
            .mates
            .get_mate_by_id(&UserInfo::system(), peer.participant_id.clone())
            .await
            .inspect_err(|e| tracing::debug!(peer = %peer.participant_id, error = %e, "peer is not a known mate"))
            .ok();
        request.extensions_mut().insert(peer.clone());
        request.extensions_mut().insert(Caller::Peer { peer, mate });
        Ok(request)
    }
}

impl PeerDoor {
    /// What the endpoint gives access to, from its path (and the offer target of N1).
    async fn need(request: Request) -> Result<(Request, Option<AccessNeed>), DoorFailure> {
        let path = request
            .extensions()
            .get::<OriginalUri>()
            .map_or_else(|| request.uri().path(), |uri| uri.path())
            .to_string();
        if let Some((_, id)) = path.split_once("/catalog/datasets/") {
            return Ok((request, Some(AccessNeed::of_call(&path, Some(id), false))));
        }
        if path.ends_with("/catalog/request") || path.ends_with("/negotiations/offers") {
            return Ok((request, Some(AccessNeed::of_call(&path, None, false))));
        }
        if !path.ends_with("/negotiations/request") {
            return Ok((request, None));
        }
        let (parts, body) = request.into_parts();
        let bytes = to_bytes(body, OPENING_BODY_LIMIT)
            .await
            .map_err(|e| DoorFailure::Scope(format!("unreadable opening body: {e}")))?;
        let target = serde_json::from_slice::<Value>(&bytes)
            .ok()
            .and_then(|body| Self::extract_offer_target(&body));
        let need = target.map(|target| AccessNeed::of_call(&path, Some(&target), false));
        Ok((Request::from_parts(parts, Body::from(bytes)), need))
    }

    /// Reads the requested offer target across unprefixed, compact (`dspace:`/`odrl:`), and `@id` forms.
    pub(crate) fn extract_offer_target(body: &Value) -> Option<String> {
        let offer = body
            .get("offer")
            .or_else(|| body.get("dspace:offer"))
            .or_else(|| body.get("https://w3id.org/dspace/2025/1/offer"))?;
        let target = offer
            .get("target")
            .or_else(|| offer.get("odrl:target"))
            .or_else(|| offer.get("http://www.w3.org/ns/odrl/2/target"))?;
        target
            .as_str()
            .or_else(|| target.get("@id").and_then(Value::as_str))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }
}

const OPENING_BODY_LIMIT: usize = 1024 * 1024;

/// A local user over the management APIs: its OAuth token, as the validator reads it.
pub struct ManagementDoor {
    pub(crate) validator: Arc<dyn OauthTokenValidatorTrait>,
}

#[async_trait]
impl DoorTrait for ManagementDoor {
    fn entry(&self) -> EntryKind {
        EntryKind::Management
    }

    async fn admit(&self, mut request: Request) -> Result<Request, DoorFailure> {
        let token = OauthHttpMiddleware::extract_token_from(&request, self.validator.user_header());
        let user = self
            .validator
            .validate_token(token.as_deref())
            .await
            .map_err(|e| DoorFailure::Identity(e.to_string()))?;
        request.extensions_mut().insert(user.clone());
        request.extensions_mut().insert(Caller::User(user));
        Ok(request)
    }

    fn seal(&self, response: &mut Response) {
        OauthHttpMiddleware::apply_security_headers(response);
    }
}

/// Whoever holds a transfer's token, on the dataplane.
pub struct TransferTokenDoor {
    pub(crate) verifier: Arc<dyn TransferTokenVerifierTrait>,
}

#[async_trait]
impl DoorTrait for TransferTokenDoor {
    fn entry(&self) -> EntryKind {
        EntryKind::DataPlane
    }

    async fn admit(&self, request: Request) -> Result<Request, DoorFailure> {
        let (mut parts, body) = request.into_parts();
        let transfer_id = self.verifier.verify(&mut parts).await?;
        parts.extensions.insert(Caller::Transfer { transfer_id });
        Ok(Request::from_parts(parts, body))
    }
}

/// Anyone: both doors are open on purpose, and the caller is anonymous.
pub struct PublicDoor;

#[async_trait]
impl DoorTrait for PublicDoor {
    fn entry(&self) -> EntryKind {
        EntryKind::Public
    }

    async fn admit(&self, mut request: Request) -> Result<Request, DoorFailure> {
        request.extensions_mut().insert(Caller::Anonymous);
        Ok(request)
    }
}
