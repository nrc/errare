use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, Expr, Ident, Index, Result, punctuated::Punctuated};

use super::{
    super::{
        trace::TraceFlags,
        util::{context_ref_tokens, parse_context_ref},
    },
    from_impl,
};

enum FnCallArg {
    Type(syn::Type),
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
        } else if let Some(key) = parse_context_ref(input)? {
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

/// Whether `#[from(tokens)]` is the function-call form: the other forms start with `@` or `.`.
pub(super) fn is_fn_call_tokens(tokens: &proc_macro2::TokenStream) -> bool {
    use proc_macro2::TokenTree;
    match tokens.clone().into_iter().next() {
        Some(TokenTree::Punct(p)) => !matches!(p.as_char(), '@' | '.'),
        Some(_) => true,
        None => false,
    }
}

pub(super) fn build_fn_call_from(
    fc: &FnCallAttrArgs,
    input: &DeriveInput,
    flags: &TraceFlags,
    track: bool,
) -> TokenStream2 {
    let func = &fc.func;
    let types: Vec<&syn::Type> = fc
        .args
        .iter()
        .filter_map(|a| match a {
            FnCallArg::Type(p) => Some(p),
            _ => None,
        })
        .collect();

    let (from_ty, param) = match types.as_slice() {
        [] => (quote! { () }, quote! { _value }),
        [t] => (quote! { #t }, quote! { value }),
        _ => (quote! { (#(#types),*) }, quote! { value }),
    };
    let is_single = types.len() == 1;

    let mut type_idx = 0usize;
    let call_args = fc.args.iter().map(|arg| match arg {
        FnCallArg::Type(_) if is_single => quote! { value },
        FnCallArg::Type(_) => {
            let idx = Index::from(type_idx);
            type_idx += 1;
            quote! { value.#idx }
        }
        FnCallArg::Expr(expr) => quote! { #expr },
        FnCallArg::ContextRef(key) => context_ref_tokens(key),
    });

    let body = quote! { #func(#(#call_args),*) };
    from_impl(input, &from_ty, &param, body, is_single, flags, track)
}
