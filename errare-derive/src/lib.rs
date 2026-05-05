use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Fields, LitStr, parse_macro_input};

/// Derive macro generating an impl of `core::error::Error`.
#[proc_macro_derive(Error, attributes(display))]
pub fn derive_error(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn get_display_attr(attrs: &[Attribute]) -> syn::Result<Option<LitStr>> {
    attrs
        .iter()
        .find(|attr| attr.path().is_ident("display"))
        .map(|attr| attr.parse_args::<LitStr>())
        .transpose()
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

fn fmt_expr_for_struct_fields(fields: &Fields, lit: &LitStr) -> TokenStream2 {
    match fields {
        Fields::Named(named) => {
            let field_names: Vec<_> = named
                .named
                .iter()
                .map(|f| f.ident.as_ref().unwrap())
                .collect();
            quote! {
                let Self { #(#field_names,)* .. } = self;
                write!(f, #lit)
            }
        }
        Fields::Unnamed(unnamed) => {
            let lit = rewrite_numeric_captures(lit);
            let field_vars: Vec<_> = (0..unnamed.unnamed.len())
                .map(|i| quote::format_ident!("_{}", i))
                .collect();
            let indices: Vec<syn::Index> =
                (0..unnamed.unnamed.len()).map(syn::Index::from).collect();
            quote! {
                #(let #field_vars = &self.#indices;)*
                write!(f, #lit)
            }
        }
        Fields::Unit => quote! { write!(f, #lit) },
    }
}

fn fmt_arm_for_variant(variant: &syn::Variant, lit: &LitStr) -> TokenStream2 {
    let vname = &variant.ident;
    match &variant.fields {
        Fields::Named(named) => {
            let field_names: Vec<_> = named
                .named
                .iter()
                .map(|f| f.ident.as_ref().unwrap())
                .collect();
            quote! {
                Self::#vname { #(#field_names,)* .. } => write!(f, #lit)
            }
        }
        Fields::Unnamed(unnamed) => {
            let lit = rewrite_numeric_captures(lit);
            let field_vars: Vec<_> = (0..unnamed.unnamed.len())
                .map(|i| quote::format_ident!("_{}", i))
                .collect();
            quote! {
                Self::#vname(#(#field_vars,)*) => write!(f, #lit)
            }
        }
        Fields::Unit => quote! {
            Self::#vname => write!(f, #lit)
        },
    }
}

fn expand(input: DeriveInput) -> syn::Result<TokenStream2> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let name_str = name.to_string();

    let fmt_body = match &input.data {
        Data::Struct(data) => {
            if let Some(lit) = get_display_attr(&input.attrs)? {
                fmt_expr_for_struct_fields(&data.fields, &lit)
            } else {
                quote! { f.write_str(#name_str) }
            }
        }
        Data::Enum(data) => {
            let enum_display = get_display_attr(&input.attrs)?;

            if let Some(lit) = enum_display {
                if let Some(vlit) = data
                    .variants
                    .iter()
                    .find_map(|v| get_display_attr(&v.attrs).transpose())
                    .transpose()?
                {
                    return Err(syn::Error::new_spanned(
                        &vlit,
                        "cannot use #[display] on both the enum and its variants",
                    ));
                }
                quote! { write!(f, #lit) }
            } else {
                let arms: Vec<TokenStream2> = data
                    .variants
                    .iter()
                    .map(|v| {
                        let vname = &v.ident;
                        let vname_str = vname.to_string();
                        if let Some(lit) = get_display_attr(&v.attrs)? {
                            Ok(fmt_arm_for_variant(v, &lit))
                        } else {
                            Ok(match &v.fields {
                                Fields::Named(_) => quote! {
                                    Self::#vname { .. } => f.write_str(#vname_str)
                                },
                                Fields::Unnamed(_) => quote! {
                                    Self::#vname(..) => f.write_str(#vname_str)
                                },
                                Fields::Unit => quote! {
                                    Self::#vname => f.write_str(#vname_str)
                                },
                            })
                        }
                    })
                    .collect::<syn::Result<_>>()?;

                quote! {
                    match self {
                        #(#arms,)*
                    }
                }
            }
        }
        Data::Union(_) => {
            return Err(syn::Error::new_spanned(
                name,
                "Error cannot be derived for unions",
            ));
        }
    };

    Ok(quote! {
        impl #impl_generics ::core::fmt::Display for #name #ty_generics #where_clause {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                #fmt_body
            }
        }

        impl #impl_generics ::core::error::Error for #name #ty_generics #where_clause {}
    })
}
