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

use negotiation_agent::setup::NegotiationAgentBoot;
use negotiation_agent::{SERVICE_BIG_NAME, SERVICE_NAME};
use ymir_boot::AgentCli;
use ymir_core::errors::Outcome;

// Extension packages enabled by `ext_*` features (see build.rs).
include!(concat!(env!("OUT_DIR"), "/extensions.rs"));

#[tokio::main]
async fn main() -> Outcome<()> {
    AgentCli::<NegotiationAgentBoot>::run(SERVICE_NAME, SERVICE_BIG_NAME, env!("CARGO_PKG_VERSION"))
        .await
}
