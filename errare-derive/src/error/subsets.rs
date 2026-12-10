use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;
use syn::{
    Data, DeriveInput, Error, Expr, Fields, Ident, Member, Meta, Pat, Result, parse::Parse,
    punctuated::Punctuated,
};

use super::{
    trace::on_drop_attr,
    util::{
        FromDefaultKey, binding_pattern, context_ref_tokens, from_where_clause, parse_context_ref,
        unnamed_field_var, with_debug_conversion,
    },
};

mod kw {
    syn::custom_keyword!(into);
}

// ── Variant instantiation expressions ────────────────────────────────────────

/// A variant instantiation expression (VIE): `Variant`, `Variant(args...)`, or
/// `Variant { field: arg, ... }`, generic over the kind of argument.
pub(crate) struct Vie<A> {
    variant: Ident,
    fields: VieFields<A>,
}

enum VieFields<A> {
    Unit,
    Tuple(Vec<A>),
    Named(Vec<(Ident, A)>),
}

impl<A: Parse> Parse for Vie<A> {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let variant: Ident = input.parse()?;
        let fields = if input.peek(syn::token::Paren) {
            let inner;
            syn::parenthesized!(inner in input);
            VieFields::Tuple(
                Punctuated::<A, syn::Token![,]>::parse_terminated(&inner)?
                    .into_iter()
                    .collect(),
            )
        } else if input.peek(syn::token::Brace) {
            let inner;
            syn::braced!(inner in input);
            let named =
                Punctuated::<(Ident, A), syn::Token![,]>::parse_terminated_with(&inner, |input| {
                    let name: Ident = input.parse()?;
                    let _: syn::Token![:] = input.parse()?;
                    Ok((name, input.parse()?))
                })?;
            VieFields::Named(named.into_iter().collect())
        } else {
            VieFields::Unit
        };
        Ok(Vie { variant, fields })
    }
}

impl<A> Vie<A> {
    fn args(&self) -> Vec<&A> {
        match &self.fields {
            VieFields::Unit => vec![],
            VieFields::Tuple(args) => args.iter().collect(),
            VieFields::Named(fields) => fields.iter().map(|(_, a)| a).collect(),
        }
    }

    /// `target::Variant(...)` etc., with each argument emitted by `emit`.
    fn construct(
        &self,
        target: &syn::Path,
        mut emit: impl FnMut(&A) -> Result<TokenStream2>,
    ) -> Result<TokenStream2> {
        let vname = &self.variant;
        Ok(match &self.fields {
            VieFields::Unit => quote! { #target::#vname },
            VieFields::Tuple(args) => {
                let args = args.iter().map(emit).collect::<Result<Vec<_>>>()?;
                quote! { #target::#vname(#(#args),*) }
            }
            VieFields::Named(fields) => {
                let names = fields.iter().map(|(n, _)| n);
                let args = fields
                    .iter()
                    .map(|(_, a)| emit(a))
                    .collect::<Result<Vec<_>>>()?;
                quote! { #target::#vname { #(#names: #args),* } }
            }
        })
    }
}

/// An argument in an `into` VIE (for `#[subsets(Target into VIE)]`).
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

impl Parse for IntoVieArg {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let at = input.peek(syn::Token![@]);
        if at {
            let _: syn::Token![@] = input.parse()?;
        }
        if input.peek(syn::Token![.]) {
            let _: syn::Token![.] = input.parse()?;
            let span = input.span();
            Ok(IntoVieArg::FieldAccess(input.parse()?, span))
        } else if at {
            Ok(IntoVieArg::InputValue)
        } else if let Some(key) = parse_context_ref(input)? {
            Ok(IntoVieArg::ContextRef(key))
        } else {
            Ok(IntoVieArg::Expr(input.parse()?))
        }
    }
}

fn emit_into_vie_arg(arg: &IntoVieArg, is_struct: bool) -> Result<TokenStream2> {
    match arg {
        IntoVieArg::InputValue => Ok(quote! { ::core::convert::Into::into(value) }),
        IntoVieArg::FieldAccess(key, span) => {
            if !is_struct {
                return Err(Error::new(
                    *span,
                    "`.field` access in `into` is only valid when the source is a struct; \
                     use `@` to pass the whole enum value",
                ));
            }
            Ok(quote! { ::core::convert::Into::into(value.#key) })
        }
        IntoVieArg::Expr(expr) => Ok(quote! { #expr }),
        IntoVieArg::ContextRef(key) => Ok(context_ref_tokens(key)),
    }
}

/// `impl From<Self> for target`, converting `value` with `body`.
fn from_self_impl(input: &DeriveInput, target: &syn::Path, body: TokenStream2) -> TokenStream2 {
    let name = &input.ident;
    let (impl_generics, ty_generics, _) = input.generics.split_for_impl();
    let from_ty = quote! { #name #ty_generics };
    let wc = from_where_clause(&from_ty, input.generics.where_clause.as_ref());
    let body = with_debug_conversion(body);
    quote! {
        impl #impl_generics ::core::convert::From<#from_ty> for #target #wc {
            // Variant fields are bound whether or not `#[subset_into]` uses them.
            #[allow(unused_variables)]
            #[track_caller]
            fn from(value: #from_ty) -> Self { #body }
        }
    }
}

// ── SubsetsEntry ──────────────────────────────────────────────────────────────

/// One entry in `#[subsets(TypeA into VIE, TypeB, ...)]`.
pub(crate) struct SubsetsEntry {
    pub(crate) target: syn::Path,
    into_vie: Option<Vie<IntoVieArg>>,
}

impl syn::parse::Parse for SubsetsEntry {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let target: syn::Path = input.parse()?;
        let into_vie = if input.peek(kw::into) {
            let _: kw::into = input.parse()?;
            Some(input.parse()?)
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
    FieldRef(FromDefaultKey, Span),
    Expr(Expr),
    ContextRef(Ident),
}

impl Parse for SubsetIntoArg {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        if input.peek(syn::Token![.]) {
            let _: syn::Token![.] = input.parse()?;
            let span = input.span();
            Ok(SubsetIntoArg::FieldRef(input.parse()?, span))
        } else if let Some(key) = parse_context_ref(input)? {
            Ok(SubsetIntoArg::ContextRef(key))
        } else {
            Ok(SubsetIntoArg::Expr(input.parse()?))
        }
    }
}

/// One arm in a `#[subset_into(Pat => expr, ...)]` pattern-match form.
pub(crate) struct PatternArm {
    pub(crate) pat: Pat,
    pub(crate) expr: Expr,
}

impl Parse for PatternArm {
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
    Vie(Vie<SubsetIntoArg>),
    /// `#[subset_into(Pat => expr, Pat => expr, ...)]`
    PatternMatch(Vec<PatternArm>),
}

impl Parse for SubsetIntoTarget {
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

        Ok(SubsetIntoTarget::Vie(input.parse()?))
    }
}

fn emit_arg(arg: &SubsetIntoArg) -> TokenStream2 {
    match arg {
        SubsetIntoArg::FieldRef(FromDefaultKey::Index(i), _) => {
            let var = unnamed_field_var(*i);
            quote! { #var.into() }
        }
        SubsetIntoArg::FieldRef(FromDefaultKey::Named(name), _) => quote! { #name.into() },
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

/// The `#[subset_into]` on `attrs`, if there is one; there may be only one.
fn get_subset_into(attrs: &[syn::Attribute]) -> Result<Option<SubsetIntoTarget>> {
    let mut found = attrs.iter().filter(|a| a.path().is_ident("subset_into"));
    let Some(attr) = found.next() else {
        return Ok(None);
    };
    if let Some(second) = found.next() {
        return Err(Error::new_spanned(
            second,
            "only one `#[subset_into]` attribute is allowed",
        ));
    }
    parse_subset_into_attr(attr)
}

/// Generates match arms for one source variant using an explicit `#[subset_into]` target.
///
/// Returns a vec of arms: one for `Vie`, one per `PatternArm` for `PatternMatch`.
/// Source fields are bound by name / positional var so exprs in `si.fields` can reference them.
/// A bare variant name forwards the source fields with `.into()` (rename, or the default).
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
                // One field takes the pattern as is; more take a tuple pattern, one per field.
                let pats = match (v_fields, &arm.pat) {
                    (Fields::Unnamed(f), pat) if f.unnamed.len() == 1 => quote! { #pat },
                    (Fields::Unnamed(f), Pat::Tuple(t)) if t.elems.len() == f.unnamed.len() => {
                        let elems = &t.elems;
                        quote! { #elems }
                    }
                    (Fields::Unnamed(f), pat) => {
                        return Err(Error::new_spanned(
                            pat,
                            format!(
                                "expected a tuple pattern with {} elements, one per field",
                                f.unnamed.len()
                            ),
                        ));
                    }
                    (_, pat) => {
                        return Err(Error::new_spanned(
                            pat,
                            "`#[subset_into(Pat => ...)]` is only valid on tuple variants",
                        ));
                    }
                };
                let args = call
                    .args
                    .iter()
                    .map(|a| quote! { ::core::convert::Into::into(#a) });
                Ok(quote! { #name::#vname(#pats) => #target::#target_vname(#(#args),*) })
            })
            .collect(),
        SubsetIntoTarget::Vie(vie) => {
            for arg in vie.args() {
                if let SubsetIntoArg::FieldRef(key, span) = arg
                    && !key.is_in(v_fields)
                {
                    return Err(Error::new(
                        *span,
                        format!("variant `{vname}` has no field `{}`", quote! { #key }),
                    ));
                }
            }

            // A bare variant name forwards the source fields.
            let construct = match (&vie.fields, v_fields) {
                (VieFields::Unit, Fields::Named(named)) => {
                    let target_vname = &vie.variant;
                    let fnames = named.named.iter().map(|f| &f.ident);
                    let fnames2 = fnames.clone();
                    quote! { #target::#target_vname { #(#fnames: #fnames2.into()),* } }
                }
                (VieFields::Unit, Fields::Unnamed(unnamed)) => {
                    let target_vname = &vie.variant;
                    let vars = (0..unnamed.unnamed.len()).map(unnamed_field_var);
                    quote! { #target::#target_vname(#(#vars.into()),*) }
                }
                _ => vie.construct(target, |a| Ok(emit_arg(a)))?,
            };

            let pat = binding_pattern(quote! { #name::#vname }, v_fields);
            Ok(vec![quote! { #pat => #construct }])
        }
    }
}

/// Removes (and checks) `#[subset_into]` attributes for the standalone `#[subsets]`, unless a
/// later `#[subsets]` on the item still needs them.
pub(crate) fn strip_subset_into(input: &mut DeriveInput) -> Result<()> {
    if input.attrs.iter().any(|a| {
        a.path()
            .segments
            .last()
            .is_some_and(|s| s.ident == "subsets")
    }) {
        return Ok(());
    }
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

/// The entries of every `#[subsets]` attribute.
fn get_subsets_attrs(attrs: &[syn::Attribute]) -> Result<Vec<SubsetsEntry>> {
    let mut entries = vec![];
    for attr in attrs.iter().filter(|a| a.path().is_ident("subsets")) {
        let Meta::List(list) = &attr.meta else {
            return Err(Error::new_spanned(
                attr,
                "expected `#[subsets(TypeA, TypeB, ...)]`",
            ));
        };
        entries.extend(
            list.parse_args_with(Punctuated::<SubsetsEntry, syn::Token![,]>::parse_terminated)?,
        );
    }
    Ok(entries)
}

fn subset_into_attrs(input: &DeriveInput) -> impl Iterator<Item = &syn::Attribute> {
    let variants = match &input.data {
        Data::Enum(data) => Some(&data.variants),
        _ => None,
    };
    variants
        .into_iter()
        .flatten()
        .flat_map(|v| &v.attrs)
        .filter(|a| a.path().is_ident("subset_into"))
}

/// Whether the `From` impl for `entry` moves fields out of the source value (conservatively: a
/// field may be `Copy`).
fn moves_fields(input: &DeriveInput, entry: &SubsetsEntry) -> bool {
    match (&entry.into_vie, &input.data) {
        (Some(vie), _) => vie
            .args()
            .iter()
            .any(|a| matches!(a, IntoVieArg::FieldAccess(..))),
        (None, Data::Enum(data)) => data.variants.iter().any(|v| !v.fields.is_empty()),
        (None, Data::Struct(data)) => !data.fields.is_empty(),
        (None, Data::Union(_)) => false,
    }
}

pub(crate) fn subsets_for(input: &DeriveInput, entries: &[SubsetsEntry]) -> Result<TokenStream2> {
    let name = &input.ident;
    let on_drop = on_drop_attr(input).is_some();
    if matches!(input.data, Data::Union(_)) {
        return Err(Error::new_spanned(
            name,
            "`#[subsets]` cannot be used on unions",
        ));
    }

    entries
        .iter()
        .map(|entry| {
            let target = &entry.target;

            if on_drop && moves_fields(input, entry) {
                return Err(Error::new_spanned(
                    target,
                    "`#[subsets]` can't move fields out of a type with `#[trace(on-drop)]`, \
                     because it implements `Drop`; use `into Variant(@)` to convert the whole value",
                ));
            }

            let body = match (&entry.into_vie, &input.data) {
                (Some(vie), data) => {
                    let is_struct = matches!(data, Data::Struct(_));
                    vie.construct(target, |a| emit_into_vie_arg(a, is_struct))?
                }
                (None, Data::Enum(data)) => {
                    let arms = data
                        .variants
                        .iter()
                        .map(|v| {
                            let vname = &v.ident;
                            // No attribute is a rename to the same variant.
                            let si = get_subset_into(&v.attrs)?.unwrap_or_else(|| {
                                SubsetIntoTarget::Vie(Vie {
                                    variant: vname.clone(),
                                    fields: VieFields::Unit,
                                })
                            });
                            subset_into_arm(name, target, vname, &v.fields, &si)
                        })
                        .collect::<Result<Vec<_>>>()?
                        .into_iter()
                        .flatten();
                    quote! { match value { #(#arms,)* } }
                }
                (None, Data::Struct(data)) => {
                    let fields = data.fields.iter().enumerate().map(|(i, f)| {
                        let member = f.ident.clone().map_or(Member::Unnamed(i.into()), Member::Named);
                        quote! { value.#member.into() }
                    });
                    if data.fields.is_empty() {
                        quote! { Self::#name }
                    } else {
                        quote! { Self::#name(#(#fields),*) }
                    }
                }
                (None, Data::Union(_)) => unreachable!(),
            };
            Ok(from_self_impl(input, target, body))
        })
        .collect()
}

pub(super) fn subsets_impls(input: &DeriveInput) -> Result<TokenStream2> {
    let entries = get_subsets_attrs(&input.attrs)?;
    if entries.is_empty() {
        if let Some(attr) = subset_into_attrs(input).next() {
            return Err(Error::new_spanned(
                attr,
                "`#[subset_into]` is only used with `#[subsets]`",
            ));
        }
        return Ok(quote! {});
    }
    subsets_for(input, &entries)
}
