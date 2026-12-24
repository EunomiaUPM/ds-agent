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

//! `#[dataplane]`: the hooks impl as written, and its spec in the `transfer.dataplane` list.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Expr, ExprArray, ImplItemFn, ItemImpl, LitStr};

use crate::decl::{Args, Names};
use crate::expand::piece::Piece;

/// One tagged data plane, parsed.
pub(crate) struct DataPlaneTag {
    key: LitStr,
    replaces: bool,
    profiles: Vec<syn::Ident>,
    labels: Vec<LitStr>,
    enforces_data_access: bool,
    /// `fn build(cx)`, moved to an inherent impl: the trait impl keeps only the hooks.
    build: Option<ImplItemFn>,
    item: ItemImpl,
}

impl DataPlaneTag {
    pub(crate) fn run(args: TokenStream, item: TokenStream) -> TokenStream {
        let parsed = syn::parse2::<Args>(args)
            .and_then(|args| Ok((args, syn::parse2::<ItemImpl>(item)?)))
            .and_then(|(args, item)| Self::parse(args, item));
        match parsed {
            Ok(tag) => tag.expand(),
            Err(e) => e.into_compile_error(),
        }
    }

    fn parse(mut args: Args, mut item: ItemImpl) -> syn::Result<Self> {
        if item.trait_.is_none() {
            return Err(syn::Error::new_spanned(
                &item.self_ty,
                "#[dataplane] goes on `impl DataPlaneFacadeTrait for ..`",
            ));
        }
        let key = args.key("data plane id")?;
        let replaces = args.replaces()?;
        let profiles = Args::idents(&args.require("profiles", "profiles = [HTTP_PULL]")?)?;
        let labels = match args.take("labels") {
            Some(expr) => Self::strings(&expr)?,
            None => Vec::new(),
        };
        let enforces_data_access = args.flag("enforces_data_access");
        args.finish()?;
        let build = Piece::take_fn(&mut item, "build").map(|mut build| {
            build.sig.ident = format_ident!("__ext_build");
            build
        });
        Ok(Self {
            key,
            replaces,
            profiles,
            labels,
            enforces_data_access,
            build,
            item,
        })
    }

    /// `["a", "b"]` or a single string.
    fn strings(expr: &Expr) -> syn::Result<Vec<LitStr>> {
        match expr {
            Expr::Array(ExprArray { elems, .. }) => elems.iter().map(Args::string).collect(),
            other => Ok(vec![Args::string(other)?]),
        }
    }

    fn expand(self) -> TokenStream {
        let Self {
            key,
            replaces,
            profiles,
            labels,
            enforces_data_access,
            build,
            item,
        } = self;
        let self_ty = item.self_ty.clone();
        let description = Names::description(&item.attrs);
        let name = Names::static_ident(&["dataplane", &Names::text(&self_ty), &key.value()]);
        let inherent = build.as_ref().map(|b| quote!(impl #self_ty { #b }));
        let make = if build.is_some() {
            quote!(<#self_ty>::__ext_build(cx)?)
        } else {
            quote!(<#self_ty as ::core::default::Default>::default())
        };
        let profile_names: Vec<String> = profiles
            .iter()
            .map(|p| p.to_string().to_lowercase().replace('_', "-"))
            .collect();
        quote! {
            #[::dataplane_spi::__private::async_trait]
            #item

            #inherent

            #[::dataplane_spi::__private::linkme::distributed_slice(::dataplane_spi::extensions::DATAPLANES)]
            #[linkme(crate = ::dataplane_spi::__private::linkme)]
            #[allow(non_upper_case_globals)]
            static #name: ::dataplane_spi::extensions::DataPlaneDecl =
                ::dataplane_spi::__private::NativeDecl {
                    key: #key,
                    crate_name: ::core::env!("CARGO_PKG_NAME"),
                    crate_version: ::core::env!("CARGO_PKG_VERSION"),
                    replaces: #replaces,
                    description: #description,
                    details: || ::dataplane_spi::__private::serde_json::json!({
                        "profiles": [#(#profile_names),*],
                        "labels": [#(#labels),*],
                        "enforcesDataAccess": #enforces_data_access,
                    }),
                    build: |_| ::core::result::Result::Ok(::std::sync::Arc::new(
                        ::dataplane_spi::extensions::DataPlaneSpec {
                            profiles: ::std::vec![#(::dataplane_spi::entities::TransferProfile::#profiles),*],
                            labels: ::std::vec![#(::std::string::String::from(#labels)),*],
                            enforces_data_access: #enforces_data_access,
                            build: ::std::sync::Arc::new(|cx| {
                                let _ = &cx;
                                let piece = #make;
                                ::core::result::Result::Ok(::std::sync::Arc::new(piece)
                                    as ::std::sync::Arc<dyn ::dataplane_spi::hooks::DataPlaneFacadeTrait>)
                            }),
                        },
                    )),
                };
        }
    }
}
