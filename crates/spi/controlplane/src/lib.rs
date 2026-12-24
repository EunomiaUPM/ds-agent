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

//! The plug of the control plane: a package adds checks to the DSP messages the peers send, and
//! depends only on this crate. A rule reads the message ([`DspMessage`]), never an agent's types.
//!
//! ```rust
//! use controlplane_spi::{rules, DspMessage, Validator};
//!
//! struct Dataspace;
//!
//! #[rules]
//! impl Dataspace {
//!     /// Every participant of this dataspace is a `did:web`.
//!     #[rule("negotiation.dsp.*", stage = Profile)]
//!     fn did_web() -> Validator<DspMessage> {
//!         Validator::new().ensure("peer", "not a did:web", |m: &DspMessage| {
//!             m.peer.starts_with("did:web:")
//!         })
//!     }
//! }
//! ```

// The tag names this crate as `::controlplane_spi`, also from inside it.
extern crate self as controlplane_spi;

pub use common_flow::DspMessage;
pub use common_validation::{codes, violation, Stage, Validator, Violation, Violations};

/// On an impl whose functions carry `#[rule("<checkpoint>", stage = ..)]`.
pub use extensions_macros::message_rules as rules;

/// What the tag expands to; not for direct use.
#[doc(hidden)]
pub mod __private {
    pub use common_extensions::linkme;
    pub use common_flow::{BuiltRule, RuleDecl, RuleOn, RULES};
}
