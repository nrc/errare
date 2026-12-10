use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Error, Fields, Ident, LitStr, Result};

use crate::error::util::{binding_pattern, self_prefix, wildcard_pattern};

pub fn expand(input: &DeriveInput) -> Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let fmt_body = match &input.data {
        Data::Struct(data) => {
            let display = get_display_attr(&input.attrs)?;
            let arm = fmt_arm(quote! { Self }, name, &data.fields, display);
            quote! { match self { #arm } }
        }
        Data::Enum(data) => {
            let variant_displays = data
                .variants
                .iter()
                .map(|v| get_display_attr(&v.attrs))
                .collect::<Result<Vec<_>>>()?;
            if let Some(lit) = get_display_attr(&input.attrs)? {
                if let Some(vlit) = variant_displays.iter().flatten().next() {
                    return Err(Error::new_spanned(
                        vlit,
                        "cannot use #[display] on both the enum and its variants",
                    ));
                }
                quote! { write!(__errare_f, #lit) }
            } else if data.variants.is_empty() {
                quote! { unreachable!() }
            } else {
                let arms = data
                    .variants
                    .iter()
                    .zip(variant_displays)
                    .map(|(v, display)| {
                        fmt_arm(self_prefix(Some(&v.ident)), &v.ident, &v.fields, display)
                    });
                quote! { match self { #(#arms,)* } }
            }
        }
        Data::Union(_) => {
            return Err(Error::new_spanned(
                name,
                "Display cannot be derived for unions",
            ));
        }
    };

    Ok(quote! {
        impl #impl_generics ::core::fmt::Display for #name #ty_generics #where_clause {
            // Fields are bound whether or not the format string uses them.
            #[allow(unused_variables)]
            fn fmt(&self, __errare_f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                #fmt_body
            }
        }
    })
}

/// A match arm for `prefix` (`Self` or `Self::Variant`): its `#[display]` format, or `name`.
fn fmt_arm(
    prefix: TokenStream2,
    name: &Ident,
    fields: &Fields,
    display: Option<LitStr>,
) -> TokenStream2 {
    match display {
        Some(lit) => {
            let lit = match fields {
                Fields::Unnamed(_) => rewrite_numeric_captures(&lit),
                _ => lit,
            };
            let pat = binding_pattern(prefix, fields);
            quote! { #pat => write!(__errare_f, #lit) }
        }
        None => {
            let pat = wildcard_pattern(prefix, fields);
            let name = name.to_string();
            quote! { #pat => __errare_f.write_str(#name) }
        }
    }
}

fn get_display_attr(attrs: &[Attribute]) -> Result<Option<LitStr>> {
    let mut displays = attrs.iter().filter(|attr| attr.path().is_ident("display"));
    let display = displays.next();
    if let Some(second) = displays.next() {
        return Err(Error::new_spanned(
            second,
            "only one `#[display]` attribute is allowed",
        ));
    }
    display.map(|attr| attr.parse_args::<LitStr>()).transpose()
}

/// Rewrites {N} and {N:spec} to {_N} and {_N:spec} so that plain numeric
/// references like {0} in user-written format strings resolve to the _0, _1,
/// ... locals we bind for unnamed fields.
fn rewrite_numeric_captures(lit: &LitStr) -> LitStr {
    let src = lit.value();
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push_str("{{");
            }
            '{' => {
                let mut arg = String::new();
                let mut tail = String::new();
                let mut closed = false;

                loop {
                    match chars.next() {
                        None => break,
                        Some('}') => {
                            closed = true;
                            break;
                        }
                        Some(':') => {
                            tail.push(':');
                            // Collect format spec, respecting one level of nested {} for
                            // dynamic width/precision like {0:>width$}.
                            let mut depth = 0usize;
                            loop {
                                match chars.next() {
                                    None => break,
                                    Some('{') => {
                                        depth += 1;
                                        tail.push('{');
                                    }
                                    Some('}') if depth > 0 => {
                                        depth -= 1;
                                        tail.push('}');
                                    }
                                    Some('}') => {
                                        closed = true;
                                        break;
                                    }
                                    Some(c) => tail.push(c),
                                }
                            }
                            break;
                        }
                        Some(c) => arg.push(c),
                    }
                }

                let is_numeric = !arg.is_empty() && arg.chars().all(|c| c.is_ascii_digit());
                out.push('{');
                if is_numeric {
                    out.push('_');
                }
                out.push_str(&arg);
                out.push_str(&tail);
                if closed {
                    out.push('}');
                }
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push_str("}}");
            }
            _ => out.push(ch),
        }
    }

    LitStr::new(&out, lit.span())
}
