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

use std::fmt::{Display, Formatter};

use ymir_core::errors::{DomainError, ErrorClass, Errors, HttpContext};

/// Role of the peer whose GNAP grant endpoint answered with an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerRole {
    Provider,
    Authority,
}

/// A peer refused the grant or answered something unexpected.
#[derive(Debug)]
pub struct PeerError {
    pub role: PeerRole,
    pub ctx: HttpContext,
    pub reason: String,
}

impl Display for PeerError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.reason)
    }
}

impl std::error::Error for PeerError {}

impl DomainError for PeerError {
    fn class(&self) -> ErrorClass {
        ErrorClass::Upstream
    }
    fn code(&self) -> u16 {
        match self.role {
            PeerRole::Provider => 1300,
            PeerRole::Authority => 1500,
        }
    }
    fn message(&self) -> &'static str {
        match self.role {
            PeerRole::Provider => "Provider Error",
            PeerRole::Authority => "Authority Error",
        }
    }
    fn context(&self) -> Option<&HttpContext> {
        Some(&self.ctx)
    }
    fn context_mut(&mut self) -> Option<&mut HttpContext> {
        Some(&mut self.ctx)
    }
}

/// `Errors::provider_grant(...)` and `Errors::authority_grant(...)`, with this trait in scope.
pub trait PeerErrors {
    /// A [`PeerError`] from the provider's grant endpoint.
    fn provider_grant(reason: impl Into<String>) -> Errors;
    /// A [`PeerError`] from the authority's grant endpoint.
    fn authority_grant(reason: impl Into<String>) -> Errors;
}

impl PeerErrors for Errors {
    fn provider_grant(reason: impl Into<String>) -> Errors {
        Errors::domain(PeerError {
            role: PeerRole::Provider,
            ctx: Errors::build_ctx(None, "Provider Grant Endpoint", "POST"),
            reason: reason.into(),
        })
    }
    fn authority_grant(reason: impl Into<String>) -> Errors {
        Errors::domain(PeerError {
            role: PeerRole::Authority,
            ctx: Errors::build_ctx(None, "Authority Grant Endpoint", "POST"),
            reason: reason.into(),
        })
    }
}
