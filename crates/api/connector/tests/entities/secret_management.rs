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

//! Where a secret may come from.

use connector_api::SecretString;
use serde_json::json;

/// Host environment variable secret source is forbidden to prevent host env exfiltration.
#[test]
fn env_var_secret_source_is_rejected_at_deserialization() {
    let res = serde_json::from_value::<SecretString>(json!({
        "type": "ENV_VAR",
        "content": "VAULT_TOKEN"
    }));
    assert!(res.is_err());
}
