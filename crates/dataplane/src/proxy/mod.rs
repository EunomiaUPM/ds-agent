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

//! Data plane proxy adapters between external callers and configured egress targets.

pub mod audit;
pub mod gate;
pub mod http;
pub mod snapshot;
pub mod tracker;
pub mod usage;

pub use audit::{ProxyAuditSender, ProxyAuditWorker};
pub use gate::{
    Admission, DataAccessGate, GatedAgreement, MockTransferAgreementsTrait,
    TransferAgreementsTrait, UseReservation,
};
pub use http::dns::{DnsSafetyError, HostDnsLookup, SsrfSafeDnsResolver, SystemDnsLookup};
pub use http::http::HttpDataProxy;
pub use snapshot::UsageSnapshotWorker;
pub use tracker::{DeliveryTracker, ReserveOutcome};
pub use usage::UsageCounter;
