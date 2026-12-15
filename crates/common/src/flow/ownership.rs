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

//! "Is it yours?": the one Integrity rule that keeps a caller off processes it may not act on.
//! Loaders only load; `checkpoint!(.., owned)` adds this rule to the checkpoint.

use ymir_oauth::Owner;

use crate::dsp_common::DspActor;
use crate::validation::{codes, violation, Validator};

/// The stored process a message acts on, and who acts.
pub struct OwnedProcess<'a> {
    pub actor: &'a DspActor,
    pub owner: Owner,
    pub counterparty: &'a str,
}

/// Facts of a flow whose messages act on a stored process.
pub trait OwnedProcessTrait {
    /// `None` when the message opens a new process.
    fn ownership(&self) -> Option<OwnedProcess<'_>>;
}

/// Builds the ownership rule for any facts that say what they act on.
pub struct Ownership;

impl Ownership {
    /// Fails with `NOT_FOUND`, so a refusal answers like a missing process.
    pub fn validator<S: OwnedProcessTrait + 'static>() -> Validator<S> {
        Validator::new().rule(|facts: &S| match facts.ownership() {
            Some(p) if !p.actor.may_act_on(&p.owner, p.counterparty) => {
                Err(violation("@id", codes::NOT_FOUND, "process not found"))
            }
            _ => Ok(()),
        })
    }
}
