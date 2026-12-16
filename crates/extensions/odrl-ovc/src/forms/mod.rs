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

//! The two statements of the profile: `ovc:constraint` on a rule and `ovc:refinement` on its
//! assignee. Both ask the same of whoever the rule is for.

use std::sync::Arc;

use policy_api::constraint_form;
use policy_api::extensions::{ConstraintFormTrait, FormConstraint, LeftOperandTrait};
use serde_json::Value as Json;

use crate::claims::ClaimConstraint;

/// A claim of a credential the assignee holds, as a constraint of a rule.
#[derive(Default)]
pub struct OvcConstraint;

#[constraint_form("ovc:constraint")]
impl ConstraintFormTrait for OvcConstraint {
    fn read(&self, written: &Json) -> Result<FormConstraint, String> {
        ClaimConstraint::read(written)
    }

    fn bind(&self, spec: &Json) -> Result<Arc<dyn LeftOperandTrait>, String> {
        ClaimConstraint::bind(spec)
    }
}

/// The same claim, narrowing the assignee of a rule.
#[derive(Default)]
pub struct OvcRefinement;

#[constraint_form("ovc:refinement")]
impl ConstraintFormTrait for OvcRefinement {
    fn read(&self, written: &Json) -> Result<FormConstraint, String> {
        ClaimConstraint::read(written)
    }

    fn bind(&self, spec: &Json) -> Result<Arc<dyn LeftOperandTrait>, String> {
        ClaimConstraint::bind(spec)
    }
}
