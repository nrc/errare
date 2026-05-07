use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, Fields, FieldsNamed, FieldsUnnamed, Ident, Index,
    Meta, Result, Type, punctuated::Punctuated,
};

use super::util::{
    FromDefault, FromDefaultKey, FromDefaultValue, apply_default, unnamed_field_var,
};

// ── fn-call form ──────────────────────────────────────────────────────────────

enum FnCallArg {
    Type(syn::Path),
    Expr(Expr),
}

struct FnCallAttrArgs {
    func: syn::Path,
    args: Vec<FnCallArg>,
}

impl syn::parse::Parse for FnCallArg {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        if input.peek(syn::Token![@]) {
            let _: syn::Token![@] = input.parse()?;
            Ok(FnCallArg::Type(input.parse()?))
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
// Returns false for the defaults/explicit-type form: empty, starts with @,
// starts with a literal (LitInt), or starts with Ident followed by =.
// Operates on the raw token tree to avoid consuming the stream.
fn is_fn_call_tokens(tokens: &proc_macro2::TokenStream) -> bool {
    use proc_macro2::TokenTree;
    let mut iter = tokens.clone().into_iter();
    match iter.next() {
        None => false,
        Some(TokenTree::Punct(p)) if p.as_char() == '@' => false,
        Some(TokenTree::Literal(_)) => false,
        Some(TokenTree::Ident(_)) => !matches!(
            iter.next(),
            Some(TokenTree::Punct(p)) if p.as_char() == '='
        ),
        _ => true,
    }
}

fn get_fn_call_from_attrs(attrs: &[Attribute]) -> Result<Vec<FnCallAttrArgs>> {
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

fn check_no_fn_call_on_variant(attrs: &[Attribute]) -> Result<()> {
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

fn build_fn_call_from(fc: &FnCallAttrArgs, input: &DeriveInput) -> TokenStream2 {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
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
        })
        .collect();

    quote! {
        impl #impl_generics ::core::convert::From<#from_ty> for #name #ty_generics #where_clause {
            fn from(#param: #from_ty) -> Self { #func(#(#call_args),*) }
        }
    }
}

// ── defaults/explicit-type form ───────────────────────────────────────────────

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
    for attr in attrs {
        if !attr.path().is_ident("from") {
            continue;
        }
        let (explicit_type, defaults) = match &attr.meta {
            Meta::Path(_) => (None, vec![]),
            Meta::List(list) => {
                if is_fn_call_tokens(&list.tokens) {
                    continue;
                }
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
        return Ok(Some(FromAttr {
            attr,
            explicit_type,
            defaults,
        }));
    }
    Ok(None)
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
            let defaults_impl = if let Some(from_attr) = get_from_attr(&input.attrs)? {
                let (from_ty, param, body) = if let Some(ty) = &from_attr.explicit_type {
                    build_from_explicit(None, &data.fields, &from_attr.defaults, ty)
                } else {
                    check_no_field_refs(&from_attr.defaults, from_attr.attr)?;
                    build_from(None, &data.fields, &from_attr.defaults, from_attr.attr)?
                };
                quote! {
                    impl #impl_generics ::core::convert::From<#from_ty> for #name #ty_generics #where_clause {
                        fn from(#param: #from_ty) -> Self { #body }
                    }
                }
            } else {
                quote! {}
            };
            let fn_call_impls: TokenStream2 = get_fn_call_from_attrs(&input.attrs)?
                .iter()
                .map(|fc| build_fn_call_from(fc, input))
                .collect();
            Ok(quote! { #defaults_impl #fn_call_impls })
        }
        Data::Enum(data) => {
            let variant_impls: TokenStream2 = data
                .variants
                .iter()
                .map(|v| -> Result<TokenStream2> {
                    check_no_fn_call_on_variant(&v.attrs)?;
                    let Some(from_attr) = get_from_attr(&v.attrs)? else {
                        return Ok(quote! {});
                    };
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
                .collect::<Result<TokenStream2>>()?;
            let fn_call_impls: TokenStream2 = get_fn_call_from_attrs(&input.attrs)?
                .iter()
                .map(|fc| build_fn_call_from(fc, input))
                .collect();
            Ok(quote! { #variant_impls #fn_call_impls })
        }
        Data::Union(_) => Ok(quote! {}),
    }
}
