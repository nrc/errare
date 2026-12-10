use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::{
    Attribute, Data, DeriveInput, Error, Fields, Ident, Meta, Result, Type, punctuated::Punctuated,
};

use super::{
    trace::{self, TraceFlags},
    util::{
        FromDefault, check_defaults, construct, default_value, field_default, is_numeric,
        self_prefix, unnamed_field_var,
    },
};

fn has_noctor(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("noctor"))
}

/// `NotFound` -> `not_found`; acronyms are kept together: `HTTPError` -> `http_error`.
fn to_snake_case(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 4);
    for (i, &ch) in chars.iter().enumerate() {
        if i > 0 && ch.is_uppercase() {
            let prev = chars[i - 1];
            let next_is_lower = chars.get(i + 1).is_some_and(|c| c.is_lowercase());
            if prev.is_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_uppercase() && next_is_lower)
            {
                out.push('_');
            }
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

/// An identifier for `name`, escaping keywords: `type` -> `r#type`, `crate` -> `crate_`.
fn fn_ident(name: &str) -> Ident {
    match name {
        // Keywords which can't be raw identifiers.
        "self" | "super" | "crate" => format_ident!("{name}_"),
        _ if syn::parse_str::<Ident>(name).is_err() => Ident::new_raw(name, Span::call_site()),
        _ => format_ident!("{name}"),
    }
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

fn with_debug_metadata(body: TokenStream2) -> TokenStream2 {
    quote! {
        let __errare_result = { #body };
        ::errare::__private::record_error(&__errare_result);
        __errare_result
    }
}

const VARIANT_ONLY_ON_ENUM: &str = "variant name is only allowed in enum-level #[ctor]";

/// A constructor function: one parameter per field without an expression or context default.
fn ctor_fn(
    fn_name: &Ident,
    vname: Option<&Ident>,
    fields: &Fields,
    defaults: &[FromDefault],
    type_ref: &TokenStream2,
    flags: &TraceFlags,
    doc: &str,
) -> TokenStream2 {
    let mut params = vec![];
    let values: Vec<_> = fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            default_value(field_default(defaults, i, f), &f.ty).unwrap_or_else(|| {
                let var = f
                    .ident
                    .clone()
                    .unwrap_or_else(|| unnamed_field_var(params.len()));
                params.push(ctor_param(&var, &f.ty));
                ctor_expr(&var, &f.ty)
            })
        })
        .collect();
    let body = construct(self_prefix(vname), fields, values);
    let body = trace::with_trace_ctor(with_debug_metadata(body), type_ref, flags);
    quote! {
        #[doc = #doc]
        #[track_caller]
        pub fn #fn_name(#(#params),*) -> Self { #body }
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
            let mut fns = vec![ctor_fn(
                &format_ident!("new"),
                None,
                &data.fields,
                &[],
                &type_ref,
                item_trace,
                &format!("Creates a `{name}`."),
            )];
            if let Some((attr, ctor)) = &item_ctor {
                if ctor.variant.is_some() {
                    return Err(Error::new_spanned(*attr, VARIANT_ONLY_ON_ENUM));
                }
                check_defaults(&ctor.defaults, &data.fields, attr)?;
                fns.push(ctor_fn(
                    &format_ident!("with_defaults"),
                    None,
                    &data.fields,
                    &ctor.defaults,
                    &type_ref,
                    item_trace,
                    &format!("Creates a `{name}`, using the defaults from `#[ctor]`."),
                ));
            }
            fns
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
                check_defaults(&ctor.defaults, &v.fields, attr)?;
                let flags = item_trace.resolve(&trace::parse_trace_attrs(&v.attrs)?);
                fns.push(ctor_fn(
                    &format_ident!("new"),
                    Some(vname),
                    &v.fields,
                    &ctor.defaults,
                    &type_ref,
                    &flags,
                    &format!("Creates a `{name}::{vname}`, using the defaults from `#[ctor]`."),
                ));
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
                        return Err(Error::new_spanned(*vattr, VARIANT_ONLY_ON_ENUM));
                    }
                    check_defaults(&vc.defaults, &v.fields, vattr)?;
                }

                if has_noctor_v {
                    continue;
                }

                let vname = &v.ident;
                let flags = item_trace.resolve(&trace::parse_trace_attrs(&v.attrs)?);
                let snake = to_snake_case(&vname.to_string());
                fns.push(ctor_fn(
                    &fn_ident(&snake),
                    Some(vname),
                    &v.fields,
                    &[],
                    &type_ref,
                    &flags,
                    &format!("Creates a `{name}::{vname}`."),
                ));

                if let Some((_, vc)) = variant_ctor {
                    fns.push(ctor_fn(
                        &format_ident!("{snake}_with_defaults"),
                        Some(vname),
                        &v.fields,
                        &vc.defaults,
                        &type_ref,
                        &flags,
                        &format!("Creates a `{name}::{vname}`, using the defaults from `#[ctor]`."),
                    ));
                }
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
