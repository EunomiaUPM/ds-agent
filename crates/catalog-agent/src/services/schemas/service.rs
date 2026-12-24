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

//! The schema service over its repository and the resources that point to schemas.

use std::sync::Arc;

use axum::http::StatusCode;
use common_dsp::routes::catalog;
use common_flow::CtxRef;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ymir_client::SsrfSafeClient;
use ymir_core::config::address::{AddressConfigTrait, HostSetConfigTrait, Transport};
use ymir_core::errors::NotFoundExt;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_data::json_schema::{JsonSchemaCheck, JsonSchemaInference, SchemaIssue};
use ymir_data::paginated_spec::{Cursor, Page, Paginated, Sort};
use ymir_data::query::QueryFilter;
use ymir_oauth::{OwnedTrait, Owner, OwnerScope};

use crate::entities::commands::NewSchemaVersionCommand;
use crate::entities::errors::CatalogErrors;
use crate::entities::filters::{ResourceFilter, SchemaFilter};
use crate::entities::schemas::{
    CheckSchemaUrlDto, DataSchema, InferSchemaDto, NewSchemaDto, NewSchemaVersionDto,
    ValidateSchemaDto,
};
use crate::services::schemas::views::{
    SchemaUrlCheckView, SchemaUsageView, SchemaValidationView, SchemaVersionView, SchemaView,
};
use crate::services::schemas::SchemaServiceTrait;
use crate::setup::context::AppContext;
use crate::SERVICE_NAME;

pub struct SchemaService {
    ctx: CtxRef<AppContext>,
}

impl SchemaService {
    /// Samples one inference or validation takes.
    const MAX_SAMPLES: usize = 200;
    /// Resources listed as users of a version.
    const MAX_USAGE: u32 = 100;

    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            ctx: CtxRef::Root(ctx),
        }
    }

    pub(crate) fn new_scoped(ctx: &Arc<AppContext>) -> Self {
        Self {
            ctx: CtxRef::Scoped(Arc::downgrade(ctx)),
        }
    }

    fn ctx(&self) -> Arc<AppContext> {
        self.ctx.upgrade()
    }

    fn view(&self, schema: DataSchema) -> SchemaView {
        let url = self.url(&schema.id, schema.version);
        SchemaView::assemble(schema, url)
    }

    fn sha256(content: &Value) -> String {
        format!("{:x}", Sha256::digest(content.to_string().as_bytes()))
    }

    /// The schema as stored: checked, and without the `$id` its URL will give it.
    fn checked(schema: &Value) -> Outcome<Value> {
        let issues = JsonSchemaCheck::schema(schema);
        if let Some(issue) = issues.first() {
            return Err(Self::bad(format!(
                "not a valid JSON Schema at {}: {}",
                issue.path, issue.message
            )));
        }
        let mut content = schema.clone();
        if let Value::Object(object) = &mut content {
            object.remove("$id");
        }
        Ok(content)
    }

    fn samples(samples: &[Value]) -> Outcome<&[Value]> {
        if samples.len() > Self::MAX_SAMPLES {
            return Err(Self::bad(format!("at most {} samples", Self::MAX_SAMPLES)));
        }
        Ok(samples)
    }

    fn bad(reason: impl Into<String>) -> Errors {
        Errors::format(BadFormat::Received, reason.into())
    }

    /// Resources the caller sees whose own `schema` is `url`.
    async fn usage(&self, user: &UserInfo, url: &str) -> Outcome<Vec<SchemaUsageView>> {
        let filter = ResourceFilter {
            schema: Some(url.to_string()),
            ..Default::default()
        };
        let page = Page::new(Self::MAX_USAGE, None);
        let resources = self
            .ctx()
            .repos
            .resource_repo()
            .get_page(&OwnerScope::seeing(user), &filter, &page, &Sort::default())
            .await?;
        Ok(resources
            .iter()
            .map(|r| SchemaUsageView {
                id: r.id().to_string(),
                kind: r.kind().as_str().to_string(),
                title: r.title(),
            })
            .collect())
    }

    /// Fails with a 409 when any resource, whoever owns it, uses one of `versions`.
    async fn ensure_unused(&self, versions: &[DataSchema]) -> Outcome<()> {
        let resources = self.ctx().repos.resource_repo();
        for schema in versions {
            let url = self.url(&schema.id, schema.version);
            let filter = ResourceFilter {
                schema: Some(url.clone()),
                ..Default::default()
            };
            let users = resources.count(&OwnerScope::All, &filter).await?;
            if users > 0 {
                return Err(CatalogErrors::conflict(format!(
                    "{url} is the schema of {users} resource(s); point them elsewhere first"
                )));
            }
        }
        Ok(())
    }

    /// Whether a published dataset or distribution (none hanging from a draft) uses `version`.
    async fn in_published_use(&self, id: &str, version: i32) -> Outcome<bool> {
        let filter = ResourceFilter {
            schema: Some(self.url(id, version)),
            ..Default::default()
        };
        let resources = self.ctx().repos.resource_repo();
        for resource in resources.get_all(&OwnerScope::All, &filter).await? {
            if resource.is_draft() {
                continue;
            }
            let parent = match resource.dataset_id() {
                Some(dataset) => resources.get_by_id(&OwnerScope::All, dataset).await?,
                None => None,
            };
            if !parent.is_some_and(|dataset| dataset.is_draft()) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn store(&self, command: NewSchemaVersionCommand) -> Outcome<SchemaView> {
        let ctx = self.ctx();
        let stored = ctx.repos.schema_repo().insert(&command).await?;
        crate::setup::CatalogEvents::schema_created(ctx.events.as_ref(), &stored).await;
        Ok(self.view(stored))
    }

    /// `{host}{api}/catalog-agent/open`, where hosted versions are served.
    fn public_base(&self) -> String {
        let ctx = self.ctx();
        let address = ctx.config.address();
        format!(
            "{}{}/{SERVICE_NAME}{}",
            address.hosts.url(Transport::Http),
            address.api_path(),
            catalog::public::PREFIX,
        )
    }

    /// The content as served at `url`; a document without title or description takes the
    /// version's, so whoever dereferences it knows what it is.
    fn served(schema: &DataSchema, url: &str) -> Value {
        let mut content = JsonSchemaCheck::published(&schema.content, url);
        if let Value::Object(object) = &mut content {
            object
                .entry("title")
                .or_insert_with(|| Value::String(schema.title.clone()));
            if let Some(description) = &schema.description {
                object
                    .entry("description")
                    .or_insert_with(|| Value::String(description.clone()));
            }
        }
        content
    }

    fn url_issue(message: impl Into<String>) -> SchemaIssue {
        SchemaIssue {
            path: "/".to_string(),
            message: message.into(),
        }
    }
}

#[async_trait::async_trait]
impl SchemaServiceTrait for SchemaService {
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn list(
        &self,
        user: &UserInfo,
        filter: &SchemaFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<SchemaView>> {
        filter.validate()?;
        let page = page.clamped();
        let scope = OwnerScope::seeing(user);
        let repo = self.ctx().repos.schema_repo();
        let items = repo.get_page(&scope, filter, &page, sort).await?;
        let total = repo.count(&scope, filter).await?;
        let paginated = Paginated::from_page(items, &page, Some(total), |s| {
            Cursor::encode(&s.created_at, &s.id)
        });
        Ok(paginated.map(|s| self.view(s)))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn versions(&self, user: &UserInfo, id: &str) -> Outcome<Vec<SchemaView>> {
        let versions = self
            .ctx()
            .repos
            .schema_repo()
            .get_versions(&OwnerScope::seeing(user), id)
            .await?;
        if versions.is_empty() {
            return Err(Errors::missing_resource(id, "schema not found"));
        }
        Ok(versions.into_iter().map(|s| self.view(s)).collect())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn version(&self, user: &UserInfo, id: &str, version: i32) -> Outcome<SchemaVersionView> {
        let schema = self
            .ctx()
            .repos
            .schema_repo()
            .get_version(&OwnerScope::seeing(user), id, version)
            .await?
            .or_not_found(format!("{id}/{version}"), "schema")?;
        let url = self.url(id, version);
        let content = Self::served(&schema, &url);
        Ok(SchemaVersionView {
            used_by: self.usage(user, &url).await?,
            schema: content,
            summary: SchemaView::assemble(schema, url),
        })
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn create(&self, user: &UserInfo, input: &NewSchemaDto) -> Outcome<SchemaView> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err(Self::bad("a schema needs a title"));
        }
        let content = Self::checked(&input.schema)?;
        self.store(NewSchemaVersionCommand {
            id: format!("urn:schema:{}", uuid::Uuid::new_v4()),
            version: 1,
            owner: Owner::of(user, input.visibility.clone()),
            title: title.to_string(),
            description: input.description.clone().filter(|d| !d.trim().is_empty()),
            sha256: Self::sha256(&content),
            content,
        })
        .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn add_version(
        &self,
        user: &UserInfo,
        id: &str,
        input: &NewSchemaVersionDto,
    ) -> Outcome<SchemaView> {
        let latest = self
            .ctx()
            .repos
            .schema_repo()
            .get_versions(&OwnerScope::acting(user), id)
            .await?
            .into_iter()
            .next()
            .or_not_found(id, "schema")?;
        let content = Self::checked(&input.schema)?;
        self.store(NewSchemaVersionCommand {
            id: latest.id.clone(),
            version: latest.version + 1,
            owner: latest.owner(),
            title: input
                .title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or(latest.title.clone()),
            description: input.description.clone().or(latest.description.clone()),
            sha256: Self::sha256(&content),
            content,
        })
        .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn delete(&self, user: &UserInfo, id: &str, version: Option<i32>) -> Outcome<()> {
        let ctx = self.ctx();
        let repo = ctx.repos.schema_repo();
        let scope = OwnerScope::acting(user);
        let versions: Vec<DataSchema> = repo
            .get_versions(&scope, id)
            .await?
            .into_iter()
            .filter(|s| version.is_none_or(|v| s.version == v))
            .collect();
        if versions.is_empty() {
            return Err(Errors::missing_resource(id, "schema not found"));
        }
        self.ensure_unused(&versions).await?;
        repo.delete(&scope, id, version).await?;
        let deleted = match version {
            Some(v) => format!("{id}/{v}"),
            None => id.to_string(),
        };
        crate::setup::CatalogEvents::schema_deleted(
            ctx.events.as_ref(),
            &versions[0].owner(),
            deleted,
            version,
            events::EventActor::human(user),
        )
        .await;
        Ok(())
    }

    fn infer(&self, input: &InferSchemaDto) -> Outcome<Value> {
        let samples = Self::samples(&input.samples)?;
        if samples.is_empty() {
            return Err(Self::bad("give at least one sample document"));
        }
        Ok(JsonSchemaInference::infer(samples))
    }

    fn validate(&self, input: &ValidateSchemaDto) -> Outcome<SchemaValidationView> {
        let samples = Self::samples(&input.samples)?;
        let issues = JsonSchemaCheck::schema(&input.schema);
        let reports = if issues.is_empty() {
            JsonSchemaCheck::samples(&input.schema, samples)?
        } else {
            vec![]
        };
        Ok(SchemaValidationView {
            valid: issues.is_empty() && reports.iter().all(|r| r.valid),
            issues,
            samples: reports,
        })
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn check_url(
        &self,
        user: &UserInfo,
        input: &CheckSchemaUrlDto,
    ) -> Outcome<SchemaUrlCheckView> {
        const MAX_SCHEMA_BYTES: usize = 2 * 1024 * 1024;
        let url = input.url.trim().to_string();
        let parsed: axum::http::Uri = url
            .parse()
            .map_err(|e| Self::bad(format!("not a URL: {e}")))?;
        if !matches!(parsed.scheme_str(), Some("http" | "https")) || parsed.host().is_none() {
            return Err(Self::bad("only absolute http and https URLs are fetched"));
        }
        let fetched = SsrfSafeClient::global()
            .get_json_bounded::<Value>(&url, None, MAX_SCHEMA_BYTES)
            .await;
        let document = match fetched {
            Ok(document) => document,
            // A blocked target is a domain error of class `Forbidden` (`DnsSafetyError`).
            Err(e) if e.info().status_code == StatusCode::FORBIDDEN => return Err(e),
            Err(e @ Errors::FormatError { .. }) => return Err(e),
            Err(e) => {
                return Ok(SchemaUrlCheckView {
                    url,
                    reachable: false,
                    is_json_schema: false,
                    title: None,
                    issues: vec![Self::url_issue(format!(
                        "could not fetch it as JSON: {}",
                        e.reason()
                    ))],
                })
            }
        };
        let mut issues = JsonSchemaCheck::schema(&document);
        let looks_like_schema = document.as_object().is_some_and(|o| {
            [
                "$schema",
                "type",
                "properties",
                "$defs",
                "allOf",
                "oneOf",
                "anyOf",
            ]
            .iter()
            .any(|k| o.contains_key(*k))
        });
        if issues.is_empty() && !looks_like_schema {
            issues.push(Self::url_issue(
                "valid JSON, but it uses no JSON Schema keyword",
            ));
        }
        Ok(SchemaUrlCheckView {
            url,
            reachable: true,
            is_json_schema: issues.is_empty(),
            title: document
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_string),
            issues,
        })
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn published(&self, id: &str, version: i32) -> Outcome<Value> {
        let schema = self
            .ctx()
            .repos
            .schema_repo()
            .get_version(&OwnerScope::All, id, version)
            .await?
            .or_not_found(format!("{id}/{version}"), "schema")?;
        if !self.in_published_use(id, version).await? {
            return Err(Errors::missing_resource(
                format!("{id}/{version}"),
                "schema not found",
            ));
        }
        Ok(Self::served(&schema, &self.url(id, version)))
    }

    async fn public(&self, id: &str, version: Option<i32>) -> Outcome<Option<(Value, String)>> {
        let mut versions = self
            .ctx()
            .repos
            .schema_repo()
            .get_versions(&OwnerScope::All, id)
            .await?;
        versions.retain(|schema| version.is_none_or(|v| schema.version == v));
        versions.sort_by_key(|schema| std::cmp::Reverse(schema.version));
        for schema in versions {
            if self.in_published_use(id, schema.version).await? {
                let url = self.url(id, schema.version);
                return Ok(Some((Self::served(&schema, &url), url)));
            }
        }
        Ok(None)
    }

    fn url(&self, id: &str, version: i32) -> String {
        let path = catalog::public::SCHEMA
            .replace("{id}", id)
            .replace("{version}", &version.to_string());
        format!("{}{path}", self.public_base())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn check_reference(&self, user: &UserInfo, url: &str) -> Outcome<()> {
        let ctx = self.ctx();
        let repo = ctx.repos.schema_repo();
        let scope = OwnerScope::seeing(user);
        let prefix = format!("{}/schemas/", self.public_base());
        if let Some((id, version)) = url
            .strip_prefix(&prefix)
            .and_then(|rest| rest.rsplit_once('/'))
        {
            let found = match version.trim_start_matches('v').parse::<i32>() {
                Ok(v) => repo.get_version(&scope, id, v).await?.is_some(),
                Err(_) => false,
            };
            return if found {
                Ok(())
            } else {
                Err(Self::bad(format!(
                    "schema: {url} is no hosted schema version you can see"
                )))
            };
        }

        let open_prefix = format!("{}/open/", ctx.config.address().hosts.url(Transport::Http));
        let urn_target = if let Some(rest) = url.strip_prefix(&open_prefix) {
            rest.starts_with("urn:schema:").then_some(rest)
        } else {
            url.starts_with("urn:schema:").then_some(url)
        };
        let Some(urn_target) = urn_target else {
            return Ok(());
        };
        let (urn_part, query) = urn_target
            .split_once('?')
            .map_or((urn_target, None), |(u, q)| (u, Some(q)));
        if let Some(q) = query {
            for pair in q.split('&') {
                if let Some(val) = pair.strip_prefix("version=") {
                    let found = match val.trim_start_matches('v').parse::<i32>() {
                        Ok(v) => repo.get_version(&scope, urn_part, v).await?.is_some(),
                        Err(_) => false,
                    };
                    return if found {
                        Ok(())
                    } else {
                        Err(Self::bad(format!(
                            "schema: {url} is no hosted schema version you can see"
                        )))
                    };
                }
            }
        }
        let found = match urn_part.rsplit_once('/') {
            Some((id, ver)) if id.starts_with("urn:schema:") => {
                match ver.trim_start_matches('v').parse::<i32>() {
                    Ok(v) => repo.get_version(&scope, id, v).await?.is_some(),
                    Err(_) => repo.get_latest(&scope, urn_part).await?.is_some(),
                }
            }
            _ => repo.get_latest(&scope, urn_part).await?.is_some(),
        };
        if found {
            Ok(())
        } else {
            Err(Self::bad(format!(
                "schema: {url} is no hosted schema version you can see"
            )))
        }
    }
}
