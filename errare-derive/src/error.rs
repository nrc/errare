use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, Fields, FieldsNamed, FieldsUnnamed, Ident, Index,
    LitInt, Meta, Result, Type, punctuated::Punctuated,
};

pub fn expand(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let ctor = ctor_impl(input)?;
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

impl FromDefault {
    fn for_name(&self, name: &Ident) -> Option<&Expr> {
        match &self.key {
            FromDefaultKey::Named(n) if n == name => Some(&self.value),
            _ => None,
        }
    }
    fn for_index(&self, index: usize) -> Option<&Expr> {
        match &self.key {
            FromDefaultKey::Index(i) if *i == index => Some(&self.value),
            _ => None,
        }
    }
}

struct CtorAttr {
    variant: Option<Ident>,
    defaults: Vec<FromDefault>,
}

impl syn::parse::Parse for CtorAttr {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let variant = if input.peek(Ident) && !input.peek2(syn::Token![=]) {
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

fn named_ctor_with_defaults_parts(
    named: &FieldsNamed,
    defaults: &[FromDefault],
) -> (Vec<TokenStream2>, Vec<TokenStream2>) {
    let params: Vec<_> = named
        .named
        .iter()
        .filter(|f| {
            defaults
                .iter()
                .all(|d| d.for_name(f.ident.as_ref().unwrap()).is_none())
        })
        .map(|f| ctor_param(f.ident.as_ref().unwrap(), &f.ty))
        .collect();
    let inits: Vec<_> = named
        .named
        .iter()
        .map(|f| {
            let fname = f.ident.as_ref().unwrap();
            if let Some(expr) = defaults.iter().find_map(|d| d.for_name(fname)) {
                let init = apply_default(expr, &f.ty);
                quote! { #fname: #init }
            } else {
                let val = ctor_expr(fname, &f.ty);
                quote! { #fname: #val }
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
        .map(|(i, f)| {
            if let Some(expr) = defaults.iter().find_map(|d| d.for_index(i)) {
                apply_default(expr, &f.ty)
            } else {
                let var = unnamed_field_var(param_counter);
                param_counter += 1;
                params.push(ctor_param(&var, &f.ty));
                ctor_expr(&var, &f.ty)
            }
        })
        .collect();
    (params, exprs)
}

fn ctor_with_defaults(
    vname: Option<&Ident>,
    fields: &Fields,
    defaults: &[FromDefault],
) -> (TokenStream2, TokenStream2) {
    let prefix = match vname {
        None => quote! { Self },
        Some(v) => quote! { Self::#v },
    };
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

fn ctor_body(vname: Option<&Ident>, fields: &Fields) -> TokenStream2 {
    let prefix = match vname {
        None => quote! { Self },
        Some(v) => quote! { Self::#v },
    };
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

fn ctor_impl(input: &DeriveInput) -> Result<TokenStream2> {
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

    let fns: Vec<TokenStream2> = match &input.data {
        Data::Struct(data) => {
            let params = ctor_params(&data.fields);
            let body = ctor_body(None, &data.fields);
            let ctor_defaults = item_ctor.map(|(_, c)| c.defaults).unwrap_or_default();
            let (wd_params, wd_body) = ctor_with_defaults(None, &data.fields, &ctor_defaults);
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
                let (new_params, new_body) =
                    ctor_with_defaults(Some(vname), &v.fields, &ctor.defaults);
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
                let fn_name = format_ident!("{}", to_snake_case(&vname.to_string()));
                let params = ctor_params(&v.fields);
                let body = ctor_body(Some(vname), &v.fields);
                fns.push(quote! {
                    #[track_caller]
                    pub fn #fn_name(#params) -> Self { #body }
                });

                let wd_defaults = variant_ctor.map(|(_, vc)| vc.defaults).unwrap_or_default();
                let wd_fn_name = format_ident!("{}_with_defaults", fn_name);
                let (wd_params, wd_body) = ctor_with_defaults(Some(vname), &v.fields, &wd_defaults);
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

// Shared logic for named fields with defaults.
// Returns (from_type, param, per-field inits).
// Errors if every field has a default (no non-defaulted fields to convert from).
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

// Shared logic for unnamed fields with defaults.
// Returns (from_type, param, per-field exprs).
// Errors if every field has a default (no non-defaulted fields to convert from).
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

fn named_from_parts_explicit(named: &FieldsNamed, defaults: &[FromDefault]) -> Vec<TokenStream2> {
    named
        .named
        .iter()
        .map(|f| {
            let fname = f.ident.as_ref().unwrap();
            if let Some(expr) = defaults.iter().find_map(|d| d.for_name(fname)) {
                let init = apply_default(expr, &f.ty);
                quote! { #fname: #init }
            } else {
                quote! { #fname: value.#fname }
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
        .map(|(i, f)| {
            if let Some(expr) = defaults.iter().find_map(|d| d.for_index(i)) {
                apply_default(expr, &f.ty)
            } else {
                let idx = Index::from(counter);
                counter += 1;
                quote! { value.#idx }
            }
        })
        .collect()
}

fn has_non_defaulted_fields(fields: &Fields, defaults: &[FromDefault]) -> bool {
    match fields {
        Fields::Unit => false,
        Fields::Named(named) => named.named.iter().any(|f| {
            defaults
                .iter()
                .all(|d| d.for_name(f.ident.as_ref().unwrap()).is_none())
        }),
        Fields::Unnamed(unnamed) => unnamed
            .unnamed
            .iter()
            .enumerate()
            .any(|(i, _)| defaults.iter().all(|d| d.for_index(i).is_none())),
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

fn from_impls(input: &DeriveInput) -> Result<TokenStream2> {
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

fn subsets_impls(input: &DeriveInput) -> Result<TokenStream2> {
    let Some(targets) = get_subsets_attr(&input.attrs)? else {
        return Ok(quote! {});
    };
    subsets_for(input, &targets)
}
