mod fn_call;

use fn_call::{FnCallAttrArgs, build_fn_call_from, is_fn_call_tokens};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
    Attribute, Data, DeriveInput, Error, Fields, Ident, Index, Meta, Result, punctuated::Punctuated,
};

use super::{
    trace::{self, TraceFlags, TraceMode},
    util::{
        FromDefault, FromDefaultValue, check_defaults, construct, default_value, field_default,
        from_where_clause, self_prefix, unnamed_field_var, with_debug_conversion,
    },
};

struct FromAttrArgs {
    explicit_type: Option<syn::Type>,
    defaults: Vec<FromDefault>,
}

impl syn::parse::Parse for FromAttrArgs {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let explicit_type = if input.peek(syn::Token![@]) {
            let _: syn::Token![@] = input.parse()?;
            let ty: syn::Type = input.parse()?;
            if input.peek(syn::Token![,]) {
                let _: syn::Token![,] = input.parse()?;
            }
            Some(ty)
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
    explicit_type: Option<syn::Type>,
    defaults: Vec<FromDefault>,
}

type FnCallAttrs<'a> = Vec<(&'a Attribute, FnCallAttrArgs)>;

/// The `#[from]` attributes: the one which isn't the function-call form (there may be only
/// one), and the function-call forms.
fn get_from_attrs(attrs: &[Attribute]) -> Result<(Option<FromAttr<'_>>, FnCallAttrs<'_>)> {
    let mut plain = None;
    let mut fn_calls = vec![];
    for attr in attrs.iter().filter(|a| a.path().is_ident("from")) {
        let (explicit_type, defaults) = match &attr.meta {
            Meta::Path(_) => (None, vec![]),
            Meta::List(list) if is_fn_call_tokens(&list.tokens) => {
                fn_calls.push((attr, list.parse_args()?));
                continue;
            }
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
        if plain.is_some() {
            return Err(Error::new_spanned(
                attr,
                "only one `#[from]` attribute is allowed, other than `#[from(fn(...))]`",
            ));
        }
        plain = Some(FromAttr {
            attr,
            explicit_type,
            defaults,
        });
    }
    Ok((plain, fn_calls))
}

/// Returns `(from_type, param, body, is_single)` for a `From` impl taking the fields without
/// expression or context defaults: the field itself if there is one, else a tuple.
fn build_from(
    vname: Option<&Ident>,
    fields: &Fields,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, TokenStream2, bool)> {
    if matches!(fields, Fields::Unit) {
        return Err(Error::new_spanned(
            attr,
            "#[from] requires at least one field",
        ));
    }
    let fixed: Vec<_> = fields
        .iter()
        .enumerate()
        .map(|(i, f)| default_value(field_default(defaults, i, f), &f.ty))
        .collect();
    let is_single = fixed.iter().filter(|v| v.is_none()).count() == 1;

    let mut inputs = vec![];
    let values: Vec<_> = fields
        .iter()
        .zip(fixed)
        .map(|(f, fixed)| {
            fixed.unwrap_or_else(|| {
                let var = match &f.ident {
                    _ if is_single => format_ident!("value"),
                    Some(name) => name.clone(),
                    None => unnamed_field_var(inputs.len()),
                };
                inputs.push((var.clone(), &f.ty));
                quote! { #var }
            })
        })
        .collect();

    let (from_type, param) = match inputs.as_slice() {
        [] => {
            return Err(Error::new_spanned(
                attr,
                "#[from] requires at least one field without a default",
            ));
        }
        [(_, ty)] => (quote! { #ty }, quote! { value }),
        _ => {
            let (vars, tys): (Vec<_>, Vec<_>) = inputs.into_iter().unzip();
            (quote! { (#(#tys),*) }, quote! { (#(#vars),*) })
        }
    };

    Ok((
        from_type,
        param,
        construct(self_prefix(vname), fields, values),
        is_single,
    ))
}

/// The body of a `From<explicit type>` impl; fields are filled from the same-named or next
/// positional field of the input.
fn build_from_explicit(
    vname: Option<&Ident>,
    fields: &Fields,
    defaults: &[FromDefault],
) -> TokenStream2 {
    let mut counter = 0usize;
    let values = fields.iter().enumerate().map(|(i, f)| {
        let default = field_default(defaults, i, f);
        default_value(default, &f.ty).unwrap_or_else(|| match (default, &f.ident) {
            (Some(FromDefaultValue::FieldRef(key)), _) => quote! { value.#key },
            (_, Some(name)) => quote! { value.#name },
            (_, None) => {
                let idx = Index::from(counter);
                counter += 1;
                quote! { value.#idx }
            }
        })
    });
    construct(self_prefix(vname), fields, values)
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

fn from_flags(from_attr: &FromAttr<'_>, flags: &TraceFlags) -> TraceFlags {
    let is_bare = from_attr.explicit_type.is_none() && from_attr.defaults.is_empty();
    if is_bare && flags.mode.is_none() && !flags.on_drop {
        TraceFlags {
            mode: Some(TraceMode::No),
            ..flags.clone()
        }
    } else {
        flags.clone()
    }
}

/// `impl From<from_ty> for Self { fn from(param: from_ty) -> Self { body } }`, with tracing and,
/// if `track`, debug metadata tracking. Single-input bodies may refer to the input as `value`.
pub(super) fn from_impl(
    input: &DeriveInput,
    from_ty: &TokenStream2,
    param: &TokenStream2,
    body: TokenStream2,
    is_single: bool,
    flags: &TraceFlags,
    track: bool,
) -> TokenStream2 {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let type_ref = quote! { #name #ty_generics };
    // Single inputs are `Debug`-formatted for metadata and tracing; the bound applies to every
    // build so that enabling the `tracing` feature can't break a build.
    let where_clause = if is_single {
        from_where_clause(from_ty, input.generics.where_clause.as_ref())
    } else {
        quote! { #where_clause }
    };
    let (body, track_caller) = if is_single && track {
        (with_debug_conversion(body), quote! { #[track_caller] })
    } else {
        (body, quote! {})
    };
    let body = trace::with_trace_from(body, from_ty, &type_ref, is_single, flags);
    quote! {
        impl #impl_generics ::core::convert::From<#from_ty> for #name #ty_generics #where_clause {
            #track_caller
            fn from(#param: #from_ty) -> Self { #body }
        }
    }
}

fn build_one(
    input: &DeriveInput,
    vname: Option<&Ident>,
    fields: &Fields,
    from_attr: &FromAttr<'_>,
    flags: &TraceFlags,
    track: bool,
) -> Result<TokenStream2> {
    check_defaults(&from_attr.defaults, fields, from_attr.attr)?;
    let (from_ty, param, body, is_single) = if let Some(ty) = &from_attr.explicit_type {
        let body = build_from_explicit(vname, fields, &from_attr.defaults);
        (quote! { #ty }, quote! { value }, body, true)
    } else {
        check_no_field_refs(&from_attr.defaults, from_attr.attr)?;
        build_from(vname, fields, &from_attr.defaults, from_attr.attr)?
    };
    Ok(from_impl(
        input,
        &from_ty,
        &param,
        body,
        is_single,
        &from_flags(from_attr, flags),
        track,
    ))
}

pub(super) fn from_impls_with_trace(
    input: &DeriveInput,
    item_trace: &TraceFlags,
    track: bool,
) -> Result<TokenStream2> {
    let (from_attr, fn_calls) = get_from_attrs(&input.attrs)?;
    let plain_impls = match &input.data {
        Data::Struct(data) => match from_attr {
            Some(from_attr) => build_one(input, None, &data.fields, &from_attr, item_trace, track)?,
            None => quote! {},
        },
        Data::Enum(data) => {
            if let Some(from_attr) = from_attr {
                return Err(Error::new_spanned(
                    from_attr.attr,
                    "on an enum, `#[from]` goes on variants; only `#[from(fn(...))]` goes on the enum",
                ));
            }
            data.variants
                .iter()
                .map(|v| -> Result<TokenStream2> {
                    let (from_attr, fn_calls) = get_from_attrs(&v.attrs)?;
                    if let Some((attr, _)) = fn_calls.first() {
                        return Err(Error::new_spanned(
                            attr,
                            "`#[from(fn(...))]` is not allowed on enum variants; place it on the enum itself",
                        ));
                    }
                    let Some(from_attr) = from_attr else {
                        return Ok(quote! {});
                    };
                    let flags = item_trace.resolve(&trace::parse_trace_attrs(&v.attrs)?);
                    build_one(input, Some(&v.ident), &v.fields, &from_attr, &flags, track)
                })
                .collect::<Result<TokenStream2>>()?
        }
        Data::Union(_) => return Ok(quote! {}),
    };
    let fn_call_impls = fn_calls
        .iter()
        .map(|(_, fc)| build_fn_call_from(fc, input, item_trace, track));
    Ok(quote! { #plain_impls #(#fn_call_impls)* })
}
