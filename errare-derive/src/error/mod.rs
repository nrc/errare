use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, Result};

mod ctor;
mod from;
mod subsets;
mod util;

pub(crate) use from::from_impls;
pub(crate) use subsets::{SubsetsEntry, strip_subset_into, subsets_for};

pub fn expand(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let ctor = ctor::ctor_impl(input)?;
    let from = from::from_impls(input)?;
    let subsets = subsets::subsets_impls(input)?;
    Ok(quote! {
        impl #impl_generics ::core::error::Error for #name #ty_generics #where_clause {}
        #ctor
        #from
        #subsets
    })
}
