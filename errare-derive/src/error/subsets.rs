use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Data, DeriveInput, Error, Fields, Meta, Result, punctuated::Punctuated};

use super::util::unnamed_field_var;

fn get_subsets_attr(attrs: &[syn::Attribute]) -> Result<Option<Vec<syn::Path>>> {
    let Some(attr) = attrs.iter().find(|a| a.path().is_ident("subsets")) else {
        return Ok(None);
    };
    match &attr.meta {
        Meta::List(list) => {
            let paths =
                list.parse_args_with(Punctuated::<syn::Path, syn::Token![,]>::parse_terminated)?;
            Ok(Some(paths.into_iter().collect()))
        }
        _ => Err(Error::new_spanned(
            attr,
            "expected `#[subsets(TypeA, TypeB, ...)]`",
        )),
    }
}

pub(crate) fn subsets_for(input: &DeriveInput, targets: &[syn::Path]) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    match &input.data {
        Data::Enum(data) => targets
            .iter()
            .map(|target| {
                let arms: Vec<TokenStream2> = data
                    .variants
                    .iter()
                    .map(|v| {
                        let vname = &v.ident;
                        match &v.fields {
                            Fields::Named(named) => {
                                let field_names: Vec<_> = named
                                    .named
                                    .iter()
                                    .map(|f| f.ident.as_ref().unwrap())
                                    .collect();
                                quote! {
                                    #name::#vname { #(#field_names),* } => #target::#vname { #(#field_names),* }
                                }
                            }
                            Fields::Unnamed(unnamed) => {
                                let vars: Vec<_> =
                                    (0..unnamed.unnamed.len()).map(unnamed_field_var).collect();
                                quote! {
                                    #name::#vname(#(#vars),*) => #target::#vname(#(#vars),*)
                                }
                            }
                            Fields::Unit => quote! {
                                #name::#vname => #target::#vname
                            },
                        }
                    })
                    .collect();

                Ok(quote! {
                    impl #impl_generics ::core::convert::From<#name #ty_generics> for #target #where_clause {
                        fn from(value: #name #ty_generics) -> Self {
                            match value {
                                #(#arms,)*
                            }
                        }
                    }
                })
            })
            .collect(),
        Data::Struct(data) => targets
            .iter()
            .map(|target| {
                let field_exprs: Vec<TokenStream2> = match &data.fields {
                    Fields::Named(named) => named
                        .named
                        .iter()
                        .map(|f| {
                            let fname = f.ident.as_ref().unwrap();
                            quote! { value.#fname }
                        })
                        .collect(),
                    Fields::Unnamed(unnamed) => (0..unnamed.unnamed.len())
                        .map(|i| {
                            let idx = syn::Index::from(i);
                            quote! { value.#idx }
                        })
                        .collect(),
                    Fields::Unit => vec![],
                };
                let body = if field_exprs.is_empty() {
                    quote! { Self::#name }
                } else {
                    quote! { Self::#name(#(#field_exprs),*) }
                };
                Ok(quote! {
                    impl #impl_generics ::core::convert::From<#name #ty_generics> for #target #where_clause {
                        fn from(value: #name #ty_generics) -> Self {
                            #body
                        }
                    }
                })
            })
            .collect(),
        Data::Union(_) => unreachable!("subsets cannot be derived for unions"),
    }
}

pub(super) fn subsets_impls(input: &DeriveInput) -> Result<TokenStream2> {
    let Some(targets) = get_subsets_attr(&input.attrs)? else {
        return Ok(quote! {});
    };
    subsets_for(input, &targets)
}
