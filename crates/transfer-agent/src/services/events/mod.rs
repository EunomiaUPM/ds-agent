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

//! The events of the agent, in the transaction of what they tell:
//!
//! - `transfers:requested` when a process is created, and `transfers:<state>` when it changes.
//! - `transfers:terminated` when a process is deleted.
//! - One per DSP message stored or deleted, with the payload of `common_dsp`.

pub mod service;

pub use service::AgentEvents;

/// What was done to a transfer process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferAction {
    Create,
    Edit,
}
