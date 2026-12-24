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

//! `#[rules]` on an impl and `#[rule]` on its functions (or on a free function in tests): each
//! rule goes into the list of checkpoint rules once per checkpoint it names.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Attribute, ImplItem, ItemFn, ItemImpl, LitStr, ReturnType, Signature, Type};

use crate::decl::{Args, Names};

const STAGES: [&str; 4] = ["Shape", "Integrity", "Domain", "Profile"];

/// Whose rules are being tagged, which says where the expansion finds what it names.
#[derive(Clone, Copy)]
pub(crate) enum RulesOf {
    /// This repository: any subject, over the common crates.
    Core,
    /// A package: always on the peer's message, over what `controlplane-spi` re-exports.
    Package,
}

impl RulesOf {
    /// Paths to `linkme`, the flow points and the stages.
    fn paths(self) -> [TokenStream; 3] {
        match self {
            Self::Core => [
                quote!(::common_extensions::linkme),
                quote!(::common_flow),
                quote!(::common_validation),
            ],
            Self::Package => [
                quote!(::controlplane_spi::__private::linkme),
                quote!(::controlplane_spi::__private),
                quote!(::controlplane_spi),
            ],
        }
    }
}

/// One `#[rule(..)]`, parsed.
pub(crate) struct RuleTag {
    of: RulesOf,
    checkpoints: Vec<LitStr>,
    stage: syn::Ident,
    on: syn::Ident,
    name: String,
    replaces: bool,
    description: String,
    subject: String,
}

impl RuleTag {
    pub(crate) fn parse(
        of: RulesOf,
        mut args: Args,
        sig: &Signature,
        attrs: &[Attribute],
    ) -> syn::Result<Self> {
        let checkpoints = args.keys("checkpoint")?;
        let stage_expr = args.require("stage", "stage = Domain")?;
        let stage = Args::ident_of(&stage_expr)
            .filter(|i| STAGES.iter().any(|s| *i == s))
            .cloned()
            .ok_or_else(|| {
                syn::Error::new_spanned(&stage_expr, "stage is Shape, Integrity, Domain or Profile")
            })?;
        // Shape checks what arrived; the later stages check the loaded facts.
        let written = match of {
            RulesOf::Core => args.take("on"),
            RulesOf::Package => None,
        };
        let on = match written {
            None if matches!(of, RulesOf::Package) => syn::Ident::new("Message", stage.span()),
            None if stage == "Shape" => syn::Ident::new("Input", stage.span()),
            None => syn::Ident::new("Facts", stage.span()),
            Some(e) => Args::ident_of(&e)
                .filter(|i| *i == "Input" || *i == "Facts" || *i == "Reply")
                .cloned()
                .ok_or_else(|| syn::Error::new_spanned(e, "on is Input, Facts or Reply"))?,
        };
        let name = match args.take("name") {
            Some(e) => Args::string(&e)?.value(),
            None => sig.ident.to_string(),
        };
        let replaces = args.replaces()?;
        args.finish()?;
        if !sig.inputs.is_empty() {
            return Err(syn::Error::new_spanned(
                &sig.inputs,
                "a rule takes no arguments: it returns the Validator to run",
            ));
        }
        let subject = match &sig.output {
            ReturnType::Type(_, ty) => Names::text(ty),
            ReturnType::Default => {
                return Err(syn::Error::new_spanned(
                    sig,
                    "a rule returns a Validator<Subject>",
                ))
            }
        };
        Ok(Self {
            of,
            checkpoints,
            stage,
            on,
            name,
            replaces,
            description: Names::description(attrs),
            subject,
        })
    }

    /// One declaration per checkpoint; `call` builds the validator.
    fn decls(&self, owner: &str, call: TokenStream) -> TokenStream {
        let Self {
            stage,
            on,
            name,
            replaces,
            description,
            subject,
            ..
        } = self;
        let [linkme, flow, validation] = self.of.paths();
        let statics = self.checkpoints.iter().map(|checkpoint| {
            let ident = Names::static_ident(&["rule", owner, name, &checkpoint.value()]);
            quote! {
                #[#linkme::distributed_slice(#flow::RULES)]
                #[linkme(crate = #linkme)]
                #[allow(non_upper_case_globals)]
                static #ident: #flow::RuleDecl = #flow::RuleDecl {
                    checkpoint: #checkpoint,
                    name: #name,
                    stage: #validation::Stage::#stage,
                    on: #flow::RuleOn::#on,
                    crate_name: ::core::env!("CARGO_PKG_NAME"),
                    crate_version: ::core::env!("CARGO_PKG_VERSION"),
                    replaces: #replaces,
                    description: #description,
                    subject: #subject,
                    build: || ::std::sync::Arc::new(#call) as #flow::BuiltRule,
                };
            }
        });
        quote!(#(#statics)*)
    }

    /// A free function with its tag.
    pub(crate) fn expand_fn(self, item: ItemFn) -> TokenStream {
        let ident = &item.sig.ident;
        let decls = self.decls("fn", quote!(#ident()));
        quote!(#item #decls)
    }
}

/// `#[rules]` on an impl: takes every `#[rule]` off its functions and declares them after it.
pub(crate) struct RulesImpl;

impl RulesImpl {
    pub(crate) fn run(of: RulesOf, args: TokenStream, item: TokenStream) -> TokenStream {
        if !args.is_empty() {
            return syn::Error::new(Span::call_site(), "#[rules] takes no arguments")
                .to_compile_error();
        }
        syn::parse2(item)
            .and_then(|item| Self::expand(of, item))
            .unwrap_or_else(syn::Error::into_compile_error)
    }

    fn expand(of: RulesOf, mut item: ItemImpl) -> syn::Result<TokenStream> {
        let self_ty: Type = (*item.self_ty).clone();
        let owner = Names::text(&self_ty);
        let mut decls = Vec::new();
        for impl_item in item.items.iter_mut() {
            let ImplItem::Fn(f) = impl_item else { continue };
            let Some(at) = f.attrs.iter().position(|a| a.path().is_ident("rule")) else {
                continue;
            };
            let attr = f.attrs.remove(at);
            let args: Args = if matches!(attr.meta, syn::Meta::Path(_)) {
                return Err(syn::Error::new_spanned(
                    attr,
                    "#[rule] needs a checkpoint and a stage",
                ));
            } else {
                attr.parse_args()?
            };
            let tag = RuleTag::parse(of, args, &f.sig, &f.attrs)?;
            let ident = &f.sig.ident;
            decls.push(tag.decls(&owner, quote!(<#self_ty>::#ident())));
        }
        if decls.is_empty() {
            return Err(syn::Error::new_spanned(
                &item.self_ty,
                "#[rules] found no #[rule] function",
            ));
        }
        Ok(quote!(#item #(#decls)*))
    }
}
