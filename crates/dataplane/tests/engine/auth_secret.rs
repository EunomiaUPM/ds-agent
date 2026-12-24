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

//! How the secrets of a connector are read.

use connector_api::SecretString;
use dataplane::engine::dataplane_drivers::authentication::SecretValue;
use serde_json::json;

/// Plain and Base64 secret sources deserialize and resolve to plaintext.
#[test]
fn plain_and_base64_secrets_resolve() {
    let plain: SecretString = serde_json::from_value(json!({
        "type": "PLAIN",
        "content": "{{__RUNTIME_SECRET_{/backend/token}__}}"
    }))
    .unwrap();
    assert_eq!(
        plain.resolve().unwrap(),
        "{{__RUNTIME_SECRET_{/backend/token}__}}"
    );

    let b64: SecretString = serde_json::from_value(json!({
        "type": "BASE64",
        "content": "c2VjcmV0LXZhbHVl"
    }))
    .unwrap();
    assert_eq!(b64.resolve().unwrap(), "secret-value");
}
