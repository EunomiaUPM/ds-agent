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

//! What the agreements offer to other agents: the agreement a transfer runs under, its states and
//! the notice every replica hears when one ends. The agreements are in `agreement_agent`.

mod facade;
mod notices;
#[cfg(feature = "remote")]
mod remote;
mod views;

pub use facade::{AgreementFacadeTrait, MockAgreementFacadeTrait};
pub use notices::{
    AgreementChange, AgreementChanges, AgreementNoticesTrait, MockAgreementNoticesTrait,
    NoAgreementNotices,
};
#[cfg(feature = "redis")]
pub use notices::{AgreementNotices, RedisAgreementNotices};
#[cfg(feature = "remote")]
pub use remote::AgreementRemoteFacade;
pub use views::{AgreementState, HeldAgreement, StoredAgreement};
