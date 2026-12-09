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

//! `LiveConfig` router and boot hydration (`saved_or`): root-only access, `AgentLive::validate`,
//! atomic hot-reload, and `409 Conflict` optimistic concurrency control.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use arc_swap::ArcSwap;
use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use axum::middleware::from_fn_with_state;
use chrono::Utc;
use common::config::live::AgentLive;
use common::test_utils::scopes::TestUsers;
use http_body_util::BodyExt;
use keystore::entities::commands::{EditParameterCommand, NewParameterCommand};
use keystore::entities::filters::PrefixFilter;
use keystore::entities::metadata::Metadata;
use keystore::entities::version::Version;
use keystore::{Entry, Key, LiveConfig, LiveConfigEdit, LiveConfigView, ParameterStore};
use serde_json::Value;
use tower::ServiceExt;
use ymir_config::live::Live;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::oauth::UserInfo;
use ymir_oauth::OauthHttpMiddleware;
use ymir_oauth::token_validator::{MockOauthTokenValidatorTrait, OauthTokenValidatorTrait};

#[derive(Default)]
pub(crate) struct MemoryParameterStore {
    rows: Mutex<HashMap<(String, String), (Value, Version)>>,
}

impl MemoryParameterStore {
    fn entry(user_id: &str, key: Key, value: Value, version: Version) -> Entry<Value> {
        let now = Utc::now();
        Entry {
            metadata: Metadata {
                user_id: user_id.to_string(),
                key,
                version,
                created_at: now,
                updated_at: now,
                created_by: user_id.to_string(),
                updated_by: user_id.to_string(),
                deleted_at: None,
                description: None,
            },
            value,
        }
    }
}

#[async_trait::async_trait]
impl ParameterStore<Value> for MemoryParameterStore {
    async fn create(
        &self,
        user: &UserInfo,
        cmd: &NewParameterCommand<Value>,
    ) -> Outcome<Entry<Value>> {
        let mut g = self.rows.lock().unwrap();
        let composite = (user.id().to_string(), cmd.key.as_str().to_string());
        if g.contains_key(&composite) {
            return Err(Errors::conflict("parameter already exists", None));
        }
        g.insert(composite, (cmd.value.clone(), Version::INITIAL));
        Ok(Self::entry(
            user.id(),
            cmd.key.clone(),
            cmd.value.clone(),
            Version::INITIAL,
        ))
    }

    async fn read(&self, user: &UserInfo, key: &Key) -> Outcome<Entry<Value>> {
        let g = self.rows.lock().unwrap();
        let (v, ver) = g
            .get(&(user.id().to_string(), key.as_str().to_string()))
            .cloned()
            .ok_or_else(|| Errors::missing_resource(key.as_str(), "not found", None))?;
        Ok(Self::entry(user.id(), key.clone(), v, ver))
    }

    async fn update(
        &self,
        user: &UserInfo,
        key: &Key,
        cmd: &EditParameterCommand<Value>,
        _actor: &str,
    ) -> Outcome<Version> {
        let mut g = self.rows.lock().unwrap();
        let slot = g
            .get_mut(&(user.id().to_string(), key.as_str().to_string()))
            .ok_or_else(|| Errors::missing_resource(key.as_str(), "not found", None))?;
        if slot.1 != cmd.expected_version {
            return Err(Errors::conflict("stale expectedVersion", None));
        }
        let next = slot.1.next();
        *slot = (cmd.value.clone(), next);
        Ok(next)
    }

    async fn delete(&self, user: &UserInfo, key: &Key) -> Outcome<()> {
        let mut g = self.rows.lock().unwrap();
        g.remove(&(user.id().to_string(), key.as_str().to_string()))
            .ok_or_else(|| Errors::missing_resource(key.as_str(), "not found", None))?;
        Ok(())
    }

    async fn list(&self, user: &UserInfo, filter: &PrefixFilter) -> Outcome<Vec<Entry<Value>>> {
        let prefix = filter.prefix.as_deref().unwrap_or("");
        let target = filter.user_id.as_deref().unwrap_or(user.id());
        let g = self.rows.lock().unwrap();
        Ok(g.iter()
            .filter(|((u, k), _)| u == target && k.starts_with(prefix))
            .map(|((u, k), (v, ver))| Self::entry(u, Key::new(k).unwrap(), v.clone(), *ver))
            .collect())
    }

    async fn batch(&self, user: &UserInfo, keys: &[Key]) -> Outcome<Vec<Entry<Value>>> {
        let g = self.rows.lock().unwrap();
        let mut out = Vec::new();
        for k in keys {
            if let Some((v, ver)) = g.get(&(user.id().to_string(), k.as_str().to_string())) {
                out.push(Self::entry(user.id(), k.clone(), v.clone(), *ver));
            }
        }
        Ok(out)
    }
}

fn sample_live(class_id: &str, retries: u32) -> AgentLive {
    AgentLive {
        vcs_requested: vec![],
        class_id: class_id.to_string(),
        legal_person: None,
        proxy_max_retries: retries,
    }
}

/// `GET /` and `PUT /` enforce root RBAC, validate `AgentLive`, hot-swap the live config, bump
/// versions, reject stale `expectedVersion` with `409 Conflict`, and recover via `saved_or`.
#[tokio::test]
async fn live_config_router_validates_hot_swaps_enforces_409_cas_and_recovers_at_boot() {
    let initial = sample_live("eunomia-agent", 2);
    let leaked_cell: &'static ArcSwap<AgentLive> =
        Box::leak(Box::new(ArcSwap::from_pointee(initial.clone())));
    let live_handle = Live::from_static(leaked_cell);
    let params: Arc<dyn ParameterStore<Value>> = Arc::new(MemoryParameterStore::default());

    let live_cfg = LiveConfig::new(live_handle, params.clone(), AgentLive::validate);
    let mut validator = MockOauthTokenValidatorTrait::new();
    validator
        .expect_user_header()
        .return_const(ymir_oauth::USER_TOKEN_HEADER.to_string());
    validator
        .expect_validate_token()
        .returning(|tok| match tok {
            Some("root-tok") => Ok(TestUsers::root()),
            Some("user-tok") => Ok(TestUsers::user("ana", "/admin/upm")),
            _ => Err(Errors::unauthorized("bad token", None)),
        });
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(validator);
    let router = live_cfg
        .router()
        .route_layer(from_fn_with_state(validator, OauthHttpMiddleware::run));

    // Non-root user is denied with 403 Forbidden.
    let non_root = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(AUTHORIZATION, "Bearer user-tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(non_root.status(), StatusCode::FORBIDDEN);

    // Initial GET returns file value with `version: None`.
    let get_init = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(AUTHORIZATION, "Bearer root-tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_init.status(), StatusCode::OK);
    let init_view: LiveConfigView<AgentLive> =
        serde_json::from_slice(&get_init.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(init_view.version, None);
    assert_eq!(init_view.value.proxy_max_retries, 2);

    // Invalid payload (empty `class_id`) is rejected with 400 Bad Request before persisting.
    let bad_edit = LiveConfigEdit {
        value: sample_live("   ", 5),
        expected_version: None,
    };
    let bad_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/")
                .header(AUTHORIZATION, "Bearer root-tok")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&bad_edit).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_res.status(), StatusCode::BAD_REQUEST);

    // First valid PUT (`expectedVersion: None`) saves version 1 and updates `live_handle` in place.
    let edit_v1 = LiveConfigEdit {
        value: sample_live("eunomia-prod", 5),
        expected_version: None,
    };
    let put_v1 = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/")
                .header(AUTHORIZATION, "Bearer root-tok")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&edit_v1).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(put_v1.status(), StatusCode::OK);
    let v1_view: LiveConfigView<AgentLive> =
        serde_json::from_slice(&put_v1.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(v1_view.version, Some(1));
    assert_eq!(live_handle.load().proxy_max_retries, 5);
    assert_eq!(live_handle.load().class_id, "eunomia-prod");

    // Stale PUT (`expectedVersion: None` when version 1 is saved) returns `409 Conflict`.
    let stale_res = router
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/")
                .header(AUTHORIZATION, "Bearer root-tok")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&edit_v1).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(stale_res.status(), StatusCode::CONFLICT);

    // Boot hydration (`LiveConfig::saved_or`) recovers the persisted config across restarts.
    let recovered = LiveConfig::saved_or(&*params, AgentLive::validate, initial).await;
    assert_eq!(recovered.class_id, "eunomia-prod");
    assert_eq!(recovered.proxy_max_retries, 5);
}
