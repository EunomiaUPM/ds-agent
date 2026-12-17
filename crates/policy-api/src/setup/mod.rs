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

//! What the boot freezes for the agents: the checkpoints, the policy tables, the decision point
//! and the catalogue. Done once per process; in the monolith every agent shares it.

use std::sync::Arc;

use common::extensions::{
    Catalogue, DeclTrait, ExtensionContext, ExtensionsConfig, Finding, FindingCode, Freezer,
    Modality,
};
use common::flow::CheckpointExtensions;
use ymir_core::errors::{Errors, Outcome};

use crate::compiled::{CompiledCache, PolicyCompiler};
use crate::entities::{ContextPart, Value, Vocabulary};
use crate::extensions::{LeftOperandTrait, PolicyExtensions};
use crate::services::credentials::{CredentialSource, PeerCredentialsTrait};
use crate::services::decision::PolicyDecisionPointTrait;
use crate::services::vocabulary::service::CoreVocabulary;
use crate::services::vocabulary::VocabularySourceTrait;

/// Agreements compiled at once by one process.
const COMPILED_CACHE_CAPACITY: usize = 1024;

/// The frozen registry and what is built on it.
#[derive(Clone)]
pub struct FrozenExtensions {
    pub checkpoints: Arc<CheckpointExtensions>,
    pub policy: Arc<PolicyExtensions>,
    pub pdp: Arc<dyn PolicyDecisionPointTrait>,
    pub compiler: Arc<PolicyCompiler>,
    pub compiled: Arc<CompiledCache>,
    pub catalogue: Arc<Catalogue>,
    /// Where checkpoints ask what a peer holds; empty until `with_credentials`.
    pub credentials: CredentialSource,
}

impl FrozenExtensions {
    /// Freezes every point; any error finding stops the boot with all of them. `engine` builds
    /// the decision point on the frozen tables: the composition root picks it.
    pub fn freeze(
        cx: ExtensionContext,
        config: ExtensionsConfig,
        engine: impl FnOnce(Arc<PolicyExtensions>) -> Arc<dyn PolicyDecisionPointTrait>,
    ) -> Outcome<Self> {
        Ok(Self::freeze_with(cx, config, engine, |_| ())?.0)
    }

    /// Like `freeze`, plus the points of the agent that boots (`transfer.dataplane`), frozen
    /// by `more` into the same catalogue.
    pub fn freeze_with<T>(
        cx: ExtensionContext,
        config: ExtensionsConfig,
        engine: impl FnOnce(Arc<PolicyExtensions>) -> Arc<dyn PolicyDecisionPointTrait>,
        more: impl FnOnce(&mut Freezer) -> T,
    ) -> Outcome<(Self, T)> {
        Self::freeze_remote(cx, config, Vec::new(), engine, more)
    }

    /// Like \`freeze_with\`, plus the left operands the configured gRPC services described.
    pub fn freeze_remote<T>(
        cx: ExtensionContext,
        config: ExtensionsConfig,
        remote: Vec<Box<dyn DeclTrait<dyn LeftOperandTrait>>>,
        engine: impl FnOnce(Arc<PolicyExtensions>) -> Arc<dyn PolicyDecisionPointTrait>,
        more: impl FnOnce(&mut Freezer) -> T,
    ) -> Outcome<(Self, T)> {
        let mut freezer = Freezer::new(cx, config);
        let checkpoints = CheckpointExtensions::freeze(&mut freezer);
        let policy = Arc::new(PolicyExtensions::freeze_with(&mut freezer, remote));
        let remote_keys = policy
            .left_operands
            .iter()
            .filter(|e| e.meta.modality == Modality::Grpc)
            .map(|e| e.meta.key.clone());
        let vocabulary = policy.vocabulary().with_left_operands(remote_keys);
        Self::coverage(&mut freezer, &vocabulary, &policy);
        let vocabulary: Arc<dyn VocabularySourceTrait> = Arc::new(CoreVocabulary::new(vocabulary));
        let more = more(&mut freezer);
        let catalogue = freezer.finish().map_err(Freezer::into_boot_error)?;
        let frozen = Self {
            checkpoints: Arc::new(checkpoints),
            pdp: engine(policy.clone()),
            compiler: Arc::new(PolicyCompiler::new(policy.clone(), vocabulary)),
            compiled: Arc::new(CompiledCache::new(COMPILED_CACHE_CAPACITY)),
            policy,
            catalogue: Arc::new(catalogue),
            credentials: CredentialSource::default(),
        };
        Ok((frozen, more))
    }

    /// Every checkpoint asks `source` for the peer's credentials, so policies may read them.
    pub fn with_credentials(mut self, source: Arc<dyn PeerCredentialsTrait>) -> Self {
        self.credentials = CredentialSource::new(source);
        self.knowing(ContextPart::Credentials)
    }

    /// Like `with_credentials`, from a source that also reports what each credential says.
    pub fn with_claims(self, source: Arc<dyn PeerCredentialsTrait>) -> Self {
        self.with_credentials(source).knowing(ContextPart::Claims)
    }

    /// Policies may read `part`: this connector fills it, such as credentials from a source.
    pub fn knowing(mut self, part: ContextPart) -> Self {
        self.compiler = Arc::new((*self.compiler).clone().knowing(part));
        self
    }

    /// Offers are compiled against the connector's longest agreement (ISO 8601).
    pub fn with_max_duration(mut self, max: &str) -> Outcome<Self> {
        let max = Value::parse_duration(max)
            .map_err(|e| Errors::parse(format!("agreement duration {max}: {e}")))?;
        self.compiler = Arc::new((*self.compiler).clone().with_max_duration(max));
        Ok(self)
    }

    /// Terms the vocabulary admits and nothing evaluates: a notice each, so the viewer shows them.
    /// Declarative ones are meant not to be evaluated.
    fn coverage(freezer: &mut Freezer, vocabulary: &Vocabulary, policy: &PolicyExtensions) {
        let actions = vocabulary
            .actions()
            .filter(|key| !vocabulary.is_declarative(key) && policy.actions.get(key).is_none())
            .map(|key| ("policy.action", key));
        let operands = vocabulary
            .left_operands()
            .filter(|key| {
                !vocabulary.is_declarative(key) && policy.left_operands.get(key).is_none()
            })
            .map(|key| ("policy.left_operand", key));
        for (point, key) in actions.chain(operands) {
            freezer.finding(Finding::notice(
                FindingCode::TermNotCovered,
                point,
                key,
                format!(
                    "{} admits it; this release cannot evaluate it",
                    vocabulary.version()
                ),
            ));
        }
    }
}
