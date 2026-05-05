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
/// Numeric fields (`u8`–`u128`, `i8`–`i128`, `usize`, `isize`, `f32`, `f64`)
/// use the plain field type. All other fields use `impl Into<FieldType>`, so
/// callers can pass `&str` where `String` is expected, for example.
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
/// #[display("error {code}: {message}")]
/// struct CodeError {
///     code: u32,
///     message: String,
/// }
/// // generates: pub fn new(code: u32, message: impl Into<String>) -> Self
///
/// let err = CodeError::new(404, "not found");  // &str accepted directly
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
///
/// # `#[from]` attribute
///
/// Generates a [`core::convert::From`] impl. Applied to a struct, it goes on the
/// struct itself; applied to an enum, it goes on individual variants.
///
/// For a **single-field** struct or variant, `From<FieldType>` is generated:
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[from]
/// struct IoError(std::io::Error);
/// // generates: impl From<std::io::Error> for IoError
///
/// #[derive(Error)]
/// enum AppError {
///     #[from]
///     Io(std::io::Error),
///     #[from]
///     Parse { source: std::num::ParseIntError },
/// }
/// // generates: impl From<std::io::Error> for AppError
/// //            impl From<std::num::ParseIntError> for AppError
/// ```
///
/// For a **multi-field** struct or variant, `From<(T1, T2, ...)>` is generated
/// with the tuple destructured into the fields:
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[from]
/// struct Detailed(String, u32);
/// // generates: impl From<(String, u32)> for Detailed
///
/// let err = Detailed::from(("oops".to_string(), 42));
/// ```
///
/// ## Defaults
///
/// `#[from(field = expr)]` (named fields) or `#[from(N = expr)]` (positional
/// fields) supply a compile-time value for specific fields, removing them from
/// the `From` type. Non-defaulted fields still determine the `From` type as
/// above. At least one field must remain non-defaulted.
///
/// Non-numeric default values are passed through [`Into`] so literals like
/// `"text"` work where `String` is expected. Numeric types (`u8`–`u128`,
/// `i8`–`i128`, `usize`, `isize`, `f32`, `f64`) are used directly.
///
/// ```rust,ignore
/// #[derive(Error)]
/// enum AppError {
///     // From<String>; code is always 404
///     #[from(code = 404)]
///     NotFound { msg: String, code: u32 },
///
///     // From<u32>; label is always "unknown"
///     #[from(0 = "unknown")]
///     Detailed(String, u32),
/// }
///
/// let e = AppError::from("page missing".to_string());
/// // → AppError::NotFound { msg: "page missing", code: 404 }
///
/// let e = AppError::from(503u32);
/// // → AppError::Detailed("unknown".to_string(), 503)
/// ```
///
/// Using `#[from]` on a unit struct or variant, or when all fields have
/// defaults, is a compile error.
///
/// # `#[subsets]` attribute
///
/// Generates `From<Self>` impls for a list of target types. Currently only
/// supported on enums.
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[subsets(Full)]
/// enum Partial {
///     Io(std::io::Error),
///     Parse { source: std::num::ParseIntError },
/// }
///
/// #[derive(Error)]
/// enum Full {
///     Io(std::io::Error),
///     Parse { source: std::num::ParseIntError },
///     Other(String),
/// }
/// // generates: impl From<Partial> for Full
/// ```
///
/// For **enums**, each variant of `Self` is mapped to the identically-named
/// variant in the target, forwarding all fields by position or name.
///
/// For **structs**, the struct's fields are forwarded positionally to a tuple
/// variant in the target whose name matches the struct:
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[subsets(Full)]
/// struct Io(std::io::Error);
///
/// #[derive(Error)]
/// enum Full {
///     Io(std::io::Error),
///     Other,
/// }
/// // generates: impl From<Io> for Full { fn from(value: Io) -> Self { Self::Io(value.0) } }
/// ```
///
/// The target type must contain every variant required; a mismatch is a
/// compile error. Multiple targets can be listed: `#[subsets(A, B, C)]`.
#[proc_macro_derive(Error, attributes(display, noctor, from, subsets))]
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
    let error = with_error_impl.then(|| error::expand(&input)).transpose()?;
    Ok(quote! { #display #error })
}
