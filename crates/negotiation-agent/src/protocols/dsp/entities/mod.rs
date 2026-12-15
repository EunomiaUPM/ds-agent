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

//! Messages, states, roles and the stages of a DSP negotiation message.

pub mod ack;
pub mod context_common;
pub mod context_dsp;
pub mod context_rpc;
pub mod message_types;
pub mod negotiation_error;
pub mod offer_terms;
pub mod process;
pub mod protocol_fields;
pub mod rdf_extractor_dsp;
pub mod rdf_extractor_rpc;
pub mod role;
pub mod state;
pub mod state_change;
pub mod tck;
