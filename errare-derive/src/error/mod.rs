use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, Result};

mod ctor;
mod from;
mod subsets;
pub(crate) mod trace;
mod util;

pub(crate) use subsets::{SubsetsEntry, strip_subset_into, subsets_for};

pub(crate) fn from_impls_derive(input: &DeriveInput) -> Result<TokenStream2> {
    let item_trace = trace::parse_trace_attrs(&input.attrs)?;
    from::from_impls_with_trace(input, &item_trace)
}

pub fn expand(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let item_trace = trace::parse_trace_attrs(&input.attrs)?;
    let ctor = ctor::ctor_impl(input, &item_trace)?;
    let from = from::from_impls_with_trace(input, &item_trace)?;
    let subsets = subsets::subsets_impls(input)?;
    let drop_impl = trace::drop_impl_for(input, &item_trace)?;
    Ok(quote! {
        impl #impl_generics ::core::error::Error for #name #ty_generics #where_clause {}
        #ctor
        #from
        #subsets
        #drop_impl
    })
}
