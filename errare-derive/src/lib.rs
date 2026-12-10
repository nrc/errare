//! Procedural macros for errare; use them through the `errare` crate.
#![warn(missing_docs)]

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, parse_macro_input};

mod display;
mod error;
mod main_;

/// See [`errare::Error`].
#[proc_macro_derive(
    Error,
    attributes(display, noctor, ctor, from, subsets, subset_into, trace)
)]
pub fn derive_error(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input, true)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See [`errare::Display`].
#[proc_macro_derive(Display, attributes(display))]
pub fn derive_display(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input, false)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See [`errare::From`].
#[proc_macro_derive(From, attributes(from, trace))]
pub fn derive_from(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    error::from_impls_derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See [`errare::subsets`].
#[proc_macro_attribute]
pub fn subsets(args: TokenStream, input: TokenStream) -> TokenStream {
    let entries = parse_macro_input!(args with syn::punctuated::Punctuated::<error::SubsetsEntry, syn::Token![,]>::parse_terminated);
    let entries: Vec<error::SubsetsEntry> = entries.into_iter().collect();

    let mut derive_input: DeriveInput = parse_macro_input!(input);

    let from_impls =
        error::subsets_for(&derive_input, &entries).unwrap_or_else(syn::Error::into_compile_error);

    let strip_errors = error::strip_subset_into(&mut derive_input)
        .err()
        .map(syn::Error::into_compile_error);

    quote! {
        #derive_input
        #from_impls
        #strip_errors
    }
    .into()
}

/// See [`errare::main`].
#[proc_macro_attribute]
pub fn main(args: TokenStream, input: TokenStream) -> TokenStream {
    check_no_args(args, "main")
        .and_then(|()| main_::expand(input.into(), false))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// See [`errare::test`].
#[proc_macro_attribute]
pub fn test(args: TokenStream, input: TokenStream) -> TokenStream {
    check_no_args(args, "test")
        .and_then(|()| main_::expand(input.into(), true))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn check_no_args(args: TokenStream, name: &str) -> syn::Result<()> {
    let args = TokenStream2::from(args);
    if args.is_empty() {
        Ok(())
    } else {
        Err(syn::Error::new_spanned(
            args,
            format!("`#[errare::{name}]` takes no arguments"),
        ))
    }
}

fn expand(input: DeriveInput, with_error_impl: bool) -> syn::Result<TokenStream2> {
    let display = display::expand(&input)?;
    let error = with_error_impl.then(|| error::expand(&input)).transpose()?;
    Ok(quote! { #display #error })
}
