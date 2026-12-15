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

//! ServiceAuth parsing of the secret, without touching the process environment.

use super::ServiceAuth;

/// A blank or missing variable means no service token; a set one is trimmed.
#[test]
fn blank_or_missing_secret_is_none_and_set_one_is_trimmed() {
    assert_eq!(ServiceAuth::parse(None), None);
    assert_eq!(ServiceAuth::parse(Some("   ".into())), None);
    assert_eq!(
        ServiceAuth::parse(Some(" abc \n".into())),
        Some("abc".to_string())
    );
}
