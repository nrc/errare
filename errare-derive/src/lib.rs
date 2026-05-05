use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, parse_macro_input};

mod display;
mod error;

/// Derives [`core::error::Error`] and [`core::fmt::Display`] for a struct or enum.
///
/// The `Display` impl follows the same rules as [`derive(Display)`]: the
/// `#[display("...")]` attribute controls formatting, and without it the type
/// or variant name is used. See [`derive(Display)`] for full details.
///
/// # Constructor functions
///
/// A `pub fn new(...)` is generated for structs and a `pub fn variant_name(...)`
/// (snake_case) is generated for each enum variant. Arguments match the fields
/// of the struct or variant.
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[display("not found: {id}")]
/// struct NotFound {
///     id: u32,
/// }
/// // generates: pub fn new(id: u32) -> Self
///
/// let err = NotFound::new(42);
/// ```
///
/// ```rust,ignore
/// #[derive(Error)]
/// enum AppError {
///     #[display("not found: {id}")]
///     NotFound { id: u32 },
///     #[display("timed out")]
///     TimedOut,
/// }
/// // generates: pub fn not_found(id: u32) -> Self
/// //            pub fn timed_out() -> Self
///
/// let err = AppError::not_found(42);
/// ```
///
/// # `#[noctor]` attribute
///
/// Suppresses constructor generation. On a struct or enum it suppresses all
/// constructors; on an individual variant it suppresses only that variant's
/// constructor.
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[noctor]
/// struct Manual {
///     msg: String,
/// } // no new() generated
///
/// #[derive(Error)]
/// enum Mixed {
///     #[noctor]
///     Internal,  // no internal() generated
///     Public,    // pub fn public() -> Self is generated
/// }
/// ```

#[proc_macro_derive(Error, attributes(display, noctor))]
pub fn derive_error(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input, true)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives [`core::fmt::Display`] for a struct or enum.
///
/// # `#[display("...")]` attribute
///
/// Controls the display string. The argument is a standard Rust format string.
///
/// For **structs**, named fields are referenced by name and unnamed (tuple)
/// fields by zero-based index:
///
/// ```rust,ignore
/// #[derive(Display)]
/// #[display("error {code}: {message}")]
/// struct CodeError {
///     code: u32,
///     message: String,
/// }
///
/// #[derive(Display)]
/// #[display("value out of range: {0}")]
/// struct RangeError(i64);
/// ```
///
/// For **enums**, `#[display]` may appear either on the enum itself (one
/// format string applied to all variants) or on individual variants, but not
/// both. Variant fields are referenced the same way as struct fields.
///
/// ```rust,ignore
/// #[derive(Display)]
/// enum Status {
///     #[display("ok")]
///     Ok,
///     #[display("failed: {reason}")]
///     Failed { reason: String },
///     #[display("code {0}")]
///     Code(u32),
/// }
/// ```
///
/// # Default behaviour
///
/// Without `#[display]`, an item uses its name for the `Display` impl.
///
/// ```rust,ignore
/// #[derive(Display)]
/// struct Timeout; // displays "Timeout"
///
/// #[derive(Display)]
/// enum Direction { North, South } // North displays "North", etc.
/// ```
#[proc_macro_derive(Display, attributes(display))]
pub fn derive_display(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(input, false)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand(input: DeriveInput, with_error_impl: bool) -> syn::Result<TokenStream2> {
    let display = display::expand(&input)?;
    let error = with_error_impl.then(|| error::expand(&input));
    Ok(quote! { #display #error })
}
