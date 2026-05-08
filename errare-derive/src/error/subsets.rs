use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;
use syn::{
    Data, DeriveInput, Error, Expr, Fields, Ident, Index, LitInt, Meta, Pat, Result,
    punctuated::Punctuated,
};

use super::util::{FromDefaultKey, context_ref_tokens, unnamed_field_var};

mod kw {
    syn::custom_keyword!(into);
}

// ── IntoVIE types (for `#[subsets(Target into VIE)]`) ────────────────────────

/// An argument in an `into` variant instantiation expression (VIE).
///
/// - `@` → `value` (the whole input); valid for both struct and enum sources.
/// - `@.f` or `.f` → `value.f` (field access); valid for struct sources only.
/// - anything else → verbatim expression.
pub(crate) enum IntoVieArg {
    InputValue,
    FieldAccess(FromDefaultKey, Span),
    Expr(Expr),
    ContextRef(Ident),
}

impl syn::parse::Parse for IntoVieArg {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        if input.peek(syn::Token![@]) {
            let _: syn::Token![@] = input.parse()?;
            if input.peek(syn::Token![.]) {
                let _: syn::Token![.] = input.parse()?;
                let (key, span) = parse_key_with_span(input)?;
                Ok(IntoVieArg::FieldAccess(key, span))
            } else {
                Ok(IntoVieArg::InputValue)
            }
        } else if input.peek(syn::Token![.]) {
            let _: syn::Token![.] = input.parse()?;
            let (key, span) = parse_key_with_span(input)?;
            Ok(IntoVieArg::FieldAccess(key, span))
        } else if input.peek(syn::Token![*]) && input.peek2(syn::Token![.]) {
            let _: syn::Token![*] = input.parse()?;
            let _: syn::Token![.] = input.parse()?;
            let key: Ident = input.parse()?;
            Ok(IntoVieArg::ContextRef(key))
        } else {
            Ok(IntoVieArg::Expr(input.parse()?))
        }
    }
}

fn parse_key_with_span(input: syn::parse::ParseStream) -> Result<(FromDefaultKey, Span)> {
    if input.peek(LitInt) {
        let lit: LitInt = input.parse()?;
        let span = lit.span();
        Ok((FromDefaultKey::Index(lit.base10_parse()?), span))
    } else {
        let name: Ident = input.parse()?;
        let span = name.span();
        Ok((FromDefaultKey::Named(name), span))
    }
}

enum IntoVieFields {
    Unit,
    Tuple(Vec<IntoVieArg>),
    Named(Vec<(Ident, IntoVieArg)>),
}

struct IntoVIENamedField {
    name: Ident,
    value: IntoVieArg,
}

impl syn::parse::Parse for IntoVIENamedField {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let name: Ident = input.parse()?;
        let _: syn::Token![:] = input.parse()?;
        let value: IntoVieArg = input.parse()?;
        Ok(IntoVIENamedField { name, value })
    }
}

struct IntoVie {
    variant: Ident,
    fields: IntoVieFields,
}

impl syn::parse::Parse for IntoVie {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let variant: Ident = input.parse()?;
        let fields = if input.peek(syn::token::Paren) {
            let inner;
            syn::parenthesized!(inner in input);
            let args = Punctuated::<IntoVieArg, syn::Token![,]>::parse_terminated(&inner)?
                .into_iter()
                .collect();
            IntoVieFields::Tuple(args)
        } else if input.peek(syn::token::Brace) {
            let inner;
            syn::braced!(inner in input);
            let named = Punctuated::<IntoVIENamedField, syn::Token![,]>::parse_terminated(&inner)?
                .into_iter()
                .map(|f| (f.name, f.value))
                .collect();
            IntoVieFields::Named(named)
        } else {
            IntoVieFields::Unit
        };
        Ok(IntoVie { variant, fields })
    }
}

fn vie_uses_input(vie: &IntoVie) -> bool {
    let uses = |a: &IntoVieArg| !matches!(a, IntoVieArg::Expr(_) | IntoVieArg::ContextRef(_));
    match &vie.fields {
        IntoVieFields::Unit => false,
        IntoVieFields::Tuple(args) => args.iter().any(uses),
        IntoVieFields::Named(fields) => fields.iter().any(|(_, v)| uses(v)),
    }
}

fn emit_into_vie_arg(arg: &IntoVieArg, is_struct: bool) -> Result<TokenStream2> {
    match arg {
        IntoVieArg::InputValue => Ok(quote! { value }),
        IntoVieArg::FieldAccess(key, span) => {
            if !is_struct {
                return Err(Error::new(
                    *span,
                    "`.field` access in `into` is only valid when the source is a struct; \
                     use `@` to pass the whole enum value",
                ));
            }
            Ok(match key {
                FromDefaultKey::Named(name) => quote! { value.#name },
                FromDefaultKey::Index(i) => {
                    let idx = Index::from(*i);
                    quote! { value.#idx }
                }
            })
        }
        IntoVieArg::Expr(expr) => Ok(quote! { #expr }),
        IntoVieArg::ContextRef(key) => Ok(context_ref_tokens(key)),
    }
}

fn subsets_from_into_vie(
    input: &DeriveInput,
    target: &syn::Path,
    vie: &IntoVie,
) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let is_struct = matches!(input.data, Data::Struct(_));
    let vname = &vie.variant;
    let param = if vie_uses_input(vie) {
        quote! { value }
    } else {
        quote! { _value }
    };

    let construct = match &vie.fields {
        IntoVieFields::Unit => quote! { #target::#vname },
        IntoVieFields::Tuple(args) => {
            let emitted: Result<Vec<_>> = args
                .iter()
                .map(|a| emit_into_vie_arg(a, is_struct))
                .collect();
            let emitted = emitted?;
            quote! { #target::#vname(#(#emitted),*) }
        }
        IntoVieFields::Named(fields) => {
            let names: Vec<_> = fields.iter().map(|(n, _)| n).collect();
            let emitted: Result<Vec<_>> = fields
                .iter()
                .map(|(_, v)| emit_into_vie_arg(v, is_struct))
                .collect();
            let emitted = emitted?;
            quote! { #target::#vname { #(#names: #emitted),* } }
        }
    };

    Ok(quote! {
        impl #impl_generics ::core::convert::From<#name #ty_generics> for #target #where_clause {
            fn from(#param: #name #ty_generics) -> Self {
                #construct
            }
        }
    })
}

// ── SubsetsEntry ──────────────────────────────────────────────────────────────

/// One entry in `#[subsets(TypeA into VIE, TypeB, ...)]`.
pub(crate) struct SubsetsEntry {
    pub(crate) target: syn::Path,
    into_vie: Option<IntoVie>,
}

impl syn::parse::Parse for SubsetsEntry {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let target: syn::Path = input.parse()?;
        let into_vie = if input.peek(kw::into) {
            let _: kw::into = input.parse()?;
            Some(input.parse::<IntoVie>()?)
        } else {
            None
        };
        Ok(SubsetsEntry { target, into_vie })
    }
}

// ── subset_into attribute ─────────────────────────────────────────────────────

/// One argument in a `#[subset_into(Variant(...))]` list.
/// `.N` or `.field` is a field reference (replaced by the bound var with `.into()`);
/// anything else is a verbatim expression.
pub(crate) enum SubsetIntoArg {
    FieldRef(FromDefaultKey),
    Expr(Expr),
    ContextRef(Ident),
}

impl syn::parse::Parse for SubsetIntoArg {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        if input.peek(syn::Token![.]) {
            let _: syn::Token![.] = input.parse()?;
            let key = if input.peek(LitInt) {
                let lit: LitInt = input.parse()?;
                FromDefaultKey::Index(lit.base10_parse()?)
            } else {
                FromDefaultKey::Named(input.parse()?)
            };
            Ok(SubsetIntoArg::FieldRef(key))
        } else if input.peek(syn::Token![*]) && input.peek2(syn::Token![.]) {
            let _: syn::Token![*] = input.parse()?;
            let _: syn::Token![.] = input.parse()?;
            let key: Ident = input.parse()?;
            Ok(SubsetIntoArg::ContextRef(key))
        } else {
            Ok(SubsetIntoArg::Expr(input.parse()?))
        }
    }
}

/// The fields part of a `#[subset_into(Variant...)]` argument.
pub(crate) enum SubsetIntoFields {
    Unit,
    Tuple(Vec<SubsetIntoArg>),
    Named(Vec<(Ident, SubsetIntoArg)>),
}

/// One arm in a `#[subset_into(Pat => expr, ...)]` pattern-match form.
pub(crate) struct PatternArm {
    pub(crate) pat: Pat,
    pub(crate) expr: Expr,
}

impl syn::parse::Parse for PatternArm {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let pat = Pat::parse_multi_with_leading_vert(input)?;
        let _: syn::Token![=>] = input.parse()?;
        let expr: Expr = input.parse()?;
        Ok(PatternArm { pat, expr })
    }
}

/// Parsed content of a `#[subset_into(...)]` argument — either a variant instantiation
/// expression or a comma-separated list of `pattern => expression` arms.
pub(crate) enum SubsetIntoTarget {
    /// `#[subset_into(Variant)]`, `#[subset_into(Variant(...))]`, or
    /// `#[subset_into(Variant { ... })]`
    Vie {
        variant: Ident,
        fields: SubsetIntoFields,
    },
    /// `#[subset_into(Pat => expr, Pat => expr, ...)]`
    PatternMatch(Vec<PatternArm>),
}

struct NamedField {
    name: Ident,
    value: SubsetIntoArg,
}

impl syn::parse::Parse for NamedField {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let name: Ident = input.parse()?;
        let _: syn::Token![:] = input.parse()?;
        let value: SubsetIntoArg = input.parse()?;
        Ok(NamedField { name, value })
    }
}

impl syn::parse::Parse for SubsetIntoTarget {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        // Detect pattern-match mode: a leading Pat (possibly OR'd with `|`) followed by `=>`.
        // `=>` never appears in the old VIE syntax, so this is unambiguous.
        // Use parse_multi_with_leading_vert to match what PatternArm parsing does, so that
        // OR patterns like `0 | 1 => Arm()` are correctly detected.
        let fork = input.fork();
        if Pat::parse_multi_with_leading_vert(&fork).is_ok() && fork.peek(syn::Token![=>]) {
            let arms = Punctuated::<PatternArm, syn::Token![,]>::parse_terminated(input)?;
            return Ok(SubsetIntoTarget::PatternMatch(arms.into_iter().collect()));
        }

        let variant: Ident = input.parse()?;
        let fields = if input.peek(syn::token::Paren) {
            let inner;
            syn::parenthesized!(inner in input);
            let args = Punctuated::<SubsetIntoArg, syn::Token![,]>::parse_terminated(&inner)?
                .into_iter()
                .collect();
            SubsetIntoFields::Tuple(args)
        } else if input.peek(syn::token::Brace) {
            let inner;
            syn::braced!(inner in input);
            let named = Punctuated::<NamedField, syn::Token![,]>::parse_terminated(&inner)?
                .into_iter()
                .map(|f| (f.name, f.value))
                .collect();
            SubsetIntoFields::Named(named)
        } else {
            SubsetIntoFields::Unit
        };
        Ok(SubsetIntoTarget::Vie { variant, fields })
    }
}

fn emit_arg(arg: &SubsetIntoArg) -> TokenStream2 {
    match arg {
        SubsetIntoArg::FieldRef(FromDefaultKey::Index(i)) => {
            let var = unnamed_field_var(*i);
            quote! { #var.into() }
        }
        SubsetIntoArg::FieldRef(FromDefaultKey::Named(name)) => quote! { #name.into() },
        SubsetIntoArg::Expr(expr) => quote! { #expr },
        SubsetIntoArg::ContextRef(key) => context_ref_tokens(key),
    }
}

/// Returns `Ok(Some(target))` if the attr is `#[subset_into(Variant...)]`,
/// `Ok(None)` if it is bare `#[subset_into]`, or an error for invalid syntax.
fn parse_subset_into_attr(attr: &syn::Attribute) -> Result<Option<SubsetIntoTarget>> {
    match &attr.meta {
        Meta::Path(_) => Ok(None),
        Meta::List(list) => Ok(Some(list.parse_args::<SubsetIntoTarget>()?)),
        Meta::NameValue(_) => Err(Error::new_spanned(
            attr,
            "expected `#[subset_into]` or `#[subset_into(Variant(...))]`",
        )),
    }
}

/// Returns the first `#[subset_into]` on `attrs`, or `None` if absent.
fn get_subset_into(attrs: &[syn::Attribute]) -> Result<Option<SubsetIntoTarget>> {
    for attr in attrs {
        if !attr.path().is_ident("subset_into") {
            continue;
        }
        return parse_subset_into_attr(attr);
    }
    Ok(None)
}

/// Generates match arms for one source variant using an explicit `#[subset_into]` target.
///
/// Returns a vec of arms: one for `Vie`, one per `PatternArm` for `PatternMatch`.
/// Source fields are bound by name / positional var so exprs in `si.fields` can reference them.
/// `SubsetIntoFields::Unit` means "forward source fields unchanged" (rename only).
fn subset_into_arm(
    name: &Ident,
    target: &syn::Path,
    vname: &Ident,
    v_fields: &Fields,
    si: &SubsetIntoTarget,
) -> Result<Vec<TokenStream2>> {
    match si {
        SubsetIntoTarget::PatternMatch(pattern_arms) => pattern_arms
            .iter()
            .map(|arm| {
                let Expr::Call(call) = &arm.expr else {
                    return Err(Error::new_spanned(
                        &arm.expr,
                        "expected a call expression of the form `Variant(args...)`",
                    ));
                };
                let Expr::Path(func_path) = call.func.as_ref() else {
                    return Err(Error::new_spanned(
                        call.func.as_ref(),
                        "expected an unqualified variant name",
                    ));
                };
                if func_path.qself.is_some() || func_path.path.segments.len() != 1 {
                    return Err(Error::new_spanned(
                        &func_path.path,
                        "expected an unqualified variant name",
                    ));
                }
                let target_vname = &func_path.path.segments[0].ident;
                let pat = &arm.pat;
                let args = &call.args;
                Ok(quote! { #name::#vname(#pat) => #target::#target_vname(#args) })
            })
            .collect(),
        SubsetIntoTarget::Vie {
            variant: target_vname,
            fields,
        } => {
            let bind_pat = match v_fields {
                Fields::Named(named) => {
                    let fnames: Vec<_> = named
                        .named
                        .iter()
                        .map(|f| f.ident.as_ref().unwrap())
                        .collect();
                    quote! { { #(#fnames),* } }
                }
                Fields::Unnamed(unnamed) => {
                    let vars: Vec<_> = (0..unnamed.unnamed.len()).map(unnamed_field_var).collect();
                    quote! { (#(#vars),*) }
                }
                Fields::Unit => quote! {},
            };

            let construct = match fields {
                SubsetIntoFields::Unit => match v_fields {
                    Fields::Named(named) => {
                        let fnames: Vec<_> = named
                            .named
                            .iter()
                            .map(|f| f.ident.as_ref().unwrap())
                            .collect();
                        quote! { #target::#target_vname { #(#fnames: #fnames.into()),* } }
                    }
                    Fields::Unnamed(unnamed) => {
                        let vars: Vec<_> =
                            (0..unnamed.unnamed.len()).map(unnamed_field_var).collect();
                        quote! { #target::#target_vname(#(#vars.into()),*) }
                    }
                    Fields::Unit => quote! { #target::#target_vname },
                },
                SubsetIntoFields::Tuple(args) => {
                    let emitted: Vec<_> = args.iter().map(emit_arg).collect();
                    quote! { #target::#target_vname(#(#emitted),*) }
                }
                SubsetIntoFields::Named(fields) => {
                    let names: Vec<_> = fields.iter().map(|(n, _)| n).collect();
                    let emitted: Vec<_> = fields.iter().map(|(_, v)| emit_arg(v)).collect();
                    quote! { #target::#target_vname { #(#names: #emitted),* } }
                }
            };

            Ok(vec![quote! { #name::#vname #bind_pat => #construct }])
        }
    }
}

/// Strips all `#[subset_into]` attrs from enum variant attrs, parsing and validating each one.
/// Returns an error if any attr has invalid syntax.
pub(crate) fn strip_subset_into(input: &mut DeriveInput) -> Result<()> {
    let Data::Enum(data) = &mut input.data else {
        return Ok(());
    };
    let mut error: Option<syn::Error> = None;
    for variant in &mut data.variants {
        variant.attrs.retain(|attr| {
            if !attr.path().is_ident("subset_into") {
                return true;
            }
            if let Err(e) = parse_subset_into_attr(attr) {
                match error.as_mut() {
                    Some(existing) => existing.combine(e),
                    None => error = Some(e),
                }
            }
            false
        });
    }
    match error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

// ── subsets attribute ─────────────────────────────────────────────────────────

fn get_subsets_attr(attrs: &[syn::Attribute]) -> Result<Option<Vec<SubsetsEntry>>> {
    let Some(attr) = attrs.iter().find(|a| a.path().is_ident("subsets")) else {
        return Ok(None);
    };
    match &attr.meta {
        Meta::List(list) => {
            let entries =
                list.parse_args_with(Punctuated::<SubsetsEntry, syn::Token![,]>::parse_terminated)?;
            Ok(Some(entries.into_iter().collect()))
        }
        _ => Err(Error::new_spanned(
            attr,
            "expected `#[subsets(TypeA, TypeB, ...)]`",
        )),
    }
}

pub(crate) fn subsets_for(input: &DeriveInput, entries: &[SubsetsEntry]) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    entries
        .iter()
        .map(|entry| {
            let target = &entry.target;

            if let Some(vie) = &entry.into_vie {
                return subsets_from_into_vie(input, target, vie);
            }

            match &input.data {
                Data::Enum(data) => {
                    let arms: Vec<TokenStream2> = data
                        .variants
                        .iter()
                        .map(|v| -> Result<Vec<TokenStream2>> {
                            let vname = &v.ident;
                            match get_subset_into(&v.attrs)? {
                                Some(si) => {
                                    subset_into_arm(name, target, vname, &v.fields, &si)
                                }
                                None => Ok(vec![match &v.fields {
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
                                        let vars: Vec<_> = (0..unnamed.unnamed.len())
                                            .map(unnamed_field_var)
                                            .collect();
                                        quote! {
                                            #name::#vname(#(#vars),*) => #target::#vname(#(#vars),*)
                                        }
                                    }
                                    Fields::Unit => quote! {
                                        #name::#vname => #target::#vname
                                    },
                                }]),
                            }
                        })
                        .collect::<Result<Vec<_>>>()?
                        .into_iter()
                        .flatten()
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
                }
                Data::Struct(data) => {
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
                }
                Data::Union(_) => unreachable!("subsets cannot be derived for unions"),
            }
        })
        .collect()
}

pub(super) fn subsets_impls(input: &DeriveInput) -> Result<TokenStream2> {
    let Some(entries) = get_subsets_attr(&input.attrs)? else {
        return Ok(quote! {});
    };
    subsets_for(input, &entries)
}
