use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Attribute, Expr, Ident, LitInt, Result, Type};

pub struct FromDefault {
    pub key: FromDefaultKey,
    pub value: FromDefaultValue,
}

pub enum FromDefaultKey {
    Named(Ident),
    Index(usize),
}

pub enum FromDefaultValue {
    Expr(Expr),
    FieldRef(FromDefaultKey),
}

impl syn::parse::Parse for FromDefault {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let _: syn::Token![.] = input.parse()?;
        let key = if input.peek(Ident) {
            FromDefaultKey::Named(input.parse()?)
        } else if input.peek(LitInt) {
            let lit: LitInt = input.parse()?;
            FromDefaultKey::Index(lit.base10_parse()?)
        } else {
            return Err(input.error("expected field name or index after `.`"));
        };
        let _: syn::Token![=] = input.parse()?;
        let value = if input.peek(syn::Token![@]) {
            let _: syn::Token![@] = input.parse()?;
            let _: syn::Token![.] = input.parse()?;
            let ref_key = if input.peek(LitInt) {
                let lit: LitInt = input.parse()?;
                FromDefaultKey::Index(lit.base10_parse()?)
            } else {
                FromDefaultKey::Named(input.parse()?)
            };
            FromDefaultValue::FieldRef(ref_key)
        } else {
            FromDefaultValue::Expr(input.parse()?)
        };
        Ok(FromDefault { key, value })
    }
}

impl FromDefault {
    /// Returns the `Expr` value if this entry matches `name`. Used by ctor generation,
    /// which never encounters field refs.
    pub fn for_name(&self, name: &Ident) -> Option<&Expr> {
        match (&self.key, &self.value) {
            (FromDefaultKey::Named(n), FromDefaultValue::Expr(e)) if n == name => Some(e),
            _ => None,
        }
    }

    /// Returns the `Expr` value if this entry matches `index`. Used by ctor generation,
    /// which never encounters field refs.
    pub fn for_index(&self, index: usize) -> Option<&Expr> {
        match (&self.key, &self.value) {
            (FromDefaultKey::Index(i), FromDefaultValue::Expr(e)) if *i == index => Some(e),
            _ => None,
        }
    }

    /// Returns the full value (expr or field ref) if this entry matches `name`.
    pub fn value_for_name(&self, name: &Ident) -> Option<&FromDefaultValue> {
        match &self.key {
            FromDefaultKey::Named(n) if n == name => Some(&self.value),
            _ => None,
        }
    }

    /// Returns the full value (expr or field ref) if this entry matches `index`.
    pub fn value_for_index(&self, index: usize) -> Option<&FromDefaultValue> {
        match &self.key {
            FromDefaultKey::Index(i) if *i == index => Some(&self.value),
            _ => None,
        }
    }
}

pub fn has_noctor(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("noctor"))
}

pub fn to_snake_case(s: &str) -> String {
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

pub fn unnamed_field_var(i: usize) -> Ident {
    format_ident!("_{}", i)
}

pub fn is_numeric(ty: &Type) -> bool {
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

pub fn apply_default(expr: &Expr, ty: &Type) -> TokenStream2 {
    if is_numeric(ty) {
        quote! { #expr }
    } else {
        quote! { ::core::convert::Into::<#ty>::into(#expr) }
    }
}
