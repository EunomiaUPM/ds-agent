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

//! Rules of the inbound DSP flow, by checkpoint: shape over the input, then the loaded facts.

use common::dsp_common::DspRules;
use common::extensions::rules;
use common::validation::{Rule, Validator, Violations};
use std::str::FromStr;

use crate::protocols::dsp::entities::context_common::TransferContextProcessSlot;
use crate::protocols::dsp::entities::context_dsp::{TransferDspDomain, TransferDspTyped};
use crate::protocols::dsp::entities::protocol_fields::TransferProtocolFields;
use crate::protocols::dsp::entities::state_metadata::TransferDSPStateAttribute;
use crate::protocols::dsp::services::validator::rules::TransferRules;

/// Rules of the inbound DSP flow, and the message shapes the RPC flow reuses.
pub struct TransferDspRules;

#[rules]
impl TransferDspRules {
    /// The body's `@type` must be the message the route handles.
    #[rule("transfer.dsp.*", stage = Shape)]
    pub fn route_matches_body() -> Validator<TransferDspTyped> {
        Validator::new().ensure(
            "@type",
            "message type does not match the endpoint",
            |typed: &TransferDspTyped| &typed.message == typed.route(),
        )
    }

    /// A request carries its consumer pid, agreement, format and callback.
    #[rule("transfer.dsp.transfer_request", stage = Shape)]
    pub fn request_shape() -> Validator<TransferDspTyped> {
        Self::on_fields(Self::request_message())
    }

    /// Any other message carries both pids.
    #[rule(
        "transfer.dsp.transfer_start",
        "transfer.dsp.transfer_completion",
        "transfer.dsp.transfer_suspension",
        "transfer.dsp.transfer_termination",
        stage = Shape
    )]
    pub fn pids_shape() -> Validator<TransferDspTyped> {
        Self::on_fields(Self::pids_message())
    }

    /// A request: state machine, role and the agreement's counterparty.
    #[rule("transfer.dsp.transfer_request", stage = Domain)]
    pub fn request_domain() -> Validator<TransferDspDomain> {
        Validator::new()
            .rule(Self::transition)
            .rule(Self::role)
            .rule(Self::counterparty)
    }

    /// A start also resumes only what may be resumed, minds the semaphore and the data address.
    #[rule("transfer.dsp.transfer_start", stage = Domain)]
    pub fn start_domain() -> Validator<TransferDspDomain> {
        Self::correlated_domain()
            .rule(Self::resume_only)
            .rule(Self::semaphore)
            .rule(Self::data_address)
    }

    /// Completion, suspension and termination: state machine, pids, role and path.
    #[rule(
        "transfer.dsp.transfer_completion",
        "transfer.dsp.transfer_suspension",
        "transfer.dsp.transfer_termination",
        stage = Domain
    )]
    pub fn continuation_domain() -> Validator<TransferDspDomain> {
        Self::correlated_domain()
    }

    fn correlated_domain() -> Validator<TransferDspDomain> {
        Validator::new()
            .rule(Self::transition)
            .rule(Self::correlated)
            .rule(Self::role)
            .rule(Self::path_matches_pid)
    }

    /// Shape of a request message (DSP 9.2.2), sent or received; pids are opaque.
    pub fn request_message() -> Validator<TransferProtocolFields> {
        Validator::new()
            .ensure_not_empty("consumerPid", |f: &TransferProtocolFields| {
                f.consumer_pid.as_deref()
            })
            .ensure_urn("agreementId", |f: &TransferProtocolFields| {
                f.agreement_id.as_deref()
            })
            .ensure_not_empty("format", |f: &TransferProtocolFields| f.format.as_deref())
            .ensure_http_url("callbackAddress", |f: &TransferProtocolFields| {
                f.callback_address.as_deref()
            })
    }

    /// Shape of a start, completion, suspension or termination message: both pids.
    pub fn pids_message() -> Validator<TransferProtocolFields> {
        Validator::new()
            .ensure_not_empty("consumerPid", |f: &TransferProtocolFields| {
                f.consumer_pid.as_deref()
            })
            .ensure_not_empty("providerPid", |f: &TransferProtocolFields| {
                f.provider_pid.as_deref()
            })
    }

    /// Runs a message-shape validator on the fields extracted from an inbound message.
    fn on_fields(fields: Validator<TransferProtocolFields>) -> Validator<TransferDspTyped> {
        Validator::new().rule(move |typed: &TransferDspTyped| fields.check(&typed.fields))
    }

    fn transition(facts: &TransferDspDomain) -> Result<(), Violations> {
        TransferRules::state_transition(
            TransferRules::current_state(&facts.process).as_ref(),
            &facts.typed.message,
            "state",
        )
    }

    fn role(facts: &TransferDspDomain) -> Result<(), Violations> {
        TransferRules::role_for_message(&facts.role, &facts.typed.message, "role")
    }

    fn counterparty(facts: &TransferDspDomain) -> Result<(), Violations> {
        TransferRules::agreement_counterparty(
            &facts.agreement.odrl,
            &facts.role,
            &facts.typed.peer().participant_id,
            "agreementId",
        )
    }

    fn resume_only(facts: &TransferDspDomain) -> Result<(), Violations> {
        TransferRules::start_received_in(
            &facts.role,
            TransferRules::current_state(&facts.process).as_ref(),
            "state",
        )
    }

    fn semaphore(facts: &TransferDspDomain) -> Result<(), Violations> {
        TransferRules::semaphore(
            &Self::stored_attribute(&facts.process),
            &facts.typed.message,
            &facts.role,
            "stateAttribute",
        )
    }

    fn data_address(facts: &TransferDspDomain) -> Result<(), Violations> {
        TransferRules::data_address_format(
            facts.typed.fields.data_address.is_some(),
            &facts.role,
            "dataAddress",
        )
    }

    fn path_matches_pid(facts: &TransferDspDomain) -> Result<(), Violations> {
        let fields = &facts.typed.fields;
        match facts.typed.path_id() {
            Some(id) => TransferRules::uri_and_pid(
                id,
                fields.consumer_pid.as_deref(),
                fields.provider_pid.as_deref(),
                &facts.role,
                "uriId",
            ),
            None => Ok(()),
        }
    }

    fn correlated(facts: &TransferDspDomain) -> Result<(), Violations> {
        let fields = &facts.typed.fields;
        DspRules::correlate_process_pids(
            Self::stored_pids(&facts.process),
            (
                fields.consumer_pid.as_deref(),
                fields.provider_pid.as_deref(),
            ),
            "pids",
        )
    }

    fn stored_attribute(process: &TransferContextProcessSlot) -> TransferDSPStateAttribute {
        match process {
            TransferContextProcessSlot::Existing(p) => p
                .state_metadata()
                .attribute
                .as_deref()
                .and_then(|s| TransferDSPStateAttribute::from_str(s).ok())
                .unwrap_or(TransferDSPStateAttribute::OnRequest),
            TransferContextProcessSlot::New { .. } => TransferDSPStateAttribute::OnRequest,
        }
    }

    fn stored_pids(process: &TransferContextProcessSlot) -> (Option<&str>, Option<&str>) {
        match process {
            TransferContextProcessSlot::Existing(p) => (
                p.correlation().consumer_pid.as_deref(),
                p.correlation().provider_pid.as_deref(),
            ),
            TransferContextProcessSlot::New { consumer_pid } => (Some(consumer_pid.as_str()), None),
        }
    }
}
