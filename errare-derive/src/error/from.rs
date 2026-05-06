use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, Fields, FieldsNamed, FieldsUnnamed, Ident, Index,
    Meta, Result, Type, punctuated::Punctuated,
};

use super::util::{
    FromDefault, FromDefaultKey, FromDefaultValue, apply_default, unnamed_field_var,
};

struct FromAttrArgs {
    explicit_type: Option<syn::Path>,
    defaults: Vec<FromDefault>,
}

impl syn::parse::Parse for FromAttrArgs {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let explicit_type = if input.peek(syn::Token![@]) {
            let _: syn::Token![@] = input.parse()?;
            let path: syn::Path = input.parse()?;
            if input.peek(syn::Token![,]) {
                let _: syn::Token![,] = input.parse()?;
            }
            Some(path)
        } else {
            None
        };
        let defaults = if input.is_empty() {
            vec![]
        } else {
            Punctuated::<FromDefault, syn::Token![,]>::parse_terminated(input)?
                .into_iter()
                .collect()
        };
        Ok(FromAttrArgs {
            explicit_type,
            defaults,
        })
    }
}

struct FromAttr<'a> {
    attr: &'a Attribute,
    explicit_type: Option<syn::Path>,
    defaults: Vec<FromDefault>,
}

fn get_from_attr(attrs: &[Attribute]) -> Result<Option<FromAttr<'_>>> {
    let Some(attr) = attrs.iter().find(|a| a.path().is_ident("from")) else {
        return Ok(None);
    };
    let (explicit_type, defaults) = match &attr.meta {
        Meta::Path(_) => (None, vec![]),
        Meta::List(list) => {
            let args = list.parse_args::<FromAttrArgs>()?;
            (args.explicit_type, args.defaults)
        }
        Meta::NameValue(_) => {
            return Err(Error::new_spanned(
                attr,
                "expected `#[from]` or `#[from(...)]`",
            ));
        }
    };
    Ok(Some(FromAttr {
        attr,
        explicit_type,
        defaults,
    }))
}

// Named fields: infer From type from non-defaulted fields; value is destructured by name.
fn named_from_parts(
    named: &FieldsNamed,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, Vec<TokenStream2>)> {
    let from_fields: Vec<_> = named
        .named
        .iter()
        .filter(|f| {
            defaults
                .iter()
                .all(|d| d.for_name(f.ident.as_ref().unwrap()).is_none())
        })
        .collect();

    let (from_type, param) = match from_fields.len() {
        0 => {
            return Err(Error::new_spanned(
                attr,
                "#[from] requires at least one field without a default",
            ));
        }
        1 => {
            let ty = &from_fields[0].ty;
            (quote! { #ty }, quote! { value })
        }
        _ => {
            let ftypes: Vec<_> = from_fields.iter().map(|f| &f.ty).collect();
            let fnames: Vec<_> = from_fields
                .iter()
                .map(|f| f.ident.as_ref().unwrap())
                .collect();
            (quote! { (#(#ftypes),*) }, quote! { (#(#fnames),*) })
        }
    };

    let is_single = from_fields.len() == 1;
    let inits: Vec<TokenStream2> = named
        .named
        .iter()
        .map(|f| {
            let fname = f.ident.as_ref().unwrap();
            let ty = &f.ty;
            if let Some(expr) = defaults.iter().find_map(|d| d.for_name(fname)) {
                let init = apply_default(expr, ty);
                quote! { #fname: #init }
            } else if is_single {
                quote! { #fname: value }
            } else {
                quote! { #fname }
            }
        })
        .collect();

    Ok((from_type, param, inits))
}

// Unnamed fields: infer From type from non-defaulted fields; value is destructured positionally.
fn unnamed_from_parts(
    unnamed: &FieldsUnnamed,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, Vec<TokenStream2>)> {
    let mut from_counter = 0usize;
    let field_data: Vec<(Option<Ident>, Option<&Expr>, &Type)> = unnamed
        .unnamed
        .iter()
        .enumerate()
        .map(|(i, f)| {
            if let Some(expr) = defaults.iter().find_map(|d| d.for_index(i)) {
                (None, Some(expr), &f.ty)
            } else {
                let var = unnamed_field_var(from_counter);
                from_counter += 1;
                (Some(var), None, &f.ty)
            }
        })
        .collect();

    let from_fields: Vec<(&Ident, &Type)> = field_data
        .iter()
        .filter_map(|(var, _, ty)| var.as_ref().map(|v| (v, *ty)))
        .collect();

    let (from_type, param) = match from_fields.len() {
        0 => {
            return Err(Error::new_spanned(
                attr,
                "#[from] requires at least one field without a default",
            ));
        }
        1 => {
            let ty = from_fields[0].1;
            (quote! { #ty }, quote! { value })
        }
        _ => {
            let ftypes: Vec<_> = from_fields.iter().map(|(_, ty)| ty).collect();
            let fvars: Vec<_> = from_fields.iter().map(|(v, _)| v).collect();
            (quote! { (#(#ftypes),*) }, quote! { (#(#fvars),*) })
        }
    };

    let is_single = from_fields.len() == 1;
    let exprs: Vec<TokenStream2> = field_data
        .iter()
        .map(|(var, default_expr, ty)| {
            if let Some(expr) = default_expr {
                apply_default(expr, ty)
            } else if is_single {
                quote! { value }
            } else {
                let v = var.as_ref().unwrap();
                quote! { #v }
            }
        })
        .collect();

    Ok((from_type, param, exprs))
}

fn build_from(
    vname: Option<&Ident>,
    fields: &Fields,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, TokenStream2)> {
    let prefix = match vname {
        None => quote! { Self },
        Some(v) => quote! { Self::#v },
    };
    match fields {
        Fields::Named(named) => {
            let (from_type, param, inits) = named_from_parts(named, defaults, attr)?;
            Ok((from_type, param, quote! { #prefix { #(#inits),* } }))
        }
        Fields::Unnamed(unnamed) => {
            let (from_type, param, exprs) = unnamed_from_parts(unnamed, defaults, attr)?;
            Ok((from_type, param, quote! { #prefix(#(#exprs),*) }))
        }
        Fields::Unit => Err(Error::new_spanned(
            attr,
            "#[from] requires at least one field",
        )),
    }
}

fn field_key_access(key: &FromDefaultKey) -> TokenStream2 {
    match key {
        FromDefaultKey::Named(n) => quote! { #n },
        FromDefaultKey::Index(i) => {
            let idx = Index::from(*i);
            quote! { #idx }
        }
    }
}

// @Type: named fields access value.field_name, or value.b when a = @b is given.
fn named_from_parts_explicit(named: &FieldsNamed, defaults: &[FromDefault]) -> Vec<TokenStream2> {
    named
        .named
        .iter()
        .map(|f| {
            let fname = f.ident.as_ref().unwrap();
            match defaults.iter().find_map(|d| d.value_for_name(fname)) {
                Some(FromDefaultValue::Expr(expr)) => {
                    let init = apply_default(expr, &f.ty);
                    quote! { #fname: #init }
                }
                Some(FromDefaultValue::FieldRef(key)) => {
                    let acc = field_key_access(key);
                    quote! { #fname: value.#acc }
                }
                None => quote! { #fname: value.#fname },
            }
        })
        .collect()
}

// @Type: unnamed fields access value.0, value.1, ... for auto-assigned fields;
// expr defaults and field refs are handled explicitly and don't advance the counter.
fn unnamed_from_parts_explicit(
    unnamed: &FieldsUnnamed,
    defaults: &[FromDefault],
) -> Vec<TokenStream2> {
    let mut counter = 0usize;
    unnamed
        .unnamed
        .iter()
        .enumerate()
        .map(
            |(i, f)| match defaults.iter().find_map(|d| d.value_for_index(i)) {
                Some(FromDefaultValue::Expr(expr)) => apply_default(expr, &f.ty),
                Some(FromDefaultValue::FieldRef(key)) => {
                    let acc = field_key_access(key);
                    quote! { value.#acc }
                }
                None => {
                    let idx = Index::from(counter);
                    counter += 1;
                    quote! { value.#idx }
                }
            },
        )
        .collect()
}

// A field "reads input" unless it has an Expr default; FieldRef entries and unmapped fields
// both read from `value`, so the parameter should be named `value` not `_value`.
fn has_non_defaulted_fields(fields: &Fields, defaults: &[FromDefault]) -> bool {
    match fields {
        Fields::Unit => false,
        Fields::Named(named) => named.named.iter().any(|f| {
            !matches!(
                defaults
                    .iter()
                    .find_map(|d| d.value_for_name(f.ident.as_ref().unwrap())),
                Some(FromDefaultValue::Expr(_))
            )
        }),
        Fields::Unnamed(unnamed) => unnamed.unnamed.iter().enumerate().any(|(i, _)| {
            !matches!(
                defaults.iter().find_map(|d| d.value_for_index(i)),
                Some(FromDefaultValue::Expr(_))
            )
        }),
    }
}

fn build_from_explicit(
    vname: Option<&Ident>,
    fields: &Fields,
    defaults: &[FromDefault],
    explicit_ty: &syn::Path,
) -> (TokenStream2, TokenStream2, TokenStream2) {
    let prefix = match vname {
        None => quote! { Self },
        Some(v) => quote! { Self::#v },
    };
    let body = match fields {
        Fields::Named(named) => {
            let inits = named_from_parts_explicit(named, defaults);
            quote! { #prefix { #(#inits),* } }
        }
        Fields::Unnamed(unnamed) => {
            let exprs = unnamed_from_parts_explicit(unnamed, defaults);
            quote! { #prefix(#(#exprs),*) }
        }
        Fields::Unit => prefix,
    };
    let param = if has_non_defaulted_fields(fields, defaults) {
        quote! { value }
    } else {
        quote! { _value }
    };
    (quote! { #explicit_ty }, param, body)
}

fn check_no_field_refs(defaults: &[FromDefault], attr: &Attribute) -> Result<()> {
    for d in defaults {
        if matches!(d.value, FromDefaultValue::FieldRef(_)) {
            return Err(Error::new_spanned(
                attr,
                "`a = @b` field references are only valid with `#[from(@Type, ...)]`",
            ));
        }
    }
    Ok(())
}

pub(super) fn from_impls(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    match &input.data {
        Data::Struct(data) => {
            let Some(from_attr) = get_from_attr(&input.attrs)? else {
                return Ok(quote! {});
            };
            let (from_ty, param, body) = if let Some(ty) = &from_attr.explicit_type {
                build_from_explicit(None, &data.fields, &from_attr.defaults, ty)
            } else {
                check_no_field_refs(&from_attr.defaults, from_attr.attr)?;
                build_from(None, &data.fields, &from_attr.defaults, from_attr.attr)?
            };
            Ok(quote! {
                impl #impl_generics ::core::convert::From<#from_ty> for #name #ty_generics #where_clause {
                    fn from(#param: #from_ty) -> Self { #body }
                }
            })
        }
        Data::Enum(data) => data
            .variants
            .iter()
            .filter_map(|v| {
                get_from_attr(&v.attrs)
                    .map(|opt| opt.map(|fa| (v, fa)))
                    .transpose()
            })
            .map(|r| {
                let (v, from_attr) = r?;
                let vname = &v.ident;
                let (from_ty, param, body) = if let Some(ty) = &from_attr.explicit_type {
                    build_from_explicit(Some(vname), &v.fields, &from_attr.defaults, ty)
                } else {
                    check_no_field_refs(&from_attr.defaults, from_attr.attr)?;
                    build_from(Some(vname), &v.fields, &from_attr.defaults, from_attr.attr)?
                };
                Ok(quote! {
                    impl #impl_generics ::core::convert::From<#from_ty> for #name #ty_generics #where_clause {
                        fn from(#param: #from_ty) -> Self { #body }
                    }
                })
            })
            .collect(),
        Data::Union(_) => Ok(quote! {}),
    }
}
