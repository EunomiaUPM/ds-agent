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

//! What a peer sent, as a rule that knows no agent reads it.

use serde_json::Value;

/// A DSP message heard from a peer.
#[derive(Debug, Clone, PartialEq)]
pub struct DspMessage {
    /// The participant whose token carried it.
    pub peer: String,
    /// The body as the peer wrote it; null when the message has none.
    pub json: Value,
    /// The same with every name as its IRI, whatever aliases the peer chose: what decides reads
    /// this one.
    pub expanded: Value,
}
