use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Expr, Ident, LitInt, Result, Type, WhereClause};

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
    ContextRef(Ident),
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
        } else if input.peek(syn::Token![*]) && input.peek2(syn::Token![.]) {
            let _: syn::Token![*] = input.parse()?;
            let _: syn::Token![.] = input.parse()?;
            let ctx_key: Ident = input.parse()?;
            FromDefaultValue::ContextRef(ctx_key)
        } else {
            FromDefaultValue::Expr(input.parse()?)
        };
        Ok(FromDefault { key, value })
    }
}

impl FromDefault {
    /// Returns the full value if this entry matches `name`.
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

pub fn self_prefix(vname: Option<&Ident>) -> TokenStream2 {
    match vname {
        None => quote! { Self },
        Some(v) => quote! { Self::#v },
    }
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

pub fn context_ref_tokens(key: &Ident) -> TokenStream2 {
    let key_str = key.to_string();
    let msg1 = format!("errare: global not initialized for context lookup `{key_str}`");
    let msg2 = format!("errare: context key `{key_str}` not found");
    quote! { ::errare::Errare::get_global().expect(#msg1).get_context(#key_str).expect(#msg2) }
}

pub fn with_debug_conversion(body: TokenStream2) -> TokenStream2 {
    quote! {
        #[cfg(debug_assertions)]
        let __errare_from = ::std::format!("{:#?}", &value);
        let __errare_result = { #body };
        #[cfg(debug_assertions)]
        if let Ok(__errare_global) = ::errare::Errare::get_global() {
            if __errare_global.config.debug_mode {
                let _ = __errare_global.track_conversion(
                    __errare_from,
                    ::std::format!("{:#?}", &__errare_result),
                );
            }
        }
        __errare_result
    }
}

pub fn from_where_clause(
    from_ty: &TokenStream2,
    where_clause: Option<&WhereClause>,
) -> TokenStream2 {
    let extra = quote! {
        #from_ty: ::core::fmt::Debug + ::core::marker::Send + 'static
    };
    if let Some(wc) = where_clause {
        let predicates = &wc.predicates;
        quote! { where #predicates, #extra }
    } else {
        quote! { where #extra }
    }
}
