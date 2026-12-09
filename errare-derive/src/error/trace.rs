use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Error, Fields, Ident, Meta, Result};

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

#[derive(Clone)]
pub struct ResolvedTrace {
    pub mode: Option<TraceMode>,
    pub on_drop: bool,
    pub no_from: bool,
}

impl ResolvedTrace {
    pub fn from_item(flags: &TraceFlags) -> Self {
        ResolvedTrace {
            mode: flags.mode,
            on_drop: flags.on_drop,
            no_from: flags.no_from,
        }
    }

    pub fn resolve(item: &TraceFlags, variant: &TraceFlags) -> Self {
        ResolvedTrace {
            mode: variant.mode.or(item.mode),
            on_drop: item.on_drop || variant.on_drop,
            no_from: item.no_from || variant.no_from,
        }
    }
}

// Returns (force_arm, off_arm, opt_in_arm, opt_out_arm) as compile-time booleans.
fn trace_mode_arms(resolved: &ResolvedTrace) -> (bool, bool, bool, bool) {
    let never = resolved.mode == Some(TraceMode::Never);
    let yes = resolved.mode == Some(TraceMode::Yes);
    let no = resolved.mode == Some(TraceMode::No);
    (!never, false, yes, !no && !never)
}

pub fn parse_trace_attrs(attrs: &[Attribute]) -> Result<TraceFlags> {
    let mut flags = TraceFlags::default();
    for attr in attrs {
        if !attr.path().is_ident("trace") {
            continue;
        }
        match &attr.meta {
            Meta::Path(_) => {}
            Meta::List(list) => {
                let names = list.parse_args_with(parse_trace_ident_list)?;
                for (name, span) in names {
                    match name.as_str() {
                        "yes" => set_mode(&mut flags, TraceMode::Yes, attr)?,
                        "no" => set_mode(&mut flags, TraceMode::No, attr)?,
                        "never" => set_mode(&mut flags, TraceMode::Never, attr)?,
                        "on-drop" | "ondrop" => flags.on_drop = true,
                        "no-from" | "nofrom" => flags.no_from = true,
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
            Meta::NameValue(_) => {
                return Err(Error::new_spanned(
                    attr,
                    "expected `#[trace]` or `#[trace(...)]`",
                ));
            }
        }
    }
    Ok(flags)
}

fn parse_trace_ident_list(input: syn::parse::ParseStream) -> Result<Vec<(String, Span)>> {
    use syn::Token;
    let mut result = Vec::new();
    while !input.is_empty() {
        let first: Ident = input.parse()?;
        let span = first.span();
        let name = if input.peek(Token![-]) {
            let _: Token![-] = input.parse()?;
            let second: Ident = input.parse()?;
            format!("{first}-{second}")
        } else {
            first.to_string()
        };
        result.push((name, span));
        if input.peek(Token![,]) {
            let _: Token![,] = input.parse()?;
        }
    }
    Ok(result)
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

/// Generates a 4-branch match that emits a `tracing::error!` event, conditionally
/// including `backtrace` and `context` fields based on the runtime `tracing_level`.
///
/// **Precondition:** `__g: &'static ::errare::Errare` must be bound in the surrounding scope.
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
            match (__errare_bt.as_ref(), __errare_ctx.as_ref()) {
                (Some(__bt), Some(__ctx)) => ::tracing::error!(
                    #fixed_fields backtrace = %__bt, context = ?__ctx, #message
                ),
                (Some(__bt), None) => ::tracing::error!(
                    #fixed_fields backtrace = %__bt, #message
                ),
                (None, Some(__ctx)) => ::tracing::error!(
                    #fixed_fields context = ?__ctx, #message
                ),
                (None, None) => ::tracing::error!(
                    #fixed_fields #message
                ),
            }
        }
    }
}

/// Wraps a constructor body to emit a tracing event after the error is created.
/// The `body` is expected to evaluate to the constructed error value.
pub fn with_trace_ctor(
    body: TokenStream2,
    type_ref: &TokenStream2,
    resolved: &ResolvedTrace,
) -> TokenStream2 {
    if !TRACING {
        return body;
    }
    let (force_b, _off_b, opt_in_b, opt_out_b) = trace_mode_arms(resolved);
    let fixed = quote! { error_type = ::core::any::type_name::<#type_ref>(), };
    let emit = trace_event_tokens(fixed, "errare: creating error");
    quote! {
        let __errare_result = { #body };
        {
            if let Ok(__g) = ::errare::Errare::get_global() {
                let __errare_should_trace = match __g.config.tracing_mode {
                    ::errare::TracingMode::Off    => false,
                    ::errare::TracingMode::Force  => #force_b,
                    ::errare::TracingMode::OptIn  => #opt_in_b,
                    ::errare::TracingMode::OptOut => #opt_out_b,
                };
                if __errare_should_trace {
                    #emit
                }
            }
        }
        __errare_result
    }
}

/// Wraps a From impl body with tracing events bracketing error construction.
///
/// - Event 1 fires before the body (input `value` is still accessible).
/// - Event 2 fires after the body.
/// - When `is_single` is true, event 1 includes the input value formatted with Debug.
/// - When `resolved.no_from` is true, or errare is built without `tracing`, returns `body`
///   unchanged.
pub fn with_trace_from(
    body: TokenStream2,
    from_ty: &TokenStream2,
    to_ref: &TokenStream2,
    is_single: bool,
    resolved: &ResolvedTrace,
) -> TokenStream2 {
    if !TRACING || resolved.no_from {
        return body;
    }
    let (force_b, _off_b, opt_in_b, opt_out_b) = trace_mode_arms(resolved);
    let fixed1 = if is_single {
        quote! {
            input = ?value,
            from_type = ::core::any::type_name::<#from_ty>(),
            to_type = ::core::any::type_name::<#to_ref>(),
        }
    } else {
        quote! {
            from_type = ::core::any::type_name::<#from_ty>(),
            to_type = ::core::any::type_name::<#to_ref>(),
        }
    };
    let fixed2 = quote! {
        from_type = ::core::any::type_name::<#from_ty>(),
        to_type = ::core::any::type_name::<#to_ref>(),
    };
    let event1_emit = trace_event_tokens(fixed1, "errare: error conversion");
    let event2_emit = trace_event_tokens(fixed2, "errare: error conversion done");
    quote! {
        let __errare_should_trace_from = if let Ok(__g) = ::errare::Errare::get_global() {
            match __g.config.tracing_mode {
                ::errare::TracingMode::Off    => false,
                ::errare::TracingMode::Force  => #force_b,
                ::errare::TracingMode::OptIn  => #opt_in_b,
                ::errare::TracingMode::OptOut => #opt_out_b,
            }
        } else { false };
        if __errare_should_trace_from {
            if let Ok(__g) = ::errare::Errare::get_global() {
                #event1_emit
            }
        }
        let __errare_result = { #body };
        if __errare_should_trace_from {
            if let Ok(__g) = ::errare::Errare::get_global() {
                #event2_emit
            }
        }
        __errare_result
    }
}

/// Generates an `impl Drop` for the type if any `on_drop` flag is set.
/// Generates nothing when errare is built without `tracing`.
pub fn drop_impl_for(input: &DeriveInput, item_trace: &TraceFlags) -> Result<TokenStream2> {
    if !TRACING {
        return Ok(quote! {});
    }
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    match &input.data {
        Data::Struct(_) => {
            let resolved = ResolvedTrace::from_item(item_trace);
            if !resolved.on_drop {
                return Ok(quote! {});
            }
            let (force_b, _off_b, opt_in_b, opt_out_b) = trace_mode_arms(&resolved);
            let fixed = quote! { error_type = ::core::any::type_name::<#name #ty_generics>(), };
            let emit = trace_event_tokens(fixed, "errare: destroying error");
            Ok(quote! {
                impl #impl_generics Drop for #name #ty_generics #where_clause {
                    fn drop(&mut self) {
                        if let Ok(__g) = ::errare::Errare::get_global() {
                            let __should = match __g.config.tracing_mode {
                                ::errare::TracingMode::Off    => false,
                                ::errare::TracingMode::Force  => #force_b,
                                ::errare::TracingMode::OptIn  => #opt_in_b,
                                ::errare::TracingMode::OptOut => #opt_out_b,
                            };
                            if __should {
                                #emit
                            }
                        }
                    }
                }
            })
        }
        Data::Enum(data) => {
            let variant_resolved: Vec<(&syn::Variant, ResolvedTrace)> = data
                .variants
                .iter()
                .map(|v| -> Result<(&syn::Variant, ResolvedTrace)> {
                    let vflags = parse_trace_attrs(&v.attrs)?;
                    let resolved = ResolvedTrace::resolve(item_trace, &vflags);
                    Ok((v, resolved))
                })
                .collect::<Result<_>>()?;

            if !variant_resolved.iter().any(|(_, r)| r.on_drop) {
                return Ok(quote! {});
            }

            let arms: Vec<TokenStream2> = variant_resolved
                .iter()
                .map(|(v, resolved)| {
                    let vname = &v.ident;
                    let pattern = variant_wildcard_pattern(vname, &v.fields);
                    if !resolved.on_drop {
                        return quote! { #pattern => {} };
                    }
                    let (force_b, _off_b, opt_in_b, opt_out_b) = trace_mode_arms(resolved);
                    let vname_str = vname.to_string();
                    let fixed = quote! {
                        error_type = ::core::any::type_name::<#name #ty_generics>(),
                        variant = #vname_str,
                    };
                    let emit = trace_event_tokens(fixed, "errare: destroying error");
                    quote! {
                        #pattern => {
                            let __should = match __g.config.tracing_mode {
                                ::errare::TracingMode::Off    => false,
                                ::errare::TracingMode::Force  => #force_b,
                                ::errare::TracingMode::OptIn  => #opt_in_b,
                                ::errare::TracingMode::OptOut => #opt_out_b,
                            };
                            if __should {
                                #emit
                            }
                        }
                    }
                })
                .collect();

            Ok(quote! {
                impl #impl_generics Drop for #name #ty_generics #where_clause {
                    fn drop(&mut self) {
                        if let Ok(__g) = ::errare::Errare::get_global() {
                            match self {
                                #(#arms),*
                            }
                        }
                    }
                }
            })
        }
        Data::Union(_) => Ok(quote! {}),
    }
}

fn variant_wildcard_pattern(vname: &Ident, fields: &Fields) -> TokenStream2 {
    match fields {
        Fields::Named(_) => quote! { Self::#vname { .. } },
        Fields::Unnamed(_) => quote! { Self::#vname(..) },
        Fields::Unit => quote! { Self::#vname },
    }
}
