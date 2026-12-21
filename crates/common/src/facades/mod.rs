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

//! Ports to the auth agent that every other agent consumes, with their HTTP adapters, and the
//! contracts the catalog and agreement agents publish.
//!
//! Catalog, negotiation and transfer need two things from the SSI auth agent: the participants a
//! user sees ([`ParticipantsFacadeTrait`]) and the GNAP tokens with the peers ([`GrantsFacadeTrait`]):
//! checking the one a peer presents on the DSP endpoints, and getting the one a user presents
//! when calling a peer. [`AuthPorts`] bundles them, with the registry of published datasets; all of
//! it is in [`auth`]. The remote adapters live here and call the
//! auth agent over HTTP; the in-process adapters live in the `auth` crate, which `common` cannot
//! depend on. The composition root picks one or the other.
//!
//! [`ParticipantsFacadeTrait`]: auth::participants::ParticipantsFacadeTrait
//! [`GrantsFacadeTrait`]: auth::grants::GrantsFacadeTrait
//! [`AuthPorts`]: auth::AuthPorts
//!
//! ## 1. Choosing the adapters
//!
//! Each agent's `setup::ports` carries an `AuthPorts`. A standalone agent builds the remote one
//! from the auth agent's address; the monolith passes the auth module's local ports.
//!
//! ```rust,ignore
//! use common::facades::auth::AuthPorts;
//!
//! impl CatalogPorts {
//!     pub fn remote(auth_address: &ApiAddress, root: &RootContext) -> Self {
//!         Self { auth: AuthPorts::remote(auth_address, root.vault.clone()) }
//!     }
//!
//!     pub fn local(auth: AuthPorts) -> Self {
//!         Self { auth }
//!     }
//! }
//!
//! // In the monolith:
//! let catalog_ports = CatalogPorts::local(auth.local_ports());
//! ```
//!
//! ## 2. Authenticating a peer on a DSP endpoint
//!
//! ```rust,ignore
//! // What `crate::access::Access::peer`, the door of every DSP plane, does:
//! match state.grants.verify_token(token).await {
//!     Ok(peer) => {
//!         request.extensions_mut().insert(peer);
//!         Ok(next.run(request).await)
//!     }
//!     Err(_) => Err(StatusCode::NOT_FOUND),
//! }
//! ```
//!
//! The returned [`VerifiedPeer`] says who the peer is and which role handles what it opens.
//!
//! [`VerifiedPeer`]: auth::grants::VerifiedPeer
//!
//! ## 3. Calling a peer
//!
//! ```rust,ignore
//! let headers = match ports.grants.peer_token(&user, peer_id).await? {
//!     Some(token) => Some(bearer_headers(&token)?),
//!     None => None,
//! };
//! ```
//!
//! ## 4. Reading participants
//!
//! ```rust,ignore
//! let me = ports.participants.myself().await?;
//! let peer = ports.participants.get_by_id(&user, participant_id).await?;
//! ```
//!
//! The traits have `mockall` mocks (`MockParticipantsFacadeTrait`, `MockGrantsFacadeTrait`,
//! `MockRegistryFacadeTrait`) for tests.
//!
//! ## 5. Reading another agent's resources
//!
//! The catalog and agreement agents publish what others read from them as a contract here:
//! the trait, the records that cross ([`catalog::CatalogDataset`], [`agreement::StoredAgreement`]
//! and friends) and the remote adapter over their API. The owning agent ships the in-process
//! adapter over its services; consumers never depend on the owning agent.
//!
//! ```rust,ignore
//! use common::facades::catalog::{remote::CatalogRemoteFacade, CatalogFacadeTrait};
//! use common::facades::agreement::remote::AgreementRemoteFacade;
//!
//! // Standalone transfer agent, with the deployment's service token:
//! let vault = root.vault.clone();
//! let catalog: Arc<dyn CatalogFacadeTrait> = Arc::new(CatalogRemoteFacade::new(&catalog_address, vault.clone()));
//! let agreements = Arc::new(AgreementRemoteFacade::new(&contracts_address, vault));
//!
//! // Monolith: the owners' local adapters.
//! let catalog = catalog_module.catalog_facade();
//! let held = agreements.get_agreement(&agreement_id).await?; // a HeldAgreement
//! ```

pub mod agreement;
pub mod auth;
pub mod catalog;
mod service_headers;

pub use service_headers::service_headers;
