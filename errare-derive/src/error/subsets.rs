use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{
    Data, DeriveInput, Error, Expr, Fields, Ident, LitInt, Meta, Result, punctuated::Punctuated,
};

use super::util::{FromDefaultKey, unnamed_field_var};

// ── subset_into attribute ─────────────────────────────────────────────────────

/// One argument in a `#[subset_into(Variant(...))]` list.
/// `.N` or `.field` is a field reference (replaced by the bound var with `.into()`);
/// anything else is a verbatim expression.
pub(crate) enum SubsetIntoArg {
    FieldRef(FromDefaultKey),
    Expr(Expr),
}

impl syn::parse::Parse for SubsetIntoArg {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        if input.peek(syn::Token![.]) {
            let _: syn::Token![.] = input.parse()?;
            let key = if input.peek(LitInt) {
                let lit: LitInt = input.parse()?;
                FromDefaultKey::Index(lit.base10_parse()?)
            } else {
                FromDefaultKey::Named(input.parse()?)
            };
            Ok(SubsetIntoArg::FieldRef(key))
        } else {
            Ok(SubsetIntoArg::Expr(input.parse()?))
        }
    }
}

/// The fields part of a `#[subset_into(Variant...)]` argument.
pub(crate) enum SubsetIntoFields {
    Unit,
    Tuple(Vec<SubsetIntoArg>),
    Named(Vec<(Ident, SubsetIntoArg)>),
}

/// Parsed content of a `#[subset_into(Variant)]`, `#[subset_into(Variant(expr, ...))]`,
/// or `#[subset_into(Variant { field: expr, ... })]` argument.
pub(crate) struct SubsetIntoTarget {
    pub(crate) variant: Ident,
    pub(crate) fields: SubsetIntoFields,
}

struct NamedField {
    name: Ident,
    value: SubsetIntoArg,
}

impl syn::parse::Parse for NamedField {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let name: Ident = input.parse()?;
        let _: syn::Token![:] = input.parse()?;
        let value: SubsetIntoArg = input.parse()?;
        Ok(NamedField { name, value })
    }
}

impl syn::parse::Parse for SubsetIntoTarget {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let variant: Ident = input.parse()?;
        let fields = if input.peek(syn::token::Paren) {
            let inner;
            syn::parenthesized!(inner in input);
            let args = Punctuated::<SubsetIntoArg, syn::Token![,]>::parse_terminated(&inner)?
                .into_iter()
                .collect();
            SubsetIntoFields::Tuple(args)
        } else if input.peek(syn::token::Brace) {
            let inner;
            syn::braced!(inner in input);
            let named = Punctuated::<NamedField, syn::Token![,]>::parse_terminated(&inner)?
                .into_iter()
                .map(|f| (f.name, f.value))
                .collect();
            SubsetIntoFields::Named(named)
        } else {
            SubsetIntoFields::Unit
        };
        Ok(SubsetIntoTarget { variant, fields })
    }
}

fn emit_arg(arg: &SubsetIntoArg) -> TokenStream2 {
    match arg {
        SubsetIntoArg::FieldRef(FromDefaultKey::Index(i)) => {
            let var = unnamed_field_var(*i);
            quote! { #var.into() }
        }
        SubsetIntoArg::FieldRef(FromDefaultKey::Named(name)) => quote! { #name.into() },
        SubsetIntoArg::Expr(expr) => quote! { #expr },
    }
}

/// Returns `Ok(Some(target))` if the attr is `#[subset_into(Variant...)]`,
/// `Ok(None)` if it is bare `#[subset_into]`, or an error for invalid syntax.
fn parse_subset_into_attr(attr: &syn::Attribute) -> Result<Option<SubsetIntoTarget>> {
    match &attr.meta {
        Meta::Path(_) => Ok(None),
        Meta::List(list) => Ok(Some(list.parse_args::<SubsetIntoTarget>()?)),
        Meta::NameValue(_) => Err(Error::new_spanned(
            attr,
            "expected `#[subset_into]` or `#[subset_into(Variant(...))]`",
        )),
    }
}

/// Returns the first `#[subset_into]` on `attrs`, or `None` if absent.
fn get_subset_into(attrs: &[syn::Attribute]) -> Result<Option<SubsetIntoTarget>> {
    for attr in attrs {
        if !attr.path().is_ident("subset_into") {
            continue;
        }
        return parse_subset_into_attr(attr);
    }
    Ok(None)
}

/// Generates a match arm for one source variant using an explicit `#[subset_into]` target.
///
/// Source fields are bound by name / positional var so exprs in `si.fields` can reference them.
/// `SubsetIntoFields::Unit` means "forward source fields unchanged" (rename only).
fn subset_into_arm(
    name: &Ident,
    target: &syn::Path,
    vname: &Ident,
    v_fields: &Fields,
    si: &SubsetIntoTarget,
) -> TokenStream2 {
    let target_vname = &si.variant;

    let bind_pat = match v_fields {
        Fields::Named(named) => {
            let fnames: Vec<_> = named
                .named
                .iter()
                .map(|f| f.ident.as_ref().unwrap())
                .collect();
            quote! { { #(#fnames),* } }
        }
        Fields::Unnamed(unnamed) => {
            let vars: Vec<_> = (0..unnamed.unnamed.len()).map(unnamed_field_var).collect();
            quote! { (#(#vars),*) }
        }
        Fields::Unit => quote! {},
    };

    let construct = match &si.fields {
        SubsetIntoFields::Unit => match v_fields {
            Fields::Named(named) => {
                let fnames: Vec<_> = named
                    .named
                    .iter()
                    .map(|f| f.ident.as_ref().unwrap())
                    .collect();
                quote! { #target::#target_vname { #(#fnames: #fnames.into()),* } }
            }
            Fields::Unnamed(unnamed) => {
                let vars: Vec<_> = (0..unnamed.unnamed.len()).map(unnamed_field_var).collect();
                quote! { #target::#target_vname(#(#vars.into()),*) }
            }
            Fields::Unit => quote! { #target::#target_vname },
        },
        SubsetIntoFields::Tuple(args) => {
            let emitted: Vec<_> = args.iter().map(emit_arg).collect();
            quote! { #target::#target_vname(#(#emitted),*) }
        }
        SubsetIntoFields::Named(fields) => {
            let names: Vec<_> = fields.iter().map(|(n, _)| n).collect();
            let emitted: Vec<_> = fields.iter().map(|(_, v)| emit_arg(v)).collect();
            quote! { #target::#target_vname { #(#names: #emitted),* } }
        }
    };

    quote! { #name::#vname #bind_pat => #construct }
}

/// Strips all `#[subset_into]` attrs from enum variant attrs, parsing and validating each one.
/// Returns an error if any attr has invalid syntax.
pub(crate) fn strip_subset_into(input: &mut DeriveInput) -> Result<()> {
    let Data::Enum(data) = &mut input.data else {
        return Ok(());
    };
    let mut error: Option<syn::Error> = None;
    for variant in &mut data.variants {
        variant.attrs.retain(|attr| {
            if !attr.path().is_ident("subset_into") {
                return true;
            }
            if let Err(e) = parse_subset_into_attr(attr) {
                match error.as_mut() {
                    Some(existing) => existing.combine(e),
                    None => error = Some(e),
                }
            }
            false
        });
    }
    match error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

// ── subsets attribute ─────────────────────────────────────────────────────────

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
                let arms: Result<Vec<TokenStream2>> = data
                    .variants
                    .iter()
                    .map(|v| {
                        let vname = &v.ident;
                        let arm = match get_subset_into(&v.attrs)? {
                            Some(si) => subset_into_arm(name, target, vname, &v.fields, &si),
                            None => match &v.fields {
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
                            },
                        };
                        Ok(arm)
                    })
                    .collect();
                let arms = arms?;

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
