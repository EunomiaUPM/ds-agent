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

use crate::config::services::TransferConfig;
use crate::config::types::cache::CacheConfig;
use crate::config::types::traits::CacheConfigTrait;
use crate::config::ApplicationConfig;
use ymir_config::traits::{CommonConfigTrait, ConfigLoader};

const DEV_PROVIDER: &str = "../../static/environment/config/dev/dev.provider.yaml";

/// The dev provider file carries every section the monolith composes.
#[test]
fn dev_config_passes_monolith_validation() {
    let config = <ApplicationConfig as ConfigLoader>::load(DEV_PROVIDER).unwrap();

    assert!(config.transfer().is_ok());
    assert!(config.gateway().is_ok());
}

/// The dev agents browse the local Federated Catalog; its API key never reaches the serialized
/// config (logs, API).
#[test]
fn dev_catalog_names_the_federated_catalog_without_leaking_its_key() {
    let config = <ApplicationConfig as ConfigLoader>::load(DEV_PROVIDER).unwrap();
    let catalog = config.catalog().unwrap();

    let fc = catalog
        .federated_catalog()
        .expect("dev names a federated catalog");

    assert_eq!(
        fc.catalogs_request_url(),
        "http://127.0.0.1:8181/api/management/v4/catalogs/request"
    );
    assert_eq!(fc.api_key.expose(), "change-me-management-key");
    assert!(!serde_json::to_string(catalog)
        .unwrap()
        .contains("change-me-management-key"));
}

/// A config without agent sections is rejected at load, naming every missing section.
#[test]
fn missing_sections_are_reported_together() {
    let full = ApplicationConfig::load(DEV_PROVIDER).unwrap();
    let bare = ApplicationConfig::new(full.common().clone());

    let err = bare.validate_monolith().unwrap_err().reason().to_string();

    for section in ["ssi_auth", "transfer", "contracts", "catalog", "gateway"] {
        assert!(err.contains(section), "{section} missing from: {err}");
    }
    assert!(bare.transfer().is_err());
}

/// An agent file holding only its own section loads through the local fallback.
#[test]
fn agent_file_without_other_sections_falls_back_to_local_load() {
    let transfer = ApplicationConfig::load(DEV_PROVIDER)
        .unwrap()
        .transfer()
        .unwrap()
        .clone();
    let path = std::env::temp_dir().join(format!("transfer-only-{}.yaml", std::process::id()));
    std::fs::write(&path, serde_norway::to_string(&transfer).unwrap()).unwrap();

    let loaded = TransferConfig::load(path.to_str().unwrap());
    std::fs::remove_file(&path).ok();

    assert!(loaded.is_ok());
}

/// Redis credentials go into the URL but never into the serialized config (logs, API).
#[test]
fn cache_password_reaches_the_url_but_not_the_serialized_config() {
    let cache: CacheConfig = serde_json::from_value(serde_json::json!({
        "cache_type": "Redis", "url": "localhost", "port": "6379", "user": "", "password": "s3cr3t"
    }))
    .unwrap();

    assert_eq!(
        cache.get_full_cache_url().unwrap(),
        "redis://:s3cr3t@localhost:6379"
    );
    assert!(!serde_json::to_string(&cache).unwrap().contains("s3cr3t"));
}

/// A cache without URL is a config error, not a panic.
#[test]
fn noop_cache_has_no_url() {
    assert!(CacheConfig::default().get_full_cache_url().is_err());
}

/// Mini and sanitized prod configurations validate as full monolith configs when required env vars are supplied.
#[test]
fn mini_and_prod_configs_pass_monolith_validation_and_require_prod_secrets() {
    use crate::config::services::traits::{GatewayConfigTrait, TransferConfigTrait};
    use ymir_config::traits::ConnectionConfigTrait;

    for mini_path in [
        "../../static/environment/config/core.provider.mini.yaml",
        "../../static/environment/config/core.consumer.mini.yaml",
    ] {
        let cfg = <ApplicationConfig as ConfigLoader>::load(mini_path).expect(mini_path);
        assert!(cfg.validate_monolith().is_ok());
    }

    for prod_path in [
        "../../static/environment/config/prod/core.provider.yaml",
        "../../static/environment/config/prod/core.consumer.yaml",
    ] {
        let raw = ymir_core::utils::read(prod_path).expect(prod_path);
        // Fails closed when required production secrets/hosts are absent.
        let missing = ApplicationConfig::from_yaml_with_env(&raw, |_| None);
        assert!(missing.is_err(), "{prod_path} must reject missing env vars");

        let cfg = ApplicationConfig::from_yaml_with_env(&raw, |key| match key {
            "EUNOMIA_PUBLIC_HOST" => Some("agent.dataspace.example.org".to_string()),
            "REDIS_PASSWORD" => Some("strong-prod-redis-secret".to_string()),
            "OIDC_ISSUER_URL" => Some("https://idp.dataspace.example.org/realms/main".to_string()),
            _ => None,
        })
        .expect(prod_path);
        cfg.validate_monolith().expect(prod_path);
        assert!(cfg.connection().is_prod());
        assert!(cfg.connection().is_vault_real());
        assert!(cfg.gateway().unwrap().is_production());
        assert!(!cfg.transfer().unwrap().proxy_allow_private_egress());
    }
}
