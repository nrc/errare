use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{
    Attribute, DeriveInput, Error, Expr, Ident, Index, Meta, Result, punctuated::Punctuated,
};

use super::super::{
    trace::{self, ResolvedTrace},
    util::{context_ref_tokens, from_where_clause, with_debug_conversion},
};

enum FnCallArg {
    Type(syn::Path),
    Expr(Expr),
    ContextRef(Ident),
}

pub(super) struct FnCallAttrArgs {
    func: syn::Path,
    args: Vec<FnCallArg>,
}

impl syn::parse::Parse for FnCallArg {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        if input.peek(syn::Token![@]) {
            let _: syn::Token![@] = input.parse()?;
            Ok(FnCallArg::Type(input.parse()?))
        } else if input.peek(syn::Token![*]) && input.peek2(syn::Token![.]) {
            let _: syn::Token![*] = input.parse()?;
            let _: syn::Token![.] = input.parse()?;
            let key: Ident = input.parse()?;
            Ok(FnCallArg::ContextRef(key))
        } else {
            Ok(FnCallArg::Expr(input.parse()?))
        }
    }
}

impl syn::parse::Parse for FnCallAttrArgs {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let func: syn::Path = input.parse()?;
        let inner;
        syn::parenthesized!(inner in input);
        let args = Punctuated::<FnCallArg, syn::Token![,]>::parse_terminated(&inner)?
            .into_iter()
            .collect();
        Ok(FnCallAttrArgs { func, args })
    }
}

// Returns true if the token stream looks like a fn-call form (path + parens).
// With the new syntax, defaults always start with `.` or `@`; only fn-call starts with Ident.
// Operates on the raw token tree to avoid consuming the stream.
pub(super) fn is_fn_call_tokens(tokens: &proc_macro2::TokenStream) -> bool {
    use proc_macro2::TokenTree;
    matches!(tokens.clone().into_iter().next(), Some(TokenTree::Ident(_)))
}

pub(super) fn get_fn_call_from_attrs(attrs: &[Attribute]) -> Result<Vec<FnCallAttrArgs>> {
    let mut result = vec![];
    for attr in attrs {
        if !attr.path().is_ident("from") {
            continue;
        }
        if let Meta::List(list) = &attr.meta
            && is_fn_call_tokens(&list.tokens)
        {
            result.push(list.parse_args::<FnCallAttrArgs>()?);
        }
    }
    Ok(result)
}

pub(super) fn check_no_fn_call_on_variant(attrs: &[Attribute]) -> Result<()> {
    for attr in attrs {
        if !attr.path().is_ident("from") {
            continue;
        }
        if let Meta::List(list) = &attr.meta
            && is_fn_call_tokens(&list.tokens)
        {
            return Err(Error::new_spanned(
                attr,
                "`#[from(fn(...))]` is not allowed on enum variants; place it on the enum itself",
            ));
        }
    }
    Ok(())
}

pub(super) fn build_fn_call_from(
    fc: &FnCallAttrArgs,
    input: &DeriveInput,
    resolved: &ResolvedTrace,
) -> TokenStream2 {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let type_ref = quote! { #name #ty_generics };
    let func = &fc.func;
    let type_count = fc
        .args
        .iter()
        .filter(|a| matches!(a, FnCallArg::Type(_)))
        .count();

    let (from_ty, param) = match type_count {
        0 => (quote! { () }, quote! { _value }),
        1 => {
            let t = fc
                .args
                .iter()
                .find_map(|a| {
                    if let FnCallArg::Type(p) = a {
                        Some(p)
                    } else {
                        None
                    }
                })
                .unwrap();
            (quote! { #t }, quote! { value })
        }
        _ => {
            let types: Vec<_> = fc
                .args
                .iter()
                .filter_map(|a| {
                    if let FnCallArg::Type(p) = a {
                        Some(p)
                    } else {
                        None
                    }
                })
                .collect();
            (quote! { (#(#types),*) }, quote! { value })
        }
    };

    let mut type_idx = 0usize;
    let call_args: Vec<TokenStream2> = fc
        .args
        .iter()
        .map(|arg| match arg {
            FnCallArg::Type(_) => {
                let ts = if type_count == 1 {
                    quote! { value }
                } else {
                    let idx = Index::from(type_idx);
                    quote! { value.#idx }
                };
                type_idx += 1;
                ts
            }
            FnCallArg::Expr(expr) => quote! { #expr },
            FnCallArg::ContextRef(key) => context_ref_tokens(key),
        })
        .collect();

    let body = quote! { #func(#(#call_args),*) };
    if type_count == 1 {
        let wc = from_where_clause(&from_ty, input.generics.where_clause.as_ref());
        let body = with_debug_conversion(body);
        let body = trace::with_trace_from(body, &from_ty, &type_ref, true, resolved);
        quote! {
            impl #impl_generics ::core::convert::From<#from_ty> for #name #ty_generics #wc {
                fn from(#param: #from_ty) -> Self { #body }
            }
        }
    } else {
        let body = trace::with_trace_from(body, &from_ty, &type_ref, false, resolved);
        quote! {
            impl #impl_generics ::core::convert::From<#from_ty> for #name #ty_generics #where_clause {
                fn from(#param: #from_ty) -> Self { #body }
            }
        }
    }
}
