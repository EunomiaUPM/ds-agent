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

//! Request bodies and views shared by the routers, modules and services, and the token lifetimes.

pub mod gaia;
mod present_body;
mod reach_authority;
mod reach_provider;
mod requester_check;
mod resolved_presentation;
mod sent_grant_view;
mod token_lifetimes;

pub use present_body::PresentBody;
pub use reach_authority::ReachAuthority;
pub use reach_provider::ReachProvider;
pub use requester_check::RequesterCheck;
pub use resolved_presentation::ResolvedPresentation;
pub use sent_grant_view::SentGrantView;
pub use token_lifetimes::{
    EXPIRY_MARGIN_SECS, FINAL_TOKEN_TTL_SECS, MANAGING_TOKEN_TTL_SECS, PENDING_GRANT_TTL_SECS,
    SWEEP_INTERVAL_SECS,
};
