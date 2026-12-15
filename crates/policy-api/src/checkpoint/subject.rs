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

//! What a flow contributes to its checkpoints: the facts it already validates say what governs
//! them and what they know.

use crate::entities::{EvalContextBuilder, PolicyTarget};

pub trait PolicySubjectTrait {
    /// Which policies govern this message; none when it is not for a policy to decide, such as
    /// a counteroffer, which a person reviews.
    fn target(&self) -> Option<PolicyTarget>;

    /// What this checkpoint already knows.
    fn context(&self, cx: &mut EvalContextBuilder);

    /// Whether whoever moves the data decides each access; without it, a policy that needs
    /// that is not permitted.
    fn access_enforced(&self) -> bool {
        true
    }
}
