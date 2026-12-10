use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::{
    Attribute, Error, Expr, Field, Fields, Ident, Index, LitInt, Result, Type, WhereClause,
    parse::ParseStream,
};

pub struct FromDefault {
    pub key: FromDefaultKey,
    pub value: FromDefaultValue,
}

#[derive(PartialEq)]
pub enum FromDefaultKey {
    Named(Ident),
    Index(usize),
}

pub enum FromDefaultValue {
    Expr(Expr),
    FieldRef(FromDefaultKey),
    ContextRef(Ident),
}

/// Parses the `name` or `N` following a `.` in a field reference.
impl syn::parse::Parse for FromDefaultKey {
    fn parse(input: ParseStream) -> Result<Self> {
        if input.peek(LitInt) {
            let lit: LitInt = input.parse()?;
            Ok(FromDefaultKey::Index(lit.base10_parse()?))
        } else if input.peek(Ident) {
            Ok(FromDefaultKey::Named(input.parse()?))
        } else {
            Err(input.error("expected field name or index after `.`"))
        }
    }
}

/// Emits the key as a field access member, i.e., `name` or `N` in `value.name` / `value.N`.
impl ToTokens for FromDefaultKey {
    fn to_tokens(&self, tokens: &mut TokenStream2) {
        match self {
            FromDefaultKey::Named(n) => n.to_tokens(tokens),
            FromDefaultKey::Index(i) => Index::from(*i).to_tokens(tokens),
        }
    }
}

/// Parses a `*.key` context lookup, if one comes next.
pub fn parse_context_ref(input: ParseStream) -> Result<Option<Ident>> {
    if !(input.peek(syn::Token![*]) && input.peek2(syn::Token![.])) {
        return Ok(None);
    }
    let _: syn::Token![*] = input.parse()?;
    let _: syn::Token![.] = input.parse()?;
    Ok(Some(input.parse()?))
}

impl syn::parse::Parse for FromDefault {
    fn parse(input: ParseStream) -> Result<Self> {
        let _: syn::Token![.] = input.parse()?;
        let key = input.parse()?;
        let _: syn::Token![=] = input.parse()?;
        let value = if input.peek(syn::Token![@]) {
            let _: syn::Token![@] = input.parse()?;
            let _: syn::Token![.] = input.parse()?;
            FromDefaultValue::FieldRef(input.parse()?)
        } else if let Some(key) = parse_context_ref(input)? {
            FromDefaultValue::ContextRef(key)
        } else {
            FromDefaultValue::Expr(input.parse()?)
        };
        Ok(FromDefault { key, value })
    }
}

impl FromDefaultKey {
    /// Whether this names the `i`th field: names match named fields, indexes unnamed fields.
    pub fn matches(&self, i: usize, field: &Field) -> bool {
        match (self, &field.ident) {
            (FromDefaultKey::Named(n), Some(f)) => n == f,
            (FromDefaultKey::Index(j), None) => *j == i,
            _ => false,
        }
    }

    pub fn is_in(&self, fields: &Fields) -> bool {
        fields.iter().enumerate().any(|(i, f)| self.matches(i, f))
    }
}

/// The default for the `i`th field.
pub fn field_default<'a>(
    defaults: &'a [FromDefault],
    i: usize,
    field: &Field,
) -> Option<&'a FromDefaultValue> {
    defaults
        .iter()
        .find(|d| d.key.matches(i, field))
        .map(|d| &d.value)
}

/// Errors if a default names a field which `fields` doesn't have, or one already given a default.
pub fn check_defaults(defaults: &[FromDefault], fields: &Fields, attr: &Attribute) -> Result<()> {
    for (j, d) in defaults.iter().enumerate() {
        let key = &d.key;
        let error = |msg: &str| {
            Err(Error::new_spanned(
                attr,
                format!("{msg} `{}`", quote! { #key }),
            ))
        };
        if defaults[..j].iter().any(|e| e.key == d.key) {
            return error("more than one default for field");
        }
        if !d.key.is_in(fields) {
            return error("no field");
        }
    }
    Ok(())
}

/// The value supplied by an expression or context default; `None` if the field is not
/// defaulted or is a field reference.
pub fn default_value(default: Option<&FromDefaultValue>, ty: &Type) -> Option<TokenStream2> {
    match default? {
        FromDefaultValue::Expr(expr) => Some(apply_default(expr, ty)),
        FromDefaultValue::ContextRef(key) => Some(context_ref_tokens(key)),
        FromDefaultValue::FieldRef(_) => None,
    }
}

/// Builds `prefix { a: v0, b: v1 }`, `prefix(v0, v1)`, or `prefix` with one value per field.
pub fn construct(
    prefix: TokenStream2,
    fields: &Fields,
    values: impl IntoIterator<Item = TokenStream2>,
) -> TokenStream2 {
    let values = values.into_iter();
    match fields {
        Fields::Named(named) => {
            let names = named.named.iter().map(|f| &f.ident);
            quote! { #prefix { #(#names: #values),* } }
        }
        Fields::Unnamed(_) => quote! { #prefix(#(#values),*) },
        Fields::Unit => prefix,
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

/// `prefix { a, b }`, `prefix(_0, _1)`, or `prefix`, binding every field.
pub fn binding_pattern(prefix: TokenStream2, fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let names = named.named.iter().map(|f| &f.ident);
            quote! { #prefix { #(#names),* } }
        }
        Fields::Unnamed(unnamed) => {
            let vars = (0..unnamed.unnamed.len()).map(unnamed_field_var);
            quote! { #prefix(#(#vars),*) }
        }
        Fields::Unit => prefix,
    }
}

/// `prefix { .. }`, `prefix(..)`, or `prefix`.
pub fn wildcard_pattern(prefix: TokenStream2, fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(_) => quote! { #prefix { .. } },
        Fields::Unnamed(_) => quote! { #prefix(..) },
        Fields::Unit => prefix,
    }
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

/// The context value for `key`, or the type's default if there is no global or no such value:
/// lookups happen while handling errors, so they mustn't panic.
pub fn context_ref_tokens(key: &Ident) -> TokenStream2 {
    let key_str = key.to_string();
    quote! {
        ::errare::Errare::get_global()
            .ok()
            .and_then(|__errare_global| __errare_global.get_context(#key_str).ok())
            .unwrap_or_default()
    }
}

/// Records a `From` conversion of `value` in debug metadata. The generated function must be
/// `#[track_caller]`, so that the metadata gets the user's location.
pub fn with_debug_conversion(body: TokenStream2) -> TokenStream2 {
    quote! {
        let __errare_from = ::errare::__private::conversion_source(&value);
        let __errare_result = { #body };
        ::errare::__private::track_conversion(__errare_from, &__errare_result);
        __errare_result
    }
}

pub fn from_where_clause(
    from_ty: &TokenStream2,
    where_clause: Option<&WhereClause>,
) -> TokenStream2 {
    let predicates = where_clause.into_iter().flat_map(|wc| &wc.predicates);
    quote! { where #(#predicates,)* #from_ty: ::core::fmt::Debug }
}
