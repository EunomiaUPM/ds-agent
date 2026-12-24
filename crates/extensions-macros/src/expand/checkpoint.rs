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

//! `checkpoint!`: names a message of a flow, with its key and policy phase; `owned` adds the
//! "is it yours?" rule at Integrity.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, LitStr, Type};

use crate::decl::{Args, Names};

/// One `checkpoint!(..)`, parsed.
pub(crate) struct Checkpoint {
    name: LitStr,
    flow: Type,
    key: Expr,
    policy: Option<syn::Ident>,
    owned: bool,
    description: Option<LitStr>,
}

impl Checkpoint {
    pub(crate) fn parse(mut args: Args) -> syn::Result<Self> {
        let name = args.key("checkpoint name")?;
        let flow_expr = args.require("flow", "flow = TransferDspFlow")?;
        let flow: Type = syn::parse2(quote!(#flow_expr))?;
        let key = args.require("key", "key = MessageType::Request")?;
        let policy = match args.take("policy") {
            Some(e) => Some(
                Args::ident_of(&e)
                    .cloned()
                    .ok_or_else(|| syn::Error::new_spanned(e, "expected a policy phase"))?,
            ),
            None => None,
        };
        let description = match args.take("description") {
            Some(e) => Some(Args::string(&e)?),
            None => None,
        };
        let owned = args.flag("owned");
        args.finish()?;
        Ok(Self {
            name,
            flow,
            key,
            policy,
            owned,
            description,
        })
    }

    pub(crate) fn expand(self) -> TokenStream {
        let Self {
            name,
            flow,
            key,
            policy,
            owned,
            description,
        } = self;
        let ident = Names::static_ident(&["checkpoint", &name.value()]);
        let policy = match policy {
            Some(p) => {
                let p = p.to_string();
                quote!(::core::option::Option::Some(#p))
            }
            None => quote!(::core::option::Option::None),
        };
        let description = description.map(|d| d.value()).unwrap_or_default();
        let owned_rule = owned.then(|| {
            let rule = Names::static_ident(&["rule", "owned", &name.value()]);
            quote! {
                #[::common_extensions::linkme::distributed_slice(::common_flow::RULES)]
                #[linkme(crate = ::common_extensions::linkme)]
                #[allow(non_upper_case_globals)]
                static #rule: ::common_flow::RuleDecl = ::common_flow::RuleDecl {
                    checkpoint: #name,
                    name: "owned",
                    stage: ::common_validation::Stage::Integrity,
                    on: ::common_flow::RuleOn::Facts,
                    crate_name: ::core::env!("CARGO_PKG_NAME"),
                    crate_version: ::core::env!("CARGO_PKG_VERSION"),
                    replaces: false,
                    description: "The process belongs to whoever acts on it.",
                    subject: "Validator<Facts>",
                    build: || ::std::sync::Arc::new(
                        ::common_flow::Ownership::validator::<<#flow as ::common_flow::FlowTrait>::Facts>()
                    ) as ::common_flow::BuiltRule,
                };
            }
        });
        quote! {
            #[::common_extensions::linkme::distributed_slice(::common_flow::CHECKPOINTS)]
            #[linkme(crate = ::common_extensions::linkme)]
            #[allow(non_upper_case_globals)]
            static #ident: ::common_flow::CheckpointDecl = ::common_flow::CheckpointDecl {
                name: #name,
                crate_name: ::core::env!("CARGO_PKG_NAME"),
                crate_version: ::core::env!("CARGO_PKG_VERSION"),
                description: #description,
                flow: ::core::any::TypeId::of::<#flow>,
                flow_name: ::core::any::type_name::<#flow>,
                input: ::common_flow::CheckpointDecl::input_of::<#flow>,
                facts: ::common_flow::CheckpointDecl::facts_of::<#flow>,
                hears_peers: <#flow as ::common_flow::FlowTrait>::HEARS_PEERS,
                key: || ::std::boxed::Box::new(#key) as ::std::boxed::Box<dyn ::core::any::Any + ::core::marker::Send + ::core::marker::Sync>,
                policy: #policy,
            };
            #owned_rule
        }
    }
}
