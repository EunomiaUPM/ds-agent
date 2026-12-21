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

use async_trait::async_trait;
use ymir_core::errors::Outcome;
use ymir_gnap::entities::{sent_grant, sent_interaction};
use ymir_gnap::finish::ApprovedCallbackBody;
use ymir_gnap::grant_response::GrantResponse;

/// GNAP callbacks: what the other side sends back at the end of an interaction.
#[mockall::automock]
#[async_trait]
pub trait CallbackTrait: Send + Sync + 'static {
    /// Copies the callback's interaction reference and hash into the interaction.
    fn apply_callback(
        &self,
        interaction: &mut sent_interaction::Model,
        payload: &ApprovedCallbackBody,
    );
    /// Fails unless the callback hash matches the interaction's nonces and reference.
    fn check_callback(
        &self,
        interaction: &sent_interaction::Model,
        grant: &sent_grant::Model,
    ) -> Outcome<()>;
    /// Sends the GNAP continuation request for the interaction.
    async fn send_continue_req(
        &self,
        int_model: &sent_interaction::Model,
    ) -> Outcome<GrantResponse>;
}
