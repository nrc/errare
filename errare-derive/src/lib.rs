use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, parse_macro_input};

mod display;
mod error;

/// Derive macro generating an impl of `core::fmt::Display`.
#[proc_macro_derive(Display, attributes(display))]
pub fn derive_display(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input, false)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derive macro generating impls of `core::fmt::Display` and `core::error::Error`.
#[proc_macro_derive(Error, attributes(display))]
pub fn derive_error(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input, true)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand(input: DeriveInput, with_error_impl: bool) -> syn::Result<TokenStream2> {
    let display = display::expand(&input)?;
    let error = with_error_impl.then(|| error::expand(&input));
    Ok(quote! { #display #error })
}
