use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Attribute, Data, DeriveInput, Fields};

pub fn expand(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let ctor = ctor_impl(input);
    let from = from_impls(input)?;
    Ok(quote! {
        impl #impl_generics ::core::error::Error for #name #ty_generics #where_clause {}
        #ctor
        #from
    })
}

fn has_noctor(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("noctor"))
}

fn get_from_attr(attrs: &[Attribute]) -> Option<&Attribute> {
    attrs.iter().find(|attr| attr.path().is_ident("from"))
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

fn is_numeric(ty: &syn::Type) -> bool {
    const NUMERIC: &[&str] = &[
        "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize",
        "f32", "f64",
    ];
    if let syn::Type::Path(tp) = ty {
        if tp.qself.is_none() {
            if let Some(ident) = tp.path.get_ident() {
                return NUMERIC.contains(&ident.to_string().as_str());
            }
        }
    }
    false
}

fn ctor_param(name: &syn::Ident, ty: &syn::Type) -> TokenStream2 {
    if is_numeric(ty) {
        quote! { #name: #ty }
    } else {
        quote! { #name: impl ::core::convert::Into<#ty> }
    }
}

fn ctor_expr(name: &syn::Ident, ty: &syn::Type) -> TokenStream2 {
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
                .map(|(i, f)| ctor_param(&format_ident!("_{}", i), &f.ty))
                .collect();
            quote! { #(#params),* }
        }
        Fields::Unit => quote! {},
    }
}

fn struct_ctor_body(fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let inits: Vec<_> = named
                .named
                .iter()
                .map(|f| {
                    let name = f.ident.as_ref().unwrap();
                    let expr = ctor_expr(name, &f.ty);
                    quote! { #name: #expr }
                })
                .collect();
            quote! { Self { #(#inits),* } }
        }
        Fields::Unnamed(unnamed) => {
            let exprs: Vec<_> = unnamed
                .unnamed
                .iter()
                .enumerate()
                .map(|(i, f)| ctor_expr(&format_ident!("_{}", i), &f.ty))
                .collect();
            quote! { Self(#(#exprs),*) }
        }
        Fields::Unit => quote! { Self },
    }
}

fn variant_ctor_body(vname: &syn::Ident, fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let inits: Vec<_> = named
                .named
                .iter()
                .map(|f| {
                    let name = f.ident.as_ref().unwrap();
                    let expr = ctor_expr(name, &f.ty);
                    quote! { #name: #expr }
                })
                .collect();
            quote! { Self::#vname { #(#inits),* } }
        }
        Fields::Unnamed(unnamed) => {
            let exprs: Vec<_> = unnamed
                .unnamed
                .iter()
                .enumerate()
                .map(|(i, f)| ctor_expr(&format_ident!("_{}", i), &f.ty))
                .collect();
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

// Returns (from_type, param_pattern, from_body), or None if there are no fields.
// Single field: from_type is the field type, param is `value`.
// Multiple fields: from_type is a tuple, param destructures it.
fn struct_from(fields: &Fields) -> Option<(TokenStream2, TokenStream2, TokenStream2)> {
    match fields {
        Fields::Named(named) if named.named.len() == 1 => {
            let field = named.named.first().unwrap();
            let fname = field.ident.as_ref().unwrap();
            let ty = &field.ty;
            Some((
                quote! { #ty },
                quote! { value },
                quote! { Self { #fname: value } },
            ))
        }
        Fields::Named(named) if !named.named.is_empty() => {
            let fnames: Vec<_> = named
                .named
                .iter()
                .map(|f| f.ident.as_ref().unwrap())
                .collect();
            let ftypes: Vec<_> = named.named.iter().map(|f| &f.ty).collect();
            Some((
                quote! { (#(#ftypes),*) },
                quote! { (#(#fnames),*) },
                quote! { Self { #(#fnames),* } },
            ))
        }
        Fields::Unnamed(unnamed) if unnamed.unnamed.len() == 1 => {
            let ty = &unnamed.unnamed.first().unwrap().ty;
            Some((quote! { #ty }, quote! { value }, quote! { Self(value) }))
        }
        Fields::Unnamed(unnamed) if !unnamed.unnamed.is_empty() => {
            let ftypes: Vec<_> = unnamed.unnamed.iter().map(|f| &f.ty).collect();
            let fvars: Vec<_> = (0..unnamed.unnamed.len())
                .map(|i| format_ident!("_{}", i))
                .collect();
            Some((
                quote! { (#(#ftypes),*) },
                quote! { (#(#fvars),*) },
                quote! { Self(#(#fvars),*) },
            ))
        }
        _ => None,
    }
}

// Returns (from_type, param_pattern, from_body), or None if there are no fields.
fn variant_from(
    vname: &syn::Ident,
    fields: &Fields,
) -> Option<(TokenStream2, TokenStream2, TokenStream2)> {
    match fields {
        Fields::Named(named) if named.named.len() == 1 => {
            let field = named.named.first().unwrap();
            let fname = field.ident.as_ref().unwrap();
            let ty = &field.ty;
            Some((
                quote! { #ty },
                quote! { value },
                quote! { Self::#vname { #fname: value } },
            ))
        }
        Fields::Named(named) if !named.named.is_empty() => {
            let fnames: Vec<_> = named
                .named
                .iter()
                .map(|f| f.ident.as_ref().unwrap())
                .collect();
            let ftypes: Vec<_> = named.named.iter().map(|f| &f.ty).collect();
            Some((
                quote! { (#(#ftypes),*) },
                quote! { (#(#fnames),*) },
                quote! { Self::#vname { #(#fnames),* } },
            ))
        }
        Fields::Unnamed(unnamed) if unnamed.unnamed.len() == 1 => {
            let ty = &unnamed.unnamed.first().unwrap().ty;
            Some((
                quote! { #ty },
                quote! { value },
                quote! { Self::#vname(value) },
            ))
        }
        Fields::Unnamed(unnamed) if !unnamed.unnamed.is_empty() => {
            let ftypes: Vec<_> = unnamed.unnamed.iter().map(|f| &f.ty).collect();
            let fvars: Vec<_> = (0..unnamed.unnamed.len())
                .map(|i| format_ident!("_{}", i))
                .collect();
            Some((
                quote! { (#(#ftypes),*) },
                quote! { (#(#fvars),*) },
                quote! { Self::#vname(#(#fvars),*) },
            ))
        }
        _ => None,
    }
}

fn from_impls(input: &DeriveInput) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    match &input.data {
        Data::Struct(data) => {
            let Some(attr) = get_from_attr(&input.attrs) else {
                return Ok(quote! {});
            };
            let (from_ty, param, body) = struct_from(&data.fields).ok_or_else(|| {
                syn::Error::new_spanned(attr, "#[from] requires at least one field")
            })?;
            Ok(quote! {
                impl #impl_generics ::core::convert::From<#from_ty> for #name #ty_generics #where_clause {
                    fn from(#param: #from_ty) -> Self { #body }
                }
            })
        }
        Data::Enum(data) => data
            .variants
            .iter()
            .filter_map(|v| get_from_attr(&v.attrs).map(|attr| (v, attr)))
            .map(|(v, attr)| {
                let vname = &v.ident;
                let (from_ty, param, body) = variant_from(vname, &v.fields).ok_or_else(|| {
                    syn::Error::new_spanned(attr, "#[from] requires at least one field")
                })?;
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
