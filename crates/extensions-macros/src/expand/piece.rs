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

//! `#[operator]`, `#[left_operand]`, `#[action]` and `#[constraint_form]`: the impl, the methods the tag fills and the
//! declaration in the point's list.
//!
//! A left operand may say `type Value = Duration;` and measure a `Duration`: the tag turns it
//! into the `Value` enum and fills `kind()`. A piece with state writes `fn build(cx)` in its impl.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{parse_quote, ImplItem, ImplItemFn, ItemImpl, LitStr, Type};

use crate::decl::{Args, Names};

/// The policy points a tag registers in; they only differ in what the tag fills in.
#[derive(Clone, Copy)]
pub(crate) enum PieceKind {
    Operator,
    LeftOperand,
    Action,
    ConstraintForm,
}

/// One tagged impl, parsed.
pub(crate) struct Piece {
    kind: PieceKind,
    key: LitStr,
    replaces: bool,
    /// Filled into the trait impl.
    filled: Vec<ImplItem>,
    /// Moved out of the trait impl into an inherent one (`build`, the typed measure).
    moved: Vec<ImplItem>,
    built: bool,
    details: TokenStream,
    item: ItemImpl,
}

impl PieceKind {
    fn tag(self) -> &'static str {
        match self {
            Self::Operator => "operator",
            Self::LeftOperand => "left_operand",
            Self::Action => "action",
            Self::ConstraintForm => "constraint_form",
        }
    }

    fn slice(self) -> TokenStream {
        match self {
            Self::Operator => quote!(::policy_spi::extensions::OPERATORS),
            Self::LeftOperand => quote!(::policy_spi::extensions::LEFT_OPERANDS),
            Self::Action => quote!(::policy_spi::extensions::ACTIONS),
            Self::ConstraintForm => quote!(::policy_spi::extensions::CONSTRAINT_FORMS),
        }
    }

    fn trait_object(self) -> TokenStream {
        match self {
            Self::Operator => quote!(dyn ::policy_spi::extensions::OperatorTrait),
            Self::LeftOperand => quote!(dyn ::policy_spi::extensions::LeftOperandTrait),
            Self::Action => quote!(dyn ::policy_spi::extensions::ActionTrait),
            Self::ConstraintForm => quote!(dyn ::policy_spi::extensions::ConstraintFormTrait),
        }
    }
}

impl Piece {
    /// Shared body of the policy tags.
    pub(crate) fn run(kind: PieceKind, args: TokenStream, item: TokenStream) -> TokenStream {
        let parsed = syn::parse2::<Args>(args)
            .and_then(|args| Ok((args, syn::parse2::<ItemImpl>(item)?)))
            .and_then(|(args, item)| Self::parse(kind, args, item));
        match parsed {
            Ok(piece) => piece.expand(),
            Err(e) => e.into_compile_error(),
        }
    }

    fn parse(kind: PieceKind, mut args: Args, mut item: ItemImpl) -> syn::Result<Self> {
        if item.trait_.is_none() {
            return Err(syn::Error::new_spanned(
                &item.self_ty,
                format!("#[{}] goes on the trait impl of the piece", kind.tag()),
            ));
        }
        let key = args.key("key")?;
        let replaces = args.replaces()?;
        let mut moved = Vec::new();
        let built = match Self::take_fn(&mut item, "build") {
            Some(mut build) => {
                build.sig.ident = format_ident!("__ext_build");
                moved.push(ImplItem::Fn(build));
                true
            }
            None => false,
        };
        let (filled, details) = match kind {
            PieceKind::Operator => Self::operator(&mut args)?,
            PieceKind::LeftOperand => Self::left_operand(&mut args, &mut item, &mut moved)?,
            PieceKind::Action => Self::action(&mut args)?,
            PieceKind::ConstraintForm => (Vec::new(), quote!(null)),
        };
        args.finish()?;
        Ok(Self {
            kind,
            key,
            replaces,
            filled,
            moved,
            built,
            details,
            item,
        })
    }

    /// `accepts = Ordered` or `accepts = [Number, Text]` fills `accepts()`.
    fn operator(args: &mut Args) -> syn::Result<(Vec<ImplItem>, TokenStream)> {
        let accepts = Args::idents(&args.require("accepts", "accepts = Ordered")?)?;
        let consts = accepts.iter().map(Names::screaming);
        let set = quote! {
            ::policy_spi::entities::ValueKinds::EMPTY
                #(.union(::policy_spi::entities::ValueKinds::#consts))*
        };
        let method: ImplItem = parse_quote! {
            fn accepts(&self) -> ::policy_spi::entities::ValueKinds { #set }
        };
        // The concrete kinds, so readers match them against a left operand's `kind`.
        Ok((vec![method], quote!({ "accepts": (#set).kinds() })))
    }

    /// `type Value = T;` (or `kind = DateTime`) fills `kind()`; `needs = [Clock]` fills `needs()`.
    fn left_operand(
        args: &mut Args,
        item: &mut ItemImpl,
        moved: &mut Vec<ImplItem>,
    ) -> syn::Result<(Vec<ImplItem>, TokenStream)> {
        let needs = match args.take("needs") {
            Some(expr) => Args::idents(&expr)?,
            None => Vec::new(),
        };
        let mut filled = Vec::new();
        let kind = match (Self::take_value_type(item), args.take("kind")) {
            (Some(ty), None) => {
                let mut measure = Self::take_fn(item, "value").ok_or_else(|| {
                    syn::Error::new_spanned(&item.self_ty, "a left operand needs `async fn value`")
                })?;
                measure.sig.ident = format_ident!("__ext_measure");
                moved.push(ImplItem::Fn(measure));
                filled.push(parse_quote! {
                    async fn value(
                        &self,
                        cx: &::policy_spi::entities::EvalContext,
                    ) -> ::core::result::Result<::policy_spi::entities::Value, ::policy_spi::__private::Errors> {
                        self.__ext_measure(cx).await.map(::core::convert::Into::into)
                    }
                });
                quote!(<#ty as ::policy_spi::entities::PolicyValueTrait>::KIND)
            }
            (None, Some(expr)) => {
                let kind = Args::ident_of(&expr)
                    .cloned()
                    .ok_or_else(|| syn::Error::new_spanned(&expr, "expected a value kind"))?;
                quote!(::policy_spi::entities::ValueKind::#kind)
            }
            (Some(_), Some(expr)) => {
                return Err(syn::Error::new_spanned(
                    expr,
                    "`kind` or `type Value`, not both",
                ))
            }
            (None, None) => {
                return Err(syn::Error::new_spanned(
                    &item.self_ty,
                    "say what it measures: `type Value = Duration;` in the impl",
                ))
            }
        };
        let list = Names::json_list(&needs);
        filled.push(parse_quote! {
            fn kind(&self) -> ::policy_spi::entities::ValueKind { #kind }
        });
        filled.push(parse_quote! {
            fn needs(&self) -> &'static [::policy_spi::entities::ContextPart] {
                &[#(::policy_spi::entities::ContextPart::#needs),*]
            }
        });
        Ok((filled, quote!({ "kind": #kind, "needs": #list })))
    }

    /// `included_in = "odrl:use"` fills `included_in()`; `family = "governance"` marks a
    /// capability, any other action is a contract one.
    fn action(args: &mut Args) -> syn::Result<(Vec<ImplItem>, TokenStream)> {
        let parent = match args.take("included_in") {
            Some(expr) => Some(Args::string(&expr)?),
            None => None,
        };
        let family = match args.take("family") {
            Some(expr) => Args::string(&expr)?.value(),
            None => "contract".to_string(),
        };
        let variant = match family.as_str() {
            "governance" => quote!(Governance),
            "contract" => quote!(Contract),
            other => {
                return Err(syn::Error::new(
                    proc_macro2::Span::call_site(),
                    format!("family is governance or contract, not {other}"),
                ))
            }
        };
        let (value, detail) = match &parent {
            Some(p) => (quote!(::core::option::Option::Some(#p)), quote!(#p)),
            None => (quote!(::core::option::Option::None), quote!(null)),
        };
        let included: ImplItem = parse_quote! {
            fn included_in(&self) -> ::core::option::Option<&'static str> { #value }
        };
        let kind: ImplItem = parse_quote! {
            fn family(&self) -> ::policy_spi::entities::PolicyFamily {
                ::policy_spi::entities::PolicyFamily::#variant
            }
        };
        Ok((
            vec![included, kind],
            quote!({ "includedIn": #detail, "family": #family }),
        ))
    }

    fn expand(self) -> TokenStream {
        let Self {
            kind,
            key,
            replaces,
            filled,
            moved,
            built,
            details,
            mut item,
        } = self;
        let self_ty = item.self_ty.clone();
        let object = kind.trait_object();
        let slice = kind.slice();
        let description = Names::description(&item.attrs);
        let name = Names::static_ident(&[kind.tag(), &Names::text(&self_ty), &key.value()]);
        let make = if built {
            quote!(<#self_ty>::__ext_build(cx)?)
        } else {
            quote!(<#self_ty as ::core::default::Default>::default())
        };
        item.items.extend(filled);
        let asyncness = matches!(kind, PieceKind::LeftOperand)
            .then(|| quote!(#[::policy_spi::__private::async_trait]));
        let inherent = (!moved.is_empty()).then(|| quote!(impl #self_ty { #(#moved)* }));
        quote! {
            #asyncness
            #item

            #inherent

            #[::policy_spi::__private::linkme::distributed_slice(#slice)]
            #[linkme(crate = ::policy_spi::__private::linkme)]
            #[allow(non_upper_case_globals)]
            static #name: ::policy_spi::__private::NativeDecl<#object> =
                ::policy_spi::__private::NativeDecl {
                    key: #key,
                    crate_name: ::core::env!("CARGO_PKG_NAME"),
                    crate_version: ::core::env!("CARGO_PKG_VERSION"),
                    replaces: #replaces,
                    description: #description,
                    details: || ::policy_spi::__private::serde_json::json!(#details),
                    build: |cx| {
                        let _ = &cx;
                        let piece = #make;
                        ::core::result::Result::Ok(::std::sync::Arc::new(piece) as ::std::sync::Arc<#object>)
                    },
                };
        }
    }

    /// Takes `fn <name>` out of the impl, if it is there.
    pub(crate) fn take_fn(item: &mut ItemImpl, name: &str) -> Option<ImplItemFn> {
        let at = item
            .items
            .iter()
            .position(|i| matches!(i, ImplItem::Fn(f) if f.sig.ident == name))?;
        match item.items.remove(at) {
            ImplItem::Fn(f) => Some(f),
            _ => None,
        }
    }

    /// Takes `type Value = T;` out of the impl, if it is there.
    fn take_value_type(item: &mut ItemImpl) -> Option<Type> {
        let at = item
            .items
            .iter()
            .position(|i| matches!(i, ImplItem::Type(t) if t.ident == "Value"))?;
        match item.items.remove(at) {
            ImplItem::Type(t) => Some(t.ty),
            _ => None,
        }
    }
}
