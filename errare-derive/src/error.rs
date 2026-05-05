use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, Fields, FieldsNamed, FieldsUnnamed, Ident, LitInt,
    Meta, Result, Type, punctuated::Punctuated,
};

pub fn expand(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let ctor = ctor_impl(input);
    let from = from_impls(input)?;
    let subsets = subsets_impls(input)?;
    Ok(quote! {
        impl #impl_generics ::core::error::Error for #name #ty_generics #where_clause {}
        #ctor
        #from
        #subsets
    })
}

fn has_noctor(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("noctor"))
}

struct FromDefault {
    key: FromDefaultKey,
    value: Expr,
}

enum FromDefaultKey {
    Named(Ident),
    Index(usize),
}

impl syn::parse::Parse for FromDefault {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let key = if input.peek(Ident) {
            FromDefaultKey::Named(input.parse()?)
        } else if input.peek(LitInt) {
            let lit: LitInt = input.parse()?;
            FromDefaultKey::Index(lit.base10_parse()?)
        } else {
            return Err(input.error("expected field name or index"));
        };
        let _: syn::Token![=] = input.parse()?;
        let value = input.parse()?;
        Ok(FromDefault { key, value })
    }
}

fn get_from_attr(attrs: &[Attribute]) -> Result<Option<(&Attribute, Vec<FromDefault>)>> {
    let Some(attr) = attrs.iter().find(|a| a.path().is_ident("from")) else {
        return Ok(None);
    };
    let defaults = match &attr.meta {
        Meta::Path(_) => vec![],
        Meta::List(list) => {
            let parsed =
                list.parse_args_with(Punctuated::<FromDefault, syn::Token![,]>::parse_terminated)?;
            parsed.into_iter().collect()
        }
        Meta::NameValue(_) => {
            return Err(Error::new_spanned(
                attr,
                "expected `#[from]` or `#[from(...)]`",
            ));
        }
    };
    Ok(Some((attr, defaults)))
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

fn unnamed_field_var(i: usize) -> Ident {
    format_ident!("_{}", i)
}

fn is_numeric(ty: &Type) -> bool {
    const NUMERIC: &[&str] = &[
        "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
        "f32", "f64",
    ];
    if let Type::Path(tp) = ty
        && tp.qself.is_none()
        && let Some(ident) = tp.path.get_ident()
    {
        return NUMERIC.contains(&ident.to_string().as_str());
    }
    false
}

fn apply_default(expr: &Expr, ty: &Type) -> TokenStream2 {
    if is_numeric(ty) {
        quote! { #expr }
    } else {
        quote! { ::core::convert::Into::<#ty>::into(#expr) }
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

fn struct_ctor_body(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let inits = ctor_inits_named(named);
            quote! { Self { #(#inits),* } }
        }
        Fields::Unnamed(unnamed) => {
            let exprs = ctor_exprs_unnamed(unnamed);
            quote! { Self(#(#exprs),*) }
        }
        Fields::Unit => quote! { Self },
    }
}

fn variant_ctor_body(vname: &Ident, fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let inits = ctor_inits_named(named);
            quote! { Self::#vname { #(#inits),* } }
        }
        Fields::Unnamed(unnamed) => {
            let exprs = ctor_exprs_unnamed(unnamed);
            quote! { Self::#vname(#(#exprs),*) }
        }
        Fields::Unit => quote! { Self::#vname },
    }
}

fn ctor_impl(input: &DeriveInput) -> TokenStream2 {
    if has_noctor(&input.attrs) {
        return quote! {};
    }

    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let fns = match &input.data {
        Data::Struct(data) => {
            let params = ctor_params(&data.fields);
            let body = struct_ctor_body(&data.fields);
            quote! {
                #[track_caller]
                pub fn new(#params) -> Self { #body }
            }
        }
        Data::Enum(data) => {
            let fns: Vec<TokenStream2> = data
                .variants
                .iter()
                .filter(|v| !has_noctor(&v.attrs))
                .map(|v| {
                    let vname = &v.ident;
                    let fn_name = format_ident!("{}", to_snake_case(&vname.to_string()));
                    let params = ctor_params(&v.fields);
                    let body = variant_ctor_body(vname, &v.fields);
                    quote! {
                        #[track_caller]
                        pub fn #fn_name(#params) -> Self { #body }
                    }
                })
                .collect();

            if fns.is_empty() {
                return quote! {};
            }

            quote! { #(#fns)* }
        }
        Data::Union(_) => return quote! {},
    };

    quote! {
        impl #impl_generics #name #ty_generics #where_clause {
            #fns
        }
    }
}

// Shared logic for named fields with defaults.
// Returns (from_type, param, per-field inits).
// Errors if every field has a default (no non-defaulted fields to convert from).
fn named_from_parts(
    named: &FieldsNamed,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, Vec<TokenStream2>)> {
    let default_for = |fname: &Ident| -> Option<&Expr> {
        defaults.iter().find_map(|d| match &d.key {
            FromDefaultKey::Named(n) if n == fname => Some(&d.value),
            _ => None,
        })
    };

    let from_fields: Vec<_> = named
        .named
        .iter()
        .filter(|f| default_for(f.ident.as_ref().unwrap()).is_none())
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
            if let Some(expr) = default_for(fname) {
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

// Shared logic for unnamed fields with defaults.
// Returns (from_type, param, per-field exprs).
// Errors if every field has a default (no non-defaulted fields to convert from).
fn unnamed_from_parts(
    unnamed: &FieldsUnnamed,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, Vec<TokenStream2>)> {
    let default_for = |index: usize| -> Option<&Expr> {
        defaults.iter().find_map(|d| match &d.key {
            FromDefaultKey::Index(i) if *i == index => Some(&d.value),
            _ => None,
        })
    };

    let mut from_counter = 0usize;
    let field_data: Vec<(Option<Ident>, Option<&Expr>, &Type)> = unnamed
        .unnamed
        .iter()
        .enumerate()
        .map(|(i, f)| {
            if let Some(expr) = default_for(i) {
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

fn struct_from(
    fields: &Fields,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, TokenStream2)> {
    match fields {
        Fields::Named(named) => {
            let (from_type, param, inits) = named_from_parts(named, defaults, attr)?;
            Ok((from_type, param, quote! { Self { #(#inits),* } }))
        }
        Fields::Unnamed(unnamed) => {
            let (from_type, param, exprs) = unnamed_from_parts(unnamed, defaults, attr)?;
            Ok((from_type, param, quote! { Self(#(#exprs),*) }))
        }
        Fields::Unit => Err(Error::new_spanned(
            attr,
            "#[from] requires at least one field",
        )),
    }
}

fn variant_from(
    vname: &Ident,
    fields: &Fields,
    defaults: &[FromDefault],
    attr: &Attribute,
) -> Result<(TokenStream2, TokenStream2, TokenStream2)> {
    match fields {
        Fields::Named(named) => {
            let (from_type, param, inits) = named_from_parts(named, defaults, attr)?;
            Ok((from_type, param, quote! { Self::#vname { #(#inits),* } }))
        }
        Fields::Unnamed(unnamed) => {
            let (from_type, param, exprs) = unnamed_from_parts(unnamed, defaults, attr)?;
            Ok((from_type, param, quote! { Self::#vname(#(#exprs),*) }))
        }
        Fields::Unit => Err(Error::new_spanned(
            attr,
            "#[from] requires at least one field",
        )),
    }
}

fn from_impls(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    match &input.data {
        Data::Struct(data) => {
            let Some((attr, defaults)) = get_from_attr(&input.attrs)? else {
                return Ok(quote! {});
            };
            let (from_ty, param, body) = struct_from(&data.fields, &defaults, attr)?;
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
                    .map(|opt| opt.map(|(attr, defaults)| (v, attr, defaults)))
                    .transpose()
            })
            .map(|r| {
                let (v, attr, defaults) = r?;
                let vname = &v.ident;
                let (from_ty, param, body) = variant_from(vname, &v.fields, &defaults, attr)?;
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

fn get_subsets_attr(attrs: &[Attribute]) -> Result<Option<Vec<syn::Path>>> {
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

fn subsets_impls(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let Some(targets) = get_subsets_attr(&input.attrs)? else {
        return Ok(quote! {});
    };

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
