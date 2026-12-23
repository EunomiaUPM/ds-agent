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

//! How the errors of a stage become what the caller gets.

use ymir_core::errors::Errors;

use crate::FlowError;

/// Access a peer refused is a denial with its reason, not an internal error.
#[test]
fn refused_access_is_a_denial_with_its_reason() {
    let failure = FlowError::from(Errors::forbidden("no dataset credential"));

    assert_eq!(failure.status(), 403);
    assert!(failure.reasons()[0].contains("no dataset credential"));
}
