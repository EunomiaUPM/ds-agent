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

//! The tags that register extension pieces: each one keeps the code as written and adds its
//! declaration to the list of its point (`linkme`). See `common_extensions`.

mod decl;
mod expand;

use proc_macro::TokenStream;
use syn::{parse_macro_input, ItemFn};

use crate::decl::Args;
use crate::expand::checkpoint::Checkpoint;
use crate::expand::dataplane::DataPlaneTag;
use crate::expand::piece::{Piece, PieceKind};

use crate::expand::rule::{RuleTag, RulesImpl, RulesOf};

/// `#[operator("odrl:lt", accepts = Ordered)]` on `impl OperatorTrait for ..`.
#[proc_macro_attribute]
pub fn operator(args: TokenStream, item: TokenStream) -> TokenStream {
    Piece::run(PieceKind::Operator, args.into(), item.into()).into()
}

/// `#[left_operand("odrl:dateTime", kind = DateTime, needs = [Clock])]` on its trait impl.
#[proc_macro_attribute]
pub fn left_operand(args: TokenStream, item: TokenStream) -> TokenStream {
    Piece::run(PieceKind::LeftOperand, args.into(), item.into()).into()
}

/// `#[action("odrl:read", included_in = "odrl:use")]` on `impl ActionTrait for ..`.
#[proc_macro_attribute]
pub fn action(args: TokenStream, item: TokenStream) -> TokenStream {
    Piece::run(PieceKind::Action, args.into(), item.into()).into()
}

/// `#[constraint_form("ovc:constraint")]` on `impl ConstraintFormTrait for ..`.
#[proc_macro_attribute]
pub fn constraint_form(args: TokenStream, item: TokenStream) -> TokenStream {
    Piece::run(PieceKind::ConstraintForm, args.into(), item.into()).into()
}

/// `#[dataplane("eunomia-native", profiles = [HTTP_PULL], enforces_data_access)]` on
/// `impl DataPlaneFacadeTrait for ..`; a data plane with state writes `fn build(cx)` in its impl.
#[proc_macro_attribute]
pub fn dataplane(args: TokenStream, item: TokenStream) -> TokenStream {
    DataPlaneTag::run(args.into(), item.into()).into()
}

/// On an impl whose functions carry `#[rule(..)]`.
#[proc_macro_attribute]
pub fn rules(args: TokenStream, item: TokenStream) -> TokenStream {
    RulesImpl::run(RulesOf::Core, args.into(), item.into()).into()
}

/// The `#[rules]` of a package, which `controlplane-spi` publishes: every rule is on the message
/// the peer sent.
#[proc_macro_attribute]
pub fn message_rules(args: TokenStream, item: TokenStream) -> TokenStream {
    RulesImpl::run(RulesOf::Package, args.into(), item.into()).into()
}

/// `#[rule("transfer.dsp.transfer_request", stage = Domain)]` on a function returning a
/// `Validator`; inside an impl, the impl needs `#[rules]`.
#[proc_macro_attribute]
pub fn rule(args: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(args as Args);
    let item = parse_macro_input!(item as ItemFn);
    match RuleTag::parse(RulesOf::Core, args, &item.sig, &item.attrs) {
        Ok(tag) => tag.expand_fn(item).into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// `checkpoint!("transfer.dsp.transfer_request", flow = .., key = .., policy = TransferStart)`.
#[proc_macro]
pub fn checkpoint(input: TokenStream) -> TokenStream {
    let args = parse_macro_input!(input as Args);
    match Checkpoint::parse(args) {
        Ok(cp) => cp.expand().into(),
        Err(e) => e.into_compile_error().into(),
    }
}
