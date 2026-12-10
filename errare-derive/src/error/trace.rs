use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;
use syn::{
    Attribute, Data, DeriveInput, Error, Ident, Meta, Result, Token, punctuated::Punctuated,
};

use super::util::{self_prefix, wildcard_pattern};

#[derive(Default, Clone, Debug)]
pub struct TraceFlags {
    pub mode: Option<TraceMode>,
    pub on_drop: bool,
    pub no_from: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TraceMode {
    Yes,
    No,
    Never,
}

impl TraceFlags {
    /// Flags for a variant: its mode if set, else the item's; other flags from either.
    pub fn resolve(&self, variant: &TraceFlags) -> Self {
        TraceFlags {
            mode: variant.mode.or(self.mode),
            on_drop: self.on_drop || variant.on_drop,
            no_from: self.no_from || variant.no_from,
        }
    }
}

/// An `Option<&Errare>`: the global errare, if there is one and its tracing mode says these
/// flags should be traced.
fn traced_global(flags: &TraceFlags) -> TokenStream2 {
    let never = flags.mode == Some(TraceMode::Never);
    let force = !never;
    let opt_in = flags.mode == Some(TraceMode::Yes);
    let opt_out = !never && flags.mode != Some(TraceMode::No);
    quote! {
        ::errare::Errare::get_global().ok().filter(|__g| match __g.config.tracing_mode {
            ::errare::TracingMode::Off => false,
            ::errare::TracingMode::Force => #force,
            ::errare::TracingMode::OptIn => #opt_in,
            ::errare::TracingMode::OptOut => #opt_out,
        })
    }
}

pub fn parse_trace_attrs(attrs: &[Attribute]) -> Result<TraceFlags> {
    let mut flags = TraceFlags::default();
    for attr in attrs {
        if !attr.path().is_ident("trace") {
            continue;
        }
        match &attr.meta {
            Meta::List(list) => {
                let names = list.parse_args_with(parse_trace_ident_list)?;
                for (name, span) in names {
                    match name.as_str() {
                        "yes" => set_mode(&mut flags, TraceMode::Yes, attr)?,
                        "no" => set_mode(&mut flags, TraceMode::No, attr)?,
                        "never" => set_mode(&mut flags, TraceMode::Never, attr)?,
                        "on-drop" => flags.on_drop = true,
                        "no-from" => flags.no_from = true,
                        other => {
                            return Err(Error::new(
                                span,
                                format!(
                                    "unknown `#[trace]` flag `{other}`; expected `yes`, `no`, `never`, `on-drop`, or `no-from`"
                                ),
                            ));
                        }
                    }
                }
            }
            Meta::Path(_) | Meta::NameValue(_) => {
                return Err(Error::new_spanned(attr, "expected `#[trace(...)]`"));
            }
        }
    }
    Ok(flags)
}

fn parse_trace_ident_list(input: syn::parse::ParseStream) -> Result<Vec<(String, Span)>> {
    let flags = Punctuated::<_, Token![,]>::parse_terminated_with(input, |input| {
        let first: Ident = input.parse()?;
        let name = if input.peek(Token![-]) {
            let _: Token![-] = input.parse()?;
            let second: Ident = input.parse()?;
            format!("{first}-{second}")
        } else {
            first.to_string()
        };
        Ok((name, first.span()))
    })?;
    Ok(flags.into_iter().collect())
}

fn set_mode(flags: &mut TraceFlags, mode: TraceMode, attr: &Attribute) -> Result<()> {
    if flags.mode.is_some() {
        return Err(Error::new_spanned(
            attr,
            "conflicting trace mode: at most one of `yes`, `no`, `never` is allowed",
        ));
    }
    flags.mode = Some(mode);
    Ok(())
}

/// Whether errare was built with its `tracing` feature, which turns on this crate's.
///
/// Decided here, when the macro expands, rather than by emitting `#[cfg(feature = "tracing")]`:
/// an emitted `cfg` is read against the features of the crate using the derive, which neither
/// knows nor declares errare's, and so is warned about as unexpected and never true.
const TRACING: bool = cfg!(feature = "tracing");

/// Emits a `tracing::error!` event, with `backtrace` and `context` fields if the runtime
/// `tracing_level` asks for them (a `None` field is not recorded).
///
/// **Precondition:** `__g: &::errare::Errare` must be bound in the surrounding scope.
fn trace_event_tokens(fixed_fields: TokenStream2, message: &str) -> TokenStream2 {
    quote! {
        {
            let __errare_bt = if __g.config.tracing_level.backtrace() {
                let __bt = ::std::backtrace::Backtrace::force_capture();
                if __bt.status() == ::std::backtrace::BacktraceStatus::Captured {
                    Some(__bt)
                } else {
                    None
                }
            } else {
                None
            };
            let __errare_ctx = if __g.config.tracing_level.context() {
                __g.config.context.clone_debug()
            } else {
                None
            };
            ::errare::__private::tracing::error!(
                #fixed_fields
                backtrace = __errare_bt.as_ref().map(::errare::__private::tracing::field::display),
                context = __errare_ctx.as_ref().map(::errare::__private::tracing::field::debug),
                #message
            )
        }
    }
}

/// Wraps a constructor body to emit a tracing event after the error is created.
/// The `body` is expected to evaluate to the constructed error value.
pub fn with_trace_ctor(
    body: TokenStream2,
    type_ref: &TokenStream2,
    flags: &TraceFlags,
) -> TokenStream2 {
    if !TRACING {
        return body;
    }
    let global = traced_global(flags);
    let fixed = quote! { error_type = ::core::any::type_name::<#type_ref>(), };
    let emit = trace_event_tokens(fixed, "errare: creating error");
    quote! {
        let __errare_result = { #body };
        if let Some(__g) = #global {
            #emit
        }
        __errare_result
    }
}

/// Emits a tracing event before a From impl body, while the input `value` is still accessible;
/// when `is_single` is true, the event includes the input formatted with Debug. When
/// `flags.no_from` is true, or errare is built without `tracing`, returns `body` unchanged.
pub fn with_trace_from(
    body: TokenStream2,
    from_ty: &TokenStream2,
    to_ref: &TokenStream2,
    is_single: bool,
    flags: &TraceFlags,
) -> TokenStream2 {
    if !TRACING || flags.no_from {
        return body;
    }
    let global = traced_global(flags);
    let input = is_single.then(|| quote! { input = ?value, });
    let fixed = quote! {
        #input
        from_type = ::core::any::type_name::<#from_ty>(),
        to_type = ::core::any::type_name::<#to_ref>(),
    };
    let emit = trace_event_tokens(fixed, "errare: error conversion");
    quote! {
        if let Some(__g) = #global {
            #emit
        }
        #body
    }
}

/// A `#[trace(on-drop)]` on the item or any variant, whatever the `tracing` feature, so that code
/// which can't be combined with a `Drop` impl fails the same way in every build. Invalid
/// `#[trace]` attributes are reported by the derive.
pub fn on_drop_attr(input: &DeriveInput) -> Option<&Attribute> {
    let variants = match &input.data {
        Data::Enum(data) => Some(&data.variants),
        _ => None,
    };
    input
        .attrs
        .iter()
        .chain(variants.into_iter().flatten().flat_map(|v| &v.attrs))
        .find(|attr| parse_trace_attrs(core::slice::from_ref(attr)).is_ok_and(|f| f.on_drop))
}

/// Generates an `impl Drop` for the type if any `on_drop` flag is set.
/// Generates nothing when errare is built without `tracing`.
pub fn drop_impl_for(input: &DeriveInput, item_trace: &TraceFlags) -> Result<TokenStream2> {
    if !TRACING {
        return Ok(quote! {});
    }
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let body = match &input.data {
        Data::Struct(_) => {
            if !item_trace.on_drop {
                return Ok(quote! {});
            }
            let global = traced_global(item_trace);
            let fixed = quote! { error_type = ::core::any::type_name::<#name #ty_generics>(), };
            let emit = trace_event_tokens(fixed, "errare: destroying error");
            quote! {
                if let Some(__g) = #global {
                    #emit
                }
            }
        }
        Data::Enum(data) => {
            let variant_flags: Vec<(&syn::Variant, TraceFlags)> = data
                .variants
                .iter()
                .map(|v| Ok((v, item_trace.resolve(&parse_trace_attrs(&v.attrs)?))))
                .collect::<Result<_>>()?;

            if !variant_flags.iter().any(|(_, f)| f.on_drop) {
                return Ok(quote! {});
            }

            let arms = variant_flags.iter().map(|(v, flags)| {
                let vname = &v.ident;
                let pattern = wildcard_pattern(self_prefix(Some(vname)), &v.fields);
                if !flags.on_drop {
                    return quote! { #pattern => {} };
                }
                let global = traced_global(flags);
                let vname_str = vname.to_string();
                let fixed = quote! {
                    error_type = ::core::any::type_name::<#name #ty_generics>(),
                    variant = #vname_str,
                };
                let emit = trace_event_tokens(fixed, "errare: destroying error");
                quote! {
                    #pattern => if let Some(__g) = #global {
                        #emit
                    }
                }
            });
            quote! {
                match self {
                    #(#arms),*
                }
            }
        }
        Data::Union(_) => return Ok(quote! {}),
    };
    Ok(quote! {
        impl #impl_generics Drop for #name #ty_generics #where_clause {
            fn drop(&mut self) {
                #body
            }
        }
    })
}
