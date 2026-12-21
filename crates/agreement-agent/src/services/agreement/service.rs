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

//! Agreement management service implementation.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use common::dsp_common::context_field::CONTEXT;
use common::facades::agreement::{AgreementChange, AgreementState, StoredAgreement};
use common::rdf::RdfCanonicalizer;
use events::EventActor;
use policy_api::compiled::CompiledPolicy;
use policy_api::entities::{
    CompiledPolicyGroup, CompiledPolicyItem, NewCompiledPolicyGroup, PolicyFamily,
    PolicyGroupStatus,
};
use policy_api::odrl::OdrlReader;
use policy_api::services::compiler::PolicyCompilerTrait;
use serde_json::{Map, Value};
use urn::Urn;
use ymir_core::errors::NotFoundExt;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_data::BatchRequests;
use ymir_data::MAX_BATCH_IDS;
use ymir_data::paginated_spec::Cursor;
use ymir_data::paginated_spec::{Page, Paginated, Sort};
use ymir_data::query::QueryFilter;
use ymir_data::repo::sea_orm::ScopedContextTrait;
use ymir_oauth::{Owner, OwnerScope};

use crate::data::repo::agreement::AgreementRepoTrait;
use crate::data::sea_orm::orm::agreement::{AgreementTransition, Model, NewAgreementModel};
use crate::entities::agreement::{EditAgreementDto, NewAgreementDto, PublishAgreementDto};
use crate::entities::filters::AgreementFilter;
use crate::services::agreement::AgreementServiceTrait;
use crate::services::agreement::views::AgreementView;
use crate::setup::context::AppContext;
use crate::setup::events::AgreementEvents;

/// Agreement service over the context's repos, emitting agreement events and notices.
pub struct AgreementService {
    ctx: Arc<AppContext>,
}

impl AgreementService {
    /// Bound for the canonical digest; the agreement is stored without one past it.
    const DIGEST_TIMEOUT: Duration = Duration::from_secs(2);

    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    fn ctx(&self) -> Arc<AppContext> {
        self.ctx.clone()
    }

    /// SHA-256 of the URDNA2015 form, hex; none when the content does not canonicalize.
    async fn content_digest(content: &Value) -> Option<String> {
        let canonical = RdfCanonicalizer::new(Self::with_context(content.clone()));
        match tokio::time::timeout(Self::DIGEST_TIMEOUT, canonical.expand_once()).await {
            Ok(Ok(expansion)) => Some(
                expansion
                    .canonical_hash()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect(),
            ),
            Ok(Err(e)) => {
                tracing::warn!(error = %e, "agreement content does not canonicalize");
                None
            }
            Err(_) => {
                tracing::warn!("agreement digest timed out");
                None
            }
        }
    }

    /// Compiles the agreement policy and computes its effective `valid_until`.
    async fn compile_and_window(
        ctx: &AppContext,
        row: &Model,
        signed_at: DateTime<Utc>,
    ) -> (Option<Arc<CompiledPolicy>>, DateTime<Utc>) {
        let compiled = match &ctx.compiler {
            Some(compiler) => Self::compile(compiler.as_ref(), row).await.map(Arc::new),
            None => None,
        };
        let valid_until = ctx.validity.valid_until(compiled.as_deref(), signed_at);
        (compiled, valid_until)
    }

    /// The agreement's policy compiled; none, with a warning, when it does not compile.
    async fn compile(compiler: &dyn PolicyCompilerTrait, row: &Model) -> Option<CompiledPolicy> {
        let id: Urn = row.id.parse().ok()?;
        let stored = StoredAgreement {
            id: row.id.clone(),
            target: row.target.clone(),
            provider_participant_id: row.provider_participant_id.clone(),
            consumer_participant_id: row.consumer_participant_id.clone(),
            agreement_content: row.agreement_content.clone(),
            state: row.state,
            signed_at: None,
            valid_until: None,
        };
        let document = serde_json::to_value(stored.into_odrl(&id).ok()?).ok()?;
        let policy = OdrlReader::read(&document).await.ok()?;
        match compiler.compile_contract(&policy) {
            Ok(compiled) => Some(compiled),
            Err(found) => {
                tracing::warn!(agreement = %id, violations = %found, "agreement does not compile");
                None
            }
        }
    }

    /// Maps an [`AgreementState`] into its corresponding persisted [`PolicyGroupStatus`].
    fn group_status_of(state: AgreementState) -> Option<PolicyGroupStatus> {
        match state {
            AgreementState::Requested => None,
            AgreementState::Active => Some(PolicyGroupStatus::Active),
            AgreementState::Fulfilled => Some(PolicyGroupStatus::Fulfilled),
            AgreementState::Expired => Some(PolicyGroupStatus::Expired),
            AgreementState::Revoked => Some(PolicyGroupStatus::Revoked),
        }
    }

    /// Assembles the [`NewCompiledPolicyGroup`] persisted alongside an activated agreement.
    fn build_policy_group(
        row: &Model,
        plan: Arc<CompiledPolicy>,
        signed_at: DateTime<Utc>,
        valid_until: DateTime<Utc>,
    ) -> NewCompiledPolicyGroup {
        let runtime_state =
            NewCompiledPolicyGroup::initial_runtime_state(std::slice::from_ref(&plan));
        NewCompiledPolicyGroup {
            group_id: CompiledPolicyGroup::agreement_group_id(&row.id),
            family: PolicyFamily::Contract,
            status: PolicyGroupStatus::Active,
            assigner: Some(row.provider_participant_id.clone()),
            assignee: Some(row.consumer_participant_id.clone()),
            signed_at: Some(signed_at),
            valid_from: Some(signed_at),
            valid_until: Some(valid_until),
            runtime_state,
            policies: vec![CompiledPolicyItem {
                seq: 0,
                source_id: row.id.clone(),
                engine: plan.engine().to_string(),
                plan,
            }],
        }
    }

    /// Updates the persisted group status inside the active transaction, tolerating uncompiled rows.
    async fn sync_group_status(
        ctx: &AppContext,
        agreement_id: &str,
        status: PolicyGroupStatus,
    ) -> Outcome<()> {
        let group_id = CompiledPolicyGroup::agreement_group_id(agreement_id);
        match ctx
            .policy_groups
            .group_store()
            .set_group_status(&group_id, status)
            .await
        {
            Ok(()) | Err(Errors::MissingResourceError { .. }) => Ok(()),
            Err(err) => Err(err),
        }
    }

    /// Stored content is compacted against the DSP context but does not carry it.
    fn with_context(content: Value) -> Value {
        let Value::Object(members) = content else {
            return content;
        };
        if members.contains_key("@context") {
            return Value::Object(members);
        }
        let mut document = Map::new();
        document.insert("@context".into(), Value::String(CONTEXT.into()));
        document.extend(members);
        Value::Object(document)
    }

    fn agreement_repo(&self) -> Arc<dyn AgreementRepoTrait> {
        self.ctx().repos.agreement_repo()
    }

    /// Tells every replica, after the commit, that the agreement ended.
    async fn notify(ctx: &AppContext, row: &Model) {
        ctx.notices
            .publish(&AgreementChange {
                agreement_id: row.id.clone(),
                state: row.state,
            })
            .await;
    }
}

#[async_trait::async_trait]
impl AgreementServiceTrait for AgreementService {
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_all(
        &self,
        user: &UserInfo,
        filters: &AgreementFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<AgreementView>> {
        filters.validate()?;

        let page = page.clamped();
        let (agreements, total) = self
            .agreement_repo()
            .get_all_agreements(&OwnerScope::seeing(user), filters, &page, sort)
            .await?;

        let items: Vec<AgreementView> = agreements
            .into_iter()
            .map(AgreementView::assemble)
            .collect();

        Ok(Paginated::from_page(items, &page, total, |a| {
            Cursor::encode(&a.inner.created_at, &a.inner.id)
        }))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), id = %id)
    )]
    async fn get_one(&self, user: &UserInfo, id: &Urn) -> Outcome<AgreementView> {
        let agreement = self
            .agreement_repo()
            .get_agreement_by_id(&OwnerScope::seeing(user), id)
            .await?
            .or_not_found(id, "agreement")?;

        Ok(AgreementView::assemble(agreement))
    }

    #[tracing::instrument(level = "debug", skip_all, err, fields(id = %id))]
    async fn public(&self, id: &Urn) -> Outcome<Option<Value>> {
        let agreement = self
            .agreement_repo()
            .get_agreement_by_id(&OwnerScope::All, id)
            .await?;
        Ok(agreement
            .filter(|a| a.published && a.state == AgreementState::Active)
            .map(|a| Self::with_context(a.agreement_content)))
    }

    #[tracing::instrument(level = "debug", skip_all, err, fields(id = %id))]
    async fn compiled_group(&self, id: &Urn) -> Outcome<Option<CompiledPolicyGroup>> {
        let group_id = CompiledPolicyGroup::agreement_group_id(id.as_str());
        self.ctx.group_store.get_group(&group_id).await
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), process_id = %process_id)
    )]
    async fn get_by_process(&self, user: &UserInfo, process_id: &Urn) -> Outcome<AgreementView> {
        let agreement = self
            .agreement_repo()
            .get_agreement_by_negotiation_process(&OwnerScope::seeing(user), process_id)
            .await?
            .or_not_found(process_id, "agreement")?;

        Ok(AgreementView::assemble(agreement))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), message_id = %message_id)
    )]
    async fn get_by_message(&self, user: &UserInfo, message_id: &Urn) -> Outcome<AgreementView> {
        let agreement = self
            .agreement_repo()
            .get_agreement_by_negotiation_message(&OwnerScope::seeing(user), message_id)
            .await?
            .or_not_found(message_id, "agreement")?;

        Ok(AgreementView::assemble(agreement))
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), assignee = %assignee)
    )]
    async fn get_by_assignee(
        &self,
        user: &UserInfo,
        assignee: &str,
    ) -> Outcome<Vec<AgreementView>> {
        let agreements = self
            .agreement_repo()
            .get_agreements_by_assignee(&OwnerScope::seeing(user), assignee)
            .await?;

        Ok(agreements
            .into_iter()
            .map(AgreementView::assemble)
            .collect())
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), assigner = %assigner)
    )]
    async fn get_by_assigner(
        &self,
        user: &UserInfo,
        assigner: &str,
    ) -> Outcome<Vec<AgreementView>> {
        let agreements = self
            .agreement_repo()
            .get_agreements_by_assigner(&OwnerScope::seeing(user), assigner)
            .await?;

        Ok(agreements
            .into_iter()
            .map(AgreementView::assemble)
            .collect())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn batch(&self, user: &UserInfo, req: &BatchRequests) -> Outcome<Vec<AgreementView>> {
        if req.ids.len() > MAX_BATCH_IDS {
            return Err(Errors::format(
                BadFormat::Received,
                format!("batch request exceeds the maximum of {MAX_BATCH_IDS} ids"),
            ));
        }
        if req.ids.is_empty() {
            return Ok(vec![]);
        }

        let agreements = self
            .agreement_repo()
            .get_batch_agreements(&OwnerScope::seeing(user), &req.ids)
            .await?;

        Ok(agreements
            .into_iter()
            .map(AgreementView::assemble)
            .collect())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn create(&self, user: &UserInfo, cmd: &NewAgreementDto) -> Outcome<AgreementView> {
        let owner = Owner::for_new(user, cmd.owner.clone(), cmd.visibility.clone());
        let digest = Self::content_digest(&cmd.agreement_content).await;
        let new_model: NewAgreementModel = cmd.clone().into_model(owner, digest);
        let actor = EventActor::human(user);
        self.ctx()
            .atomically(|ctx| async move {
                let created = ctx
                    .repos
                    .agreement_repo()
                    .create_agreement(&new_model)
                    .await?;
                let view = AgreementView::assemble(created);
                AgreementEvents::agreement(ctx.events.as_ref(), &view, "created", Some(actor))
                    .await;
                Ok(view)
            })
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn edit(
        &self,
        user: &UserInfo,
        id: &Urn,
        cmd: &EditAgreementDto,
    ) -> Outcome<AgreementView> {
        let scope = OwnerScope::acting(user);
        let actor = EventActor::human(user);
        let id = id.clone();
        let cmd = cmd.clone();
        let (view, activated_group, final_status) = self
            .ctx()
            .atomically(|ctx| async move {
                let repo = ctx.repos.agreement_repo();
                let now = Utc::now();
                let (transition, new_group, status_sync) = if cmd.state == AgreementState::Active {
                    let row = repo
                        .get_agreement_by_id(&scope, &id)
                        .await?
                        .or_not_found(&id, "agreement")?;
                    let (compiled, valid_until) = Self::compile_and_window(&ctx, &row, now).await;
                    // Only the provider enforces dataplane policies and tracks stateful quotas.
                    let group = if cmd.materialize_policy_group {
                        compiled.map(|plan| Self::build_policy_group(&row, plan, now, valid_until))
                    } else {
                        None
                    };
                    (
                        AgreementTransition::Activate {
                            signed_at: now,
                            valid_until,
                            vocabulary_version: ctx
                                .compiler
                                .as_ref()
                                .map(|c| c.vocabulary_version()),
                        },
                        group,
                        None,
                    )
                } else {
                    let next = cmd.state;
                    (
                        AgreementTransition::End {
                            state: next,
                            reason: cmd.reason.unwrap_or_else(|| next.to_string()),
                            at: now,
                        },
                        None,
                        Self::group_status_of(next),
                    )
                };
                let updated = repo.transition(&scope, &id, &transition).await?;
                if let Some(ref group) = new_group {
                    ctx.policy_groups.group_store().put_group(group).await?;
                }
                if let Some(status) = status_sync {
                    Self::sync_group_status(&ctx, &updated.id, status).await?;
                }
                let view = AgreementView::assemble(updated);
                AgreementEvents::agreement(ctx.events.as_ref(), &view, "updated", Some(actor))
                    .await;
                Ok((view, new_group, status_sync))
            })
            .await?;
        // Keep any L2 cache wrapper in sync after the database transaction commits.
        if let Some(ref group) = activated_group {
            let _ = self.ctx.group_store.put_group(group).await;
        }
        if let Some(status) = final_status {
            let group_id = CompiledPolicyGroup::agreement_group_id(&view.inner.id);
            let _ = self
                .ctx
                .group_store
                .set_group_status(&group_id, status)
                .await;
        }
        if view.inner.state.is_final() {
            Self::notify(&self.ctx, &view.inner).await;
        }
        Ok(view)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id(), id = %id))]
    async fn publish(
        &self,
        user: &UserInfo,
        id: &Urn,
        cmd: &PublishAgreementDto,
    ) -> Outcome<AgreementView> {
        let scope = OwnerScope::acting(user);
        let actor = EventActor::human(user);
        let id = id.clone();
        let published = cmd.published;
        self.ctx()
            .atomically(|ctx| async move {
                let updated = ctx
                    .repos
                    .agreement_repo()
                    .set_published(&scope, &id, published)
                    .await?;
                let view = AgreementView::assemble(updated);
                AgreementEvents::agreement(ctx.events.as_ref(), &view, "updated", Some(actor))
                    .await;
                Ok(view)
            })
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn expire_due(&self, now: DateTime<Utc>, limit: u64) -> Outcome<usize> {
        let expired = self
            .ctx()
            .atomically(|ctx| async move {
                let expired = ctx.repos.agreement_repo().expire_due(now, limit).await?;
                for row in &expired {
                    Self::sync_group_status(&ctx, &row.id, PolicyGroupStatus::Expired).await?;
                    let view = AgreementView::assemble(row.clone());
                    AgreementEvents::agreement(ctx.events.as_ref(), &view, "expired", None).await;
                }
                Ok(expired)
            })
            .await?;
        for row in &expired {
            let group_id = CompiledPolicyGroup::agreement_group_id(&row.id);
            let _ = self
                .ctx
                .group_store
                .set_group_status(&group_id, PolicyGroupStatus::Expired)
                .await;
            Self::notify(&self.ctx, row).await;
        }
        Ok(expired.len())
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(user = %user.id(), id = %id)
    )]
    async fn delete(&self, user: &UserInfo, id: &Urn) -> Outcome<()> {
        let scope = OwnerScope::acting(user);
        let actor = EventActor::human(user);
        let id = id.clone();
        let group_id = CompiledPolicyGroup::agreement_group_id(id.as_str());
        let group_id_tx = group_id.clone();
        self.ctx()
            .atomically(|ctx| async move {
                let owner = ctx
                    .repos
                    .agreement_repo()
                    .delete_agreement(&scope, &id)
                    .await?;
                ctx.policy_groups
                    .group_store()
                    .delete_group(&group_id_tx)
                    .await?;
                AgreementEvents::agreement_deleted(ctx.events.as_ref(), owner, &id, Some(actor))
                    .await;
                Ok(())
            })
            .await?;
        let _ = self.ctx.group_store.delete_group(&group_id).await;
        Ok(())
    }
}
