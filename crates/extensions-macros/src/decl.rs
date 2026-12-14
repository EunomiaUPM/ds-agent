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

//! Shared parsing of tag arguments: the keys, `name = value` pairs and bare flags.

use proc_macro2::{Span, TokenStream};
use quote::{quote, ToTokens};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, ExprArray, ExprLit, ExprPath, Ident, Lit, LitStr, Token};

/// One argument of a tag.
enum Arg {
    Key(LitStr),
    Pair(Ident, Expr),
    Flag(Ident),
}

impl Parse for Arg {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        if input.peek(LitStr) {
            return Ok(Self::Key(input.parse()?));
        }
        let name: Ident = input.parse()?;
        if input.peek(Token![=]) {
            input.parse::<Token![=]>()?;
            return Ok(Self::Pair(name, input.parse()?));
        }
        Ok(Self::Flag(name))
    }
}

/// The arguments of a tag; each one taken is removed, and leftovers are an error.
pub(crate) struct Args {
    keys: Vec<LitStr>,
    pairs: Vec<(Ident, Expr)>,
    flags: Vec<Ident>,
}

impl Parse for Args {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut args = Self {
            keys: Vec::new(),
            pairs: Vec::new(),
            flags: Vec::new(),
        };
        for arg in Punctuated::<Arg, Token![,]>::parse_terminated(input)? {
            match arg {
                Arg::Key(k) => args.keys.push(k),
                Arg::Pair(n, v) => args.pairs.push((n, v)),
                Arg::Flag(f) => args.flags.push(f),
            }
        }
        Ok(args)
    }
}

impl Args {
    /// The quoted keys, at least one.
    pub(crate) fn keys(&mut self, what: &str) -> syn::Result<Vec<LitStr>> {
        if self.keys.is_empty() {
            return Err(syn::Error::new(
                Span::call_site(),
                format!("expected the {what} as a string first, like #[tag(\"odrl:lt\", ..)]"),
            ));
        }
        Ok(std::mem::take(&mut self.keys))
    }

    /// Exactly one quoted key.
    pub(crate) fn key(&mut self, what: &str) -> syn::Result<LitStr> {
        let mut keys = self.keys(what)?;
        if keys.len() > 1 {
            return Err(syn::Error::new(
                keys[1].span(),
                format!("only one {what} here"),
            ));
        }
        Ok(keys.remove(0))
    }

    pub(crate) fn take(&mut self, name: &str) -> Option<Expr> {
        let at = self.pairs.iter().position(|(n, _)| n == name)?;
        Some(self.pairs.remove(at).1)
    }

    pub(crate) fn require(&mut self, name: &str, example: &str) -> syn::Result<Expr> {
        self.take(name).ok_or_else(|| {
            syn::Error::new(
                Span::call_site(),
                format!("missing `{name} = ..`, like `{example}`"),
            )
        })
    }

    pub(crate) fn flag(&mut self, name: &str) -> bool {
        match self.flags.iter().position(|f| f == name) {
            Some(at) => {
                self.flags.remove(at);
                true
            }
            None => false,
        }
    }

    /// `replaces = core` is the only form: a package says which core piece it takes over.
    pub(crate) fn replaces(&mut self) -> syn::Result<bool> {
        match self.take("replaces") {
            None => Ok(false),
            Some(expr) if Self::ident_of(&expr).is_some_and(|i| i == "core") => Ok(true),
            Some(expr) => Err(syn::Error::new_spanned(
                expr,
                "only `replaces = core` is allowed",
            )),
        }
    }

    /// Fails on anything the tag did not use.
    pub(crate) fn finish(self) -> syn::Result<()> {
        if let Some(k) = self.keys.first() {
            return Err(syn::Error::new(k.span(), "unexpected string here"));
        }
        if let Some((n, _)) = self.pairs.first() {
            return Err(syn::Error::new(n.span(), format!("unknown argument `{n}`")));
        }
        if let Some(f) = self.flags.first() {
            return Err(syn::Error::new(f.span(), format!("unknown flag `{f}`")));
        }
        Ok(())
    }

    /// The single identifier an expression is, such as `Domain` or `core`.
    pub(crate) fn ident_of(expr: &Expr) -> Option<&Ident> {
        match expr {
            Expr::Path(ExprPath {
                path, qself: None, ..
            }) => path.get_ident(),
            _ => None,
        }
    }

    /// One identifier or a `[A, B]` list of them.
    pub(crate) fn idents(expr: &Expr) -> syn::Result<Vec<Ident>> {
        let items: Vec<&Expr> = match expr {
            Expr::Array(ExprArray { elems, .. }) => elems.iter().collect(),
            other => vec![other],
        };
        items
            .into_iter()
            .map(|e| {
                Self::ident_of(e)
                    .cloned()
                    .ok_or_else(|| syn::Error::new_spanned(e, "expected a name"))
            })
            .collect()
    }

    pub(crate) fn string(expr: &Expr) -> syn::Result<LitStr> {
        match expr {
            Expr::Lit(ExprLit {
                lit: Lit::Str(s), ..
            }) => Ok(s.clone()),
            other => Err(syn::Error::new_spanned(other, "expected a string")),
        }
    }
}

/// Naming helpers shared by every tag.
pub(crate) struct Names;

impl Names {
    /// The first paragraph of the doc comments, for the catalogue.
    pub(crate) fn description(attrs: &[Attribute]) -> String {
        let mut lines = Vec::new();
        for attr in attrs.iter().filter(|a| a.path().is_ident("doc")) {
            if let syn::Meta::NameValue(nv) = &attr.meta {
                if let Expr::Lit(ExprLit {
                    lit: Lit::Str(s), ..
                }) = &nv.value
                {
                    let line = s.value().trim().to_string();
                    if line.is_empty() && !lines.is_empty() {
                        break;
                    }
                    if !line.is_empty() {
                        lines.push(line);
                    }
                }
            }
        }
        lines.join(" ")
    }

    /// An identifier for a generated static, unique per point, type and key.
    pub(crate) fn static_ident(parts: &[&str]) -> Ident {
        let raw: String = parts
            .iter()
            .map(|p| {
                p.chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("_");
        Ident::new(&format!("__EXT_{}", raw.to_uppercase()), Span::call_site())
    }

    /// `DateTime` -> `DATE_TIME`, for the constants of value kinds.
    pub(crate) fn screaming(ident: &Ident) -> Ident {
        let mut out = String::new();
        for (i, c) in ident.to_string().chars().enumerate() {
            if c.is_uppercase() && i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_uppercase());
        }
        Ident::new(&out, ident.span())
    }

    /// The tokens of a type, spaces removed, for names and messages.
    pub(crate) fn text(tokens: &impl ToTokens) -> String {
        tokens.to_token_stream().to_string().replace(' ', "")
    }

    /// The `[..]` of names as JSON strings, for the catalogue details.
    pub(crate) fn json_list(idents: &[Ident]) -> TokenStream {
        let names = idents.iter().map(|i| i.to_string());
        quote!([#(#names),*])
    }
}
