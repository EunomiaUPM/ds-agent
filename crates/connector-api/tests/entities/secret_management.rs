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

//! SecretString serialization and resolution rules: Plain and Base64 work, ENV_VAR is rejected.

use connector_api::entities::common::secret_management::SecretString;
use serde_json::json;

/// Plain and Base64 secret sources deserialize and resolve to plaintext.
#[tokio::test]
async fn plain_and_base64_secrets_resolve() {
    let plain: SecretString = serde_json::from_value(json!({
        "type": "PLAIN",
        "content": "{{__RUNTIME_SECRET_{/backend/token}__}}"
    }))
    .unwrap();
    assert_eq!(
        plain.resolve().await.unwrap(),
        "{{__RUNTIME_SECRET_{/backend/token}__}}"
    );

    let b64: SecretString = serde_json::from_value(json!({
        "type": "BASE64",
        "content": "c2VjcmV0LXZhbHVl"
    }))
    .unwrap();
    assert_eq!(b64.resolve().await.unwrap(), "secret-value");
}

/// Host environment variable secret source is forbidden to prevent host env exfiltration.
#[test]
fn env_var_secret_source_is_rejected_at_deserialization() {
    let res = serde_json::from_value::<SecretString>(json!({
        "type": "ENV_VAR",
        "content": "VAULT_TOKEN"
    }));
    assert!(res.is_err());
}
