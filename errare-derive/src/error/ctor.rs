use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
    Attribute, Data, DeriveInput, Error, Fields, FieldsNamed, FieldsUnnamed, Ident, Meta, Result,
    Type, punctuated::Punctuated,
};

use super::{
    trace::{self, ResolvedTrace, TraceFlags},
    util::{
        FromDefault, FromDefaultValue, apply_default, context_ref_tokens, is_numeric, self_prefix,
        unnamed_field_var,
    },
};

fn has_noctor(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("noctor"))
}

fn to_snake_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev = '_';
    for ch in s.chars() {
        if ch.is_uppercase() && (prev.is_lowercase() || prev.is_ascii_digit()) {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
        prev = ch;
    }
    out
}

struct CtorAttr {
    variant: Option<Ident>,
    defaults: Vec<FromDefault>,
}

impl syn::parse::Parse for CtorAttr {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let variant = if input.peek(Ident) {
            let ident: Ident = input.parse()?;
            if input.peek(syn::Token![,]) {
                let _: syn::Token![,] = input.parse()?;
            }
            Some(ident)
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
        Ok(CtorAttr { variant, defaults })
    }
}

fn get_ctor_attr(attrs: &[Attribute]) -> Result<Option<(&Attribute, CtorAttr)>> {
    let ctor_attrs: Vec<_> = attrs.iter().filter(|a| a.path().is_ident("ctor")).collect();
    if ctor_attrs.is_empty() {
        return Ok(None);
    }
    if ctor_attrs.len() > 1 {
        return Err(Error::new_spanned(
            ctor_attrs[1],
            "only one `#[ctor]` attribute is allowed",
        ));
    }
    let attr = ctor_attrs[0];
    let ctor = match &attr.meta {
        Meta::Path(_) => CtorAttr {
            variant: None,
            defaults: vec![],
        },
        Meta::List(list) => list.parse_args::<CtorAttr>()?,
        Meta::NameValue(_) => {
            return Err(Error::new_spanned(
                attr,
                "expected `#[ctor]` or `#[ctor(...)]`",
            ));
        }
    };
    Ok(Some((attr, ctor)))
}

fn ctor_param(name: &Ident, ty: &Type) -> TokenStream2 {
    if is_numeric(ty) {
        quote! { #name: #ty }
    } else {
        quote! { #name: impl ::core::convert::Into<#ty> }
    }
}

fn ctor_expr(name: &Ident, ty: &Type) -> TokenStream2 {
    if is_numeric(ty) {
        quote! { #name }
    } else {
        quote! { #name.into() }
    }
}

fn ctor_params(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let params: Vec<_> = named
                .named
                .iter()
                .map(|f| ctor_param(f.ident.as_ref().unwrap(), &f.ty))
                .collect();
            quote! { #(#params),* }
        }
        Fields::Unnamed(unnamed) => {
            let params: Vec<_> = unnamed
                .unnamed
                .iter()
                .enumerate()
                .map(|(i, f)| ctor_param(&unnamed_field_var(i), &f.ty))
                .collect();
            quote! { #(#params),* }
        }
        Fields::Unit => quote! {},
    }
}

fn ctor_inits_named(named: &FieldsNamed) -> Vec<TokenStream2> {
    named
        .named
        .iter()
        .map(|f| {
            let name = f.ident.as_ref().unwrap();
            let expr = ctor_expr(name, &f.ty);
            quote! { #name: #expr }
        })
        .collect()
}

fn ctor_exprs_unnamed(unnamed: &FieldsUnnamed) -> Vec<TokenStream2> {
    unnamed
        .unnamed
        .iter()
        .enumerate()
        .map(|(i, f)| ctor_expr(&unnamed_field_var(i), &f.ty))
        .collect()
}

fn with_debug_metadata(body: TokenStream2) -> TokenStream2 {
    quote! {
        let __errare_result = { #body };
        #[cfg(debug_assertions)]
        if let Ok(__errare_global) = ::errare::Errare::get_global() {
            if __errare_global.config.debug_mode {
                let _ = __errare_global.create_error_metadata(::std::format!("{:#?}", &__errare_result));
            }
        }
        __errare_result
    }
}

fn ctor_body(vname: Option<&Ident>, fields: &Fields) -> TokenStream2 {
    let prefix = self_prefix(vname);
    match fields {
        Fields::Named(named) => {
            let inits = ctor_inits_named(named);
            quote! { #prefix { #(#inits),* } }
        }
        Fields::Unnamed(unnamed) => {
            let exprs = ctor_exprs_unnamed(unnamed);
            quote! { #prefix(#(#exprs),*) }
        }
        Fields::Unit => prefix,
    }
}

fn named_ctor_with_defaults_parts(
    named: &FieldsNamed,
    defaults: &[FromDefault],
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    let params: Vec<_> = named
        .named
        .iter()
        .filter(|f| {
            let fname = f.ident.as_ref().unwrap();
            !matches!(
                defaults.iter().find_map(|d| d.value_for_name(fname)),
                Some(FromDefaultValue::Expr(_) | FromDefaultValue::ContextRef(_))
            )
        })
        .map(|f| ctor_param(f.ident.as_ref().unwrap(), &f.ty))
        .collect();
    let inits: Vec<_> = named
        .named
        .iter()
        .map(|f| {
            let fname = f.ident.as_ref().unwrap();
            match defaults.iter().find_map(|d| d.value_for_name(fname)) {
                Some(FromDefaultValue::Expr(expr)) => {
                    let init = apply_default(expr, &f.ty);
                    quote! { #fname: #init }
                }
                Some(FromDefaultValue::ContextRef(key)) => {
                    let ctx = context_ref_tokens(key);
                    quote! { #fname: #ctx }
                }
                _ => {
                    let val = ctor_expr(fname, &f.ty);
                    quote! { #fname: #val }
                }
            }
        })
        .collect();
    (params, inits)
}

fn unnamed_ctor_with_defaults_parts(
    unnamed: &FieldsUnnamed,
    defaults: &[FromDefault],
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    let mut param_counter = 0usize;
    let mut params = vec![];
    let exprs: Vec<_> = unnamed
        .unnamed
        .iter()
        .enumerate()
        .map(
            |(i, f)| match defaults.iter().find_map(|d| d.value_for_index(i)) {
                Some(FromDefaultValue::Expr(expr)) => apply_default(expr, &f.ty),
                Some(FromDefaultValue::ContextRef(key)) => context_ref_tokens(key),
                _ => {
                    let var = unnamed_field_var(param_counter);
                    param_counter += 1;
                    params.push(ctor_param(&var, &f.ty));
                    ctor_expr(&var, &f.ty)
                }
            },
        )
        .collect();
    (params, exprs)
}

fn ctor_with_defaults(
    vname: Option<&Ident>,
    fields: &Fields,
    defaults: &[FromDefault],
) -> (TokenStream2, TokenStream2) {
    let prefix = self_prefix(vname);
    match fields {
        Fields::Named(named) => {
            let (params, inits) = named_ctor_with_defaults_parts(named, defaults);
            (quote! { #(#params),* }, quote! { #prefix { #(#inits),* } })
        }
        Fields::Unnamed(unnamed) => {
            let (params, exprs) = unnamed_ctor_with_defaults_parts(unnamed, defaults);
            (quote! { #(#params),* }, quote! { #prefix(#(#exprs),*) })
        }
        Fields::Unit => (quote! {}, prefix),
    }
}

pub(super) fn ctor_impl(input: &DeriveInput, item_trace: &TraceFlags) -> Result<TokenStream2> {
    let item_ctor = get_ctor_attr(&input.attrs)?;

    if let Some((attr, _)) = &item_ctor
        && has_noctor(&input.attrs)
    {
        return Err(Error::new_spanned(
            attr,
            "#[ctor] and #[noctor] cannot be combined",
        ));
    }

    if has_noctor(&input.attrs) {
        return Ok(quote! {});
    }

    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let type_ref = quote! { #name #ty_generics };

    let fns: Vec<TokenStream2> = match &input.data {
        Data::Struct(data) => {
            let resolved = ResolvedTrace::from_item(item_trace);
            let params = ctor_params(&data.fields);
            let body = trace::with_trace_ctor(
                with_debug_metadata(ctor_body(None, &data.fields)),
                &type_ref,
                &resolved,
            );
            let ctor_defaults = item_ctor.map(|(_, c)| c.defaults).unwrap_or_default();
            let (wd_params, wd_body_raw) = ctor_with_defaults(None, &data.fields, &ctor_defaults);
            let wd_body =
                trace::with_trace_ctor(with_debug_metadata(wd_body_raw), &type_ref, &resolved);
            vec![
                quote! {
                    #[track_caller]
                    pub fn new(#params) -> Self { #body }
                },
                quote! {
                    #[track_caller]
                    pub fn with_defaults(#wd_params) -> Self { #wd_body }
                },
            ]
        }
        Data::Enum(data) => {
            let mut fns: Vec<TokenStream2> = vec![];

            if let Some((attr, ctor)) = &item_ctor {
                let vname = ctor.variant.as_ref().ok_or_else(|| {
                    Error::new_spanned(
                        attr,
                        "enum-level #[ctor] requires a variant name: #[ctor(VariantName, ...)]",
                    )
                })?;
                let v = data
                    .variants
                    .iter()
                    .find(|v| &v.ident == vname)
                    .ok_or_else(|| {
                        Error::new_spanned(*attr, format!("variant `{vname}` not found in enum"))
                    })?;
                let v_trace = trace::parse_trace_attrs(&v.attrs)?;
                let resolved = ResolvedTrace::resolve(item_trace, &v_trace);
                let (new_params, new_body_raw) =
                    ctor_with_defaults(Some(vname), &v.fields, &ctor.defaults);
                let new_body =
                    trace::with_trace_ctor(with_debug_metadata(new_body_raw), &type_ref, &resolved);
                fns.push(quote! {
                    #[track_caller]
                    pub fn new(#new_params) -> Self { #new_body }
                });
            }

            for v in &data.variants {
                let has_noctor_v = has_noctor(&v.attrs);
                let variant_ctor = get_ctor_attr(&v.attrs)?;

                if let Some((vattr, vc)) = &variant_ctor {
                    if has_noctor_v {
                        return Err(Error::new_spanned(
                            *vattr,
                            "#[ctor] and #[noctor] cannot be combined",
                        ));
                    }
                    if vc.variant.is_some() {
                        return Err(Error::new_spanned(
                            *vattr,
                            "variant name is only allowed in enum-level #[ctor]",
                        ));
                    }
                }

                if has_noctor_v {
                    continue;
                }

                let vname = &v.ident;
                let v_trace = trace::parse_trace_attrs(&v.attrs)?;
                let resolved = ResolvedTrace::resolve(item_trace, &v_trace);
                let fn_name = format_ident!("{}", to_snake_case(&vname.to_string()));
                let params = ctor_params(&v.fields);
                let body = trace::with_trace_ctor(
                    with_debug_metadata(ctor_body(Some(vname), &v.fields)),
                    &type_ref,
                    &resolved,
                );
                fns.push(quote! {
                    #[track_caller]
                    pub fn #fn_name(#params) -> Self { #body }
                });

                let wd_defaults = variant_ctor.map(|(_, vc)| vc.defaults).unwrap_or_default();
                let wd_fn_name = format_ident!("{}_with_defaults", fn_name);
                let (wd_params, wd_body_raw) =
                    ctor_with_defaults(Some(vname), &v.fields, &wd_defaults);
                let wd_body =
                    trace::with_trace_ctor(with_debug_metadata(wd_body_raw), &type_ref, &resolved);
                fns.push(quote! {
                    #[track_caller]
                    pub fn #wd_fn_name(#wd_params) -> Self { #wd_body }
                });
            }

            fns
        }
        Data::Union(_) => return Ok(quote! {}),
    };

    if fns.is_empty() {
        return Ok(quote! {});
    }

    Ok(quote! {
        impl #impl_generics #name #ty_generics #where_clause {
            #(#fns)*
        }
    })
}
