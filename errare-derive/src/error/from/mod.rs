mod fn_call;

use fn_call::{
    build_fn_call_from, check_no_fn_call_on_variant, get_fn_call_from_attrs, is_fn_call_tokens,
};
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{
    Attribute, Data, DeriveInput, Error, Fields, FieldsNamed, FieldsUnnamed, Ident, Index, Meta,
    Result, Type, punctuated::Punctuated,
};

use super::{
    trace::{self, ResolvedTrace, TraceFlags, TraceMode},
    util::{
        FromDefault, FromDefaultKey, FromDefaultValue, apply_default, context_ref_tokens,
        from_where_clause, self_prefix, unnamed_field_var, with_debug_conversion,
    },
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

fn named_from_parts(
    named: &FieldsNamed,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, Vec<TokenStream2>, bool)> {
    let from_fields: Vec<_> = named
        .named
        .iter()
        .filter(|f| {
            let fname = f.ident.as_ref().unwrap();
            !matches!(
                defaults.iter().find_map(|d| d.value_for_name(fname)),
                Some(FromDefaultValue::Expr(_) | FromDefaultValue::ContextRef(_))
            )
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
            match defaults.iter().find_map(|d| d.value_for_name(fname)) {
                Some(FromDefaultValue::Expr(expr)) => {
                    let init = apply_default(expr, ty);
                    quote! { #fname: #init }
                }
                Some(FromDefaultValue::ContextRef(key)) => {
                    let ctx = context_ref_tokens(key);
                    quote! { #fname: #ctx }
                }
                _ => {
                    if is_single {
                        quote! { #fname: value }
                    } else {
                        quote! { #fname }
                    }
                }
            }
        })
        .collect();

    Ok((from_type, param, inits, is_single))
}

fn unnamed_from_parts(
    unnamed: &FieldsUnnamed,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, Vec<TokenStream2>, bool)> {
    let mut from_counter = 0usize;
    let field_data: Vec<(Option<Ident>, Option<TokenStream2>, &Type)> = unnamed
        .unnamed
        .iter()
        .enumerate()
        .map(
            |(i, f)| match defaults.iter().find_map(|d| d.value_for_index(i)) {
                Some(FromDefaultValue::Expr(expr)) => {
                    (None, Some(apply_default(expr, &f.ty)), &f.ty)
                }
                Some(FromDefaultValue::ContextRef(key)) => {
                    (None, Some(context_ref_tokens(key)), &f.ty)
                }
                _ => {
                    let var = unnamed_field_var(from_counter);
                    from_counter += 1;
                    (Some(var), None, &f.ty)
                }
            },
        )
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
        .map(|(var, default_tokens, _ty)| {
            if let Some(ts) = default_tokens {
                ts.clone()
            } else if is_single {
                quote! { value }
            } else {
                let v = var.as_ref().unwrap();
                quote! { #v }
            }
        })
        .collect();

    Ok((from_type, param, exprs, is_single))
}

fn build_from(
    vname: Option<&Ident>,
    fields: &Fields,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, TokenStream2, bool)> {
    let prefix = self_prefix(vname);
    match fields {
        Fields::Named(named) => {
            let (from_type, param, inits, is_single) = named_from_parts(named, defaults, attr)?;
            Ok((
                from_type,
                param,
                quote! { #prefix { #(#inits),* } },
                is_single,
            ))
        }
        Fields::Unnamed(unnamed) => {
            let (from_type, param, exprs, is_single) = unnamed_from_parts(unnamed, defaults, attr)?;
            Ok((from_type, param, quote! { #prefix(#(#exprs),*) }, is_single))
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
                Some(FromDefaultValue::ContextRef(key)) => {
                    let ctx = context_ref_tokens(key);
                    quote! { #fname: #ctx }
                }
                None => quote! { #fname: value.#fname },
            }
        })
        .collect()
}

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
                Some(FromDefaultValue::ContextRef(key)) => context_ref_tokens(key),
                None => {
                    let idx = Index::from(counter);
                    counter += 1;
                    quote! { value.#idx }
                }
            },
        )
        .collect()
}

fn build_from_explicit(
    vname: Option<&Ident>,
    fields: &Fields,
    defaults: &[FromDefault],
    explicit_ty: &syn::Path,
) -> (TokenStream2, TokenStream2, TokenStream2, bool) {
    let prefix = self_prefix(vname);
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
    (quote! { #explicit_ty }, quote! { value }, body, true)
}

fn check_no_field_refs(defaults: &[FromDefault], attr: &Attribute) -> Result<()> {
    for d in defaults {
        if matches!(d.value, FromDefaultValue::FieldRef(_)) {
            return Err(Error::new_spanned(
                attr,
                "`a = @.b` field references are only valid with `#[from(@Type, ...)]`",
            ));
        }
    }
    Ok(())
}

fn from_resolved(from_attr: &FromAttr<'_>, resolved: &ResolvedTrace) -> ResolvedTrace {
    let is_bare = from_attr.explicit_type.is_none() && from_attr.defaults.is_empty();
    if is_bare && resolved.mode.is_none() && !resolved.on_drop && !resolved.no_from {
        ResolvedTrace {
            mode: Some(TraceMode::No),
            ..resolved.clone()
        }
    } else {
        resolved.clone()
    }
}

fn build_one(
    input: &DeriveInput,
    vname: Option<&Ident>,
    fields: &Fields,
    from_attr: &FromAttr<'_>,
    resolved: &ResolvedTrace,
) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, _) = input.generics.split_for_impl();
    let type_ref = quote! { #name #ty_generics };
    let (from_ty, param, body, is_single) = if let Some(ty) = &from_attr.explicit_type {
        build_from_explicit(vname, fields, &from_attr.defaults, ty)
    } else {
        check_no_field_refs(&from_attr.defaults, from_attr.attr)?;
        build_from(vname, fields, &from_attr.defaults, from_attr.attr)?
    };
    let adj = from_resolved(from_attr, resolved);
    let (body, where_clause) = if is_single {
        let wc = from_where_clause(&from_ty, input.generics.where_clause.as_ref());
        let body = with_debug_conversion(body);
        let body = trace::with_trace_from(body, &from_ty, &type_ref, true, &adj);
        (body, wc)
    } else {
        let (_, _, wc) = input.generics.split_for_impl();
        let body = trace::with_trace_from(body, &from_ty, &type_ref, false, &adj);
        (body, quote! { #wc })
    };
    Ok(quote! {
        impl #impl_generics ::core::convert::From<#from_ty> for #name #ty_generics #where_clause {
            fn from(#param: #from_ty) -> Self { #body }
        }
    })
}

pub(super) fn from_impls_with_trace(
    input: &DeriveInput,
    item_trace: &TraceFlags,
) -> Result<TokenStream2> {
    match &input.data {
        Data::Struct(data) => {
            let resolved = ResolvedTrace::from_item(item_trace);
            let defaults_impl = if let Some(from_attr) = get_from_attr(&input.attrs)? {
                build_one(input, None, &data.fields, &from_attr, &resolved)?
            } else {
                quote! {}
            };
            let fn_call_impls: TokenStream2 = get_fn_call_from_attrs(&input.attrs)?
                .iter()
                .map(|fc| build_fn_call_from(fc, input, &resolved))
                .collect();
            Ok(quote! { #defaults_impl #fn_call_impls })
        }
        Data::Enum(data) => {
            let item_resolved = ResolvedTrace::from_item(item_trace);
            let variant_impls: TokenStream2 = data
                .variants
                .iter()
                .map(|v| -> Result<TokenStream2> {
                    check_no_fn_call_on_variant(&v.attrs)?;
                    let Some(from_attr) = get_from_attr(&v.attrs)? else {
                        return Ok(quote! {});
                    };
                    let v_trace = trace::parse_trace_attrs(&v.attrs)?;
                    let resolved = ResolvedTrace::resolve(item_trace, &v_trace);
                    build_one(input, Some(&v.ident), &v.fields, &from_attr, &resolved)
                })
                .collect::<Result<TokenStream2>>()?;
            let fn_call_impls: TokenStream2 = get_fn_call_from_attrs(&input.attrs)?
                .iter()
                .map(|fc| build_fn_call_from(fc, input, &item_resolved))
                .collect();
            Ok(quote! { #variant_impls #fn_call_impls })
        }
        Data::Union(_) => Ok(quote! {}),
    }
}
