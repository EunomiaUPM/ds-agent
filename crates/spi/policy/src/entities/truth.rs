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

//! Four results per constraint: true, false, unknown (could not be measured) and pending (not
//! measurable yet at this phase, checked again later).

use serde::Serialize;

/// The result of a constraint or of a combination of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Truth {
    True,
    False,
    Unknown,
    Pending,
}

impl Truth {
    /// False wins, then unknown, then pending.
    pub fn and(self, other: Truth) -> Truth {
        match (self, other) {
            (Self::False, _) | (_, Self::False) => Self::False,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            (Self::Pending, _) | (_, Self::Pending) => Self::Pending,
            _ => Self::True,
        }
    }

    /// True wins, then pending (it may still hold), then unknown.
    pub fn or(self, other: Truth) -> Truth {
        match (self, other) {
            (Self::True, _) | (_, Self::True) => Self::True,
            (Self::Pending, _) | (_, Self::Pending) => Self::Pending,
            (Self::Unknown, _) | (_, Self::Unknown) => Self::Unknown,
            _ => Self::False,
        }
    }

    pub fn all(items: impl IntoIterator<Item = Truth>) -> Truth {
        items.into_iter().fold(Self::True, Self::and)
    }

    pub fn any(items: impl IntoIterator<Item = Truth>) -> Truth {
        items.into_iter().fold(Self::False, Self::or)
    }

    /// Exactly one true: two trues are false; otherwise an open item leaves it open.
    pub fn exactly_one(items: &[Truth]) -> Truth {
        let trues = items.iter().filter(|t| **t == Self::True).count();
        let open = items
            .iter()
            .copied()
            .filter(|t| matches!(t, Self::Unknown | Self::Pending))
            .fold(None, |acc: Option<Truth>, t| {
                Some(acc.map_or(t, |a| a.and(t)))
            });
        match (trues, open) {
            (2.., _) => Self::False,
            (_, Some(open)) => open,
            (1, None) => Self::True,
            _ => Self::False,
        }
    }

    /// A constraint judged at both ends of a time span: the same answer, or pending in between.
    pub fn span(self, other: Truth) -> Truth {
        if self == other {
            self
        } else {
            Self::Pending
        }
    }

    /// Where pending is not allowed it counts as unknown.
    pub fn settle(self, pending_allowed: bool) -> Truth {
        match self {
            Self::Pending if !pending_allowed => Self::Unknown,
            other => other,
        }
    }
}

impl From<bool> for Truth {
    fn from(b: bool) -> Self {
        if b {
            Self::True
        } else {
            Self::False
        }
    }
}

/// `None` (values that cannot be compared) is unknown.
impl From<Option<bool>> for Truth {
    fn from(b: Option<bool>) -> Self {
        b.map_or(Self::Unknown, Self::from)
    }
}
