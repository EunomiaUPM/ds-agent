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

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use crate::entities::parameters::jq::run_jq;
use crate::entities::parameters::keystore_lookup::KeystoreLookup;
use crate::entities::parameters::{
    template_runtime_json_regex, template_runtime_parameter_regex, template_runtime_secret_regex,
    TemplateMapString, TemplateVecString,
};
use crate::entities::resource::{HttpSpec, KafkaSpec, ProtocolSpec};
use crate::ConnectorInstanceDto;
use regex::Regex;
use ymir_core::errors::{Errors, Outcome};

/// Contextual position of a string field during runtime placeholder resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldContext {
    Generic,
    UrlTemplate,
    BodyTemplate,
}

/// Fills an instance's runtime placeholders from the request, the keystore and the ingress URL.
pub struct RuntimeParametersResolver<'a> {
    connector_instance: &'a ConnectorInstanceDto,
    runtime_params: &'a serde_json::Value,
    ingress_url: Option<String>,
    keystore: Option<Arc<dyn KeystoreLookup>>,
    /// User whose keystore resolves the placeholders; set together with `keystore`.
    keystore_user: String,
}

impl RuntimeParametersResolver<'_> {
    /// Returns every unresolved `{{__RUNTIME_*__}}` placeholder in `spec` as `(field, placeholder)`.
    pub fn find_unresolved_in_protocol_spec(spec: &ProtocolSpec) -> Vec<(String, String)> {
        match spec {
            ProtocolSpec::Http(http) => Self::find_unresolved_in_http_spec(http),
            ProtocolSpec::Kafka(kafka) => Self::find_unresolved_in_kafka_spec(kafka),
        }
    }

    /// Returns every unresolved `{{__RUNTIME_*__}}` placeholder in an `HttpSpec`.
    pub fn find_unresolved_in_http_spec(spec: &HttpSpec) -> Vec<(String, String)> {
        let mut unresolved = Vec::new();
        Self::collect_unresolved("urlTemplate", &spec.url_template, &mut unresolved);
        match &spec.method {
            TemplateVecString::Template(raw) => {
                Self::collect_unresolved("method", raw, &mut unresolved);
            }
            TemplateVecString::Value(items) => {
                for (idx, item) in items.iter().enumerate() {
                    Self::collect_unresolved(&format!("method[{idx}]"), item, &mut unresolved);
                }
            }
        }
        if let Some(headers) = &spec.headers {
            match headers {
                TemplateMapString::Template(raw) => {
                    Self::collect_unresolved("headers", raw, &mut unresolved);
                }
                TemplateMapString::Value(map) => {
                    let mut keys: Vec<&String> = map.keys().collect();
                    keys.sort();
                    for key in keys {
                        Self::collect_unresolved("headers", key, &mut unresolved);
                        if let Some(val) = map.get(key) {
                            Self::collect_unresolved(
                                &format!("headers.{key}"),
                                val,
                                &mut unresolved,
                            );
                        }
                    }
                }
            }
        }
        if let Some(body) = &spec.body_template {
            Self::collect_unresolved("bodyTemplate", body, &mut unresolved);
        }
        unresolved
    }

    /// Returns every unresolved `{{__RUNTIME_*__}}` placeholder in a `KafkaSpec`.
    pub fn find_unresolved_in_kafka_spec(spec: &KafkaSpec) -> Vec<(String, String)> {
        let mut unresolved = Vec::new();
        match &spec.brokers {
            TemplateVecString::Template(raw) => {
                Self::collect_unresolved("brokers", raw, &mut unresolved);
            }
            TemplateVecString::Value(items) => {
                for (idx, item) in items.iter().enumerate() {
                    Self::collect_unresolved(&format!("brokers[{idx}]"), item, &mut unresolved);
                }
            }
        }
        Self::collect_unresolved("topic", &spec.topic, &mut unresolved);
        if let Some(group_id) = &spec.group_id {
            Self::collect_unresolved("groupId", group_id, &mut unresolved);
        }
        if let Some(props) = &spec.client_properties {
            match props {
                TemplateMapString::Template(raw) => {
                    Self::collect_unresolved("clientProperties", raw, &mut unresolved);
                }
                TemplateMapString::Value(map) => {
                    let mut keys: Vec<&String> = map.keys().collect();
                    keys.sort();
                    for key in keys {
                        Self::collect_unresolved("clientProperties", key, &mut unresolved);
                        if let Some(val) = map.get(key) {
                            Self::collect_unresolved(
                                &format!("clientProperties.{key}"),
                                val,
                                &mut unresolved,
                            );
                        }
                    }
                }
            }
        }
        unresolved
    }

    /// Extracts all unresolved `{{__RUNTIME_*__}}` placeholders from a string in source order.
    pub fn find_unresolved_in_str(text: &str) -> Vec<String> {
        Self::unresolved_runtime_regex()
            .find_iter(text)
            .map(|m| m.as_str().to_string())
            .collect()
    }

    fn collect_unresolved(field: &str, text: &str, out: &mut Vec<(String, String)>) {
        for placeholder in Self::find_unresolved_in_str(text) {
            out.push((field.to_string(), placeholder));
        }
    }

    fn runtime_ingress_regex() -> &'static Regex {
        static REGEX: OnceLock<Regex> = OnceLock::new();
        REGEX.get_or_init(|| {
            Regex::new(r"\{\{\s*__RUNTIME_INGRESS__\s*\}\}").expect("Invalid RUNTIME_INGRESS regex")
        })
    }

    fn unresolved_runtime_regex() -> &'static Regex {
        static REGEX: OnceLock<Regex> = OnceLock::new();
        REGEX.get_or_init(|| {
            Regex::new(
                r"\{\{\s*__(?:RUNTIME_INGRESS|RUNTIME_JSON_\{.*?\}|RUNTIME_PARAMETER_\{[^}]*\}|RUNTIME_SECRET_\{[^}]*\})__\s*\}\}",
            )
            .expect("Invalid unresolved runtime placeholder regex")
        })
    }
}

impl<'a> RuntimeParametersResolver<'a> {
    /// `runtime_params` holds the values sent with the transfer.
    pub fn new(
        connector_instance: &'a ConnectorInstanceDto,
        runtime_params: &'a serde_json::Value,
    ) -> Self {
        Self {
            connector_instance,
            runtime_params,
            ingress_url: None,
            keystore: None,
            keystore_user: String::new(),
        }
    }

    /// Value for `{{__RUNTIME_INGRESS__}}`; leaves the placeholder unchanged when unset.
    pub fn with_ingress(mut self, url: Option<impl Into<String>>) -> Self {
        self.ingress_url = url.map(Into::into);
        self
    }

    /// Resolves keystore placeholders against `user_id`'s parameters and secrets (the keystore
    /// is per user: the instance owner's).
    pub fn with_keystore(mut self, lookup: Arc<dyn KeystoreLookup>, user_id: &str) -> Self {
        self.keystore = Some(lookup);
        self.keystore_user = user_id.to_string();
        self
    }

    /// Copy of the instance with every placeholder it can resolve filled in.
    pub async fn resolve(&self) -> Outcome<ConnectorInstanceDto> {
        // Serialize once; reuse for keystore regex scan and for in-place mutation.
        let mut value = serde_json::to_value(self.connector_instance).map_err(|e| {
            Errors::crazy(format!("Failed to serialize connector instance: {e}"), None)
        })?;
        let json = value.to_string();

        let (param_cache, secret_cache) = tokio::join!(
            self.fetch_keystore(template_runtime_parameter_regex(), &json, true),
            self.fetch_keystore(template_runtime_secret_regex(), &json, false)
        );

        self.resolve_value(
            &mut value,
            FieldContext::Generic,
            &param_cache,
            &secret_cache,
        )?;
        serde_json::from_value(value).map_err(|e| {
            Errors::crazy(
                format!("Failed to deserialize resolved connector instance: {e}"),
                None,
            )
        })
    }

    async fn fetch_keystore(
        &self,
        re: &Regex,
        json: &str,
        is_param: bool,
    ) -> HashMap<String, serde_json::Value> {
        let Some(ks) = &self.keystore else {
            return HashMap::new();
        };
        let keys: HashSet<String> = re
            .captures_iter(json)
            .map(|cap| cap[1].to_string())
            .collect();
        let fetches: Vec<_> = keys
            .into_iter()
            .map(|key| {
                let ks = ks.clone();
                let user = self.keystore_user.clone();
                async move {
                    let val = if is_param {
                        ks.get_parameter(&user, &key).await
                    } else {
                        ks.get_secret(&user, &key).await
                    };
                    (key, val)
                }
            })
            .collect();
        futures_util::future::join_all(fetches)
            .await
            .into_iter()
            .filter_map(|(k, v)| v.map(|val| (k, val)))
            .collect()
    }

    fn resolve_value(
        &self,
        value: &mut serde_json::Value,
        ctx: FieldContext,
        params: &HashMap<String, serde_json::Value>,
        secrets: &HashMap<String, serde_json::Value>,
    ) -> Outcome<()> {
        match value {
            serde_json::Value::String(s) => {
                if let Some(resolved) = self.resolve_string(s, ctx, params, secrets)? {
                    *value = resolved;
                }
            }
            serde_json::Value::Object(map) => {
                for (key, v) in map.iter_mut() {
                    let child_ctx = match key.as_str() {
                        "urlTemplate" => FieldContext::UrlTemplate,
                        "bodyTemplate" => FieldContext::BodyTemplate,
                        _ => FieldContext::Generic,
                    };
                    self.resolve_value(v, child_ctx, params, secrets)?;
                }
            }
            serde_json::Value::Array(arr) => {
                for v in arr.iter_mut() {
                    self.resolve_value(v, FieldContext::Generic, params, secrets)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn resolve_string(
        &self,
        raw: &str,
        ctx: FieldContext,
        params: &HashMap<String, serde_json::Value>,
        secrets: &HashMap<String, serde_json::Value>,
    ) -> Outcome<Option<serde_json::Value>> {
        let mut work = raw.to_string();
        let mut changed = false;

        // Step 1: INGRESS substitution (only when an ingress URL is attached).
        let ingress_re = Self::runtime_ingress_regex();
        if ingress_re.is_match(&work) {
            if let Some(ingress) = self.ingress_url.as_deref() {
                work = ingress_re
                    .replace_all(&work, regex::NoExpand(ingress))
                    .into_owned();
                changed = true;
            }
        }

        // Step 2: PARAMETER — exact match preserves JSON type.
        if let Some(val) =
            Self::try_keystore_exact(&work, template_runtime_parameter_regex(), params)
        {
            return Ok(Some(val));
        }
        changed |= Self::apply_keystore_interpolation(
            &mut work,
            template_runtime_parameter_regex(),
            params,
        );

        // Step 3: SECRET — same pattern.
        if let Some(val) = Self::try_keystore_exact(&work, template_runtime_secret_regex(), secrets)
        {
            return Ok(Some(val));
        }
        changed |=
            Self::apply_keystore_interpolation(&mut work, template_runtime_secret_regex(), secrets);

        // Step 4: RUNTIME_JSON (jq evaluation) with null filtering and contextual escaping.
        let re = template_runtime_json_regex();
        if re.is_match(&work) {
            if let Some(caps) = re.captures(&work) {
                if caps.get(0).map(|m| m.as_str()) == Some(work.as_str()) {
                    let expr = &caps[1];
                    let resolved =
                        run_jq(expr, self.runtime_params.clone()).filter(|v| !v.is_null());
                    return Ok(resolved.map(|val| match (ctx, val) {
                        (FieldContext::BodyTemplate, serde_json::Value::String(s)) => {
                            serde_json::Value::String(s)
                        }
                        (FieldContext::BodyTemplate, other) => {
                            serde_json::Value::String(other.to_string())
                        }
                        (_, other) => other,
                    }));
                }
            }

            let snapshot = work.clone();
            let mut result = String::with_capacity(snapshot.len());
            let mut last_end = 0;
            let mut json_changed = false;
            let looks_json_container = {
                let trimmed = snapshot.trim_start();
                trimmed.starts_with('{') || trimmed.starts_with('[')
            };

            for caps in re.captures_iter(&snapshot) {
                let m = caps.get(0).expect("group 0 always present");
                let expr = &caps[1];
                result.push_str(&snapshot[last_end..m.start()]);
                if let Some(val) =
                    run_jq(expr, self.runtime_params.clone()).filter(|v| !v.is_null())
                {
                    let formatted = Self::format_runtime_json_value(
                        &val,
                        ctx,
                        &snapshot,
                        m.start(),
                        m.end(),
                        looks_json_container,
                    )?;
                    result.push_str(&formatted);
                    json_changed = true;
                } else {
                    result.push_str(m.as_str());
                }
                last_end = m.end();
            }
            result.push_str(&snapshot[last_end..]);

            if json_changed {
                return Ok(Some(serde_json::Value::String(result)));
            }
            // No jq expression resolved — fall through to the `changed` check below.
        }

        if changed {
            Ok(Some(serde_json::Value::String(work)))
        } else {
            Ok(None)
        }
    }

    /// Encodes or escapes a partially interpolated `RUNTIME_JSON` value according to field context.
    fn format_runtime_json_value(
        val: &serde_json::Value,
        ctx: FieldContext,
        template: &str,
        start: usize,
        end: usize,
        looks_json_container: bool,
    ) -> Outcome<String> {
        match ctx {
            FieldContext::UrlTemplate => {
                let raw = match val {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                if (raw == "." || raw == "..")
                    && Self::is_standalone_url_path_segment(template, start, end)
                {
                    return Err(Errors::validation(
                        format!("Unsafe RUNTIME_JSON path segment '{raw}' in urlTemplate"),
                        None,
                    ));
                }
                Ok(Self::percent_encode_url_component(&raw))
            }
            FieldContext::BodyTemplate => {
                if Self::is_inside_json_string(template, start) {
                    let raw = match val {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    Ok(Self::escape_json_string_content(&raw))
                } else if looks_json_container {
                    Ok(val.to_string())
                } else {
                    Ok(match val {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                }
            }
            FieldContext::Generic => Ok(match val {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            }),
        }
    }

    fn is_standalone_url_path_segment(template: &str, start: usize, end: usize) -> bool {
        let before = &template[..start];
        if before.contains('?') || before.contains('#') {
            return false;
        }
        let after = &template[end..];
        let left_ok = before.is_empty() || before.ends_with('/');
        let right_ok = after.is_empty()
            || after.starts_with('/')
            || after.starts_with('?')
            || after.starts_with('#');
        left_ok && right_ok
    }

    fn percent_encode_url_component(input: &str) -> String {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let mut out = String::with_capacity(input.len());
        for b in input.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(b as char);
            } else {
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0f) as usize] as char);
            }
        }
        out
    }

    fn is_inside_json_string(template: &str, pos: usize) -> bool {
        let mut in_string = false;
        let mut escaped = false;
        for ch in template[..pos].chars() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
            } else if ch == '"' {
                in_string = true;
            }
        }
        in_string
    }

    fn escape_json_string_content(input: &str) -> String {
        let serialized =
            serde_json::to_string(input).expect("serializing &str to JSON cannot fail");
        serialized[1..serialized.len() - 1].to_string()
    }

    /// Returns the cached value when `current` is an exact (whole-string) match of one placeholder.
    fn try_keystore_exact(
        current: &str,
        re: &Regex,
        cache: &HashMap<String, serde_json::Value>,
    ) -> Option<serde_json::Value> {
        let caps = re.captures(current)?;
        if caps.get(0)?.as_str() != current {
            return None;
        }
        cache.get(&caps[1]).cloned()
    }

    /// Replaces matching placeholders in a single pass with their stringified cached values.
    fn apply_keystore_interpolation(
        current: &mut String,
        re: &Regex,
        cache: &HashMap<String, serde_json::Value>,
    ) -> bool {
        if !re.is_match(current) {
            return false;
        }
        let snapshot = current.clone();
        let mut out = String::with_capacity(snapshot.len());
        let mut last_end = 0;
        let mut changed = false;
        for caps in re.captures_iter(&snapshot) {
            let m = caps.get(0).expect("group 0 always present");
            let key = &caps[1];
            out.push_str(&snapshot[last_end..m.start()]);
            if let Some(val) = cache.get(key) {
                match val {
                    serde_json::Value::String(s) => out.push_str(s),
                    other => out.push_str(&other.to_string()),
                }
                changed = true;
            } else {
                out.push_str(m.as_str());
            }
            last_end = m.end();
        }
        out.push_str(&snapshot[last_end..]);
        if changed {
            *current = out;
        }
        changed
    }
}
