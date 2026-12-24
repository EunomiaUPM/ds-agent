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

//! The agents a catalog reaches when it runs apart.

use catalog_agent::config::CatalogPeers;
use serde_json::json;

/// Peers written before the transfer agent was asked are still valid.
#[test]
fn the_transfer_peer_is_optional() {
    let agent =
        json!({ "http": { "protocol": "http", "host": "agent", "port": 1200 }, "version": "v1" });
    let mut peers = json!({ "auth": agent, "contracts": agent });
    let without: CatalogPeers = serde_json::from_value(peers.clone()).unwrap();
    assert!(without.transfer.is_none());

    peers["transfer"] = agent;
    let with: CatalogPeers = serde_json::from_value(peers).unwrap();
    assert!(with.transfer.is_some());
}
