use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, parse_macro_input};

mod display;
mod error;
mod main_;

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
/// # `#[ctor]` attribute
///
/// Generates an additional constructor alongside the default one. Combining
/// `#[ctor]` and `#[noctor]` on the same item is a compile error.
///
/// `#[ctor]` takes field defaults using the same syntax as `#[from]`:
/// `#[ctor(.field = expr)]` for named fields, `#[ctor(.N = expr)]` for positional
/// fields. Non-numeric default values are passed through [`Into`].
///
/// **On a struct**: generates the normal `new(all_fields)` plus
/// `with_defaults(non_defaulted_fields)` using the specified defaults for the
/// remaining fields.
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[ctor(.code = 0u32)]
/// struct Request {
///     msg: String,
///     code: u32,
/// }
/// // generates: pub fn new(msg: impl Into<String>, code: u32) -> Self
/// //            pub fn with_defaults(msg: impl Into<String>) -> Self  // .code = 0
/// ```
///
/// **On an enum variant**: generates the normal `foo(all_fields)` plus
/// `foo_with_defaults(non_defaulted_fields)`.
///
/// ```rust,ignore
/// #[derive(Error)]
/// enum AppError {
///     #[ctor(.code = 0u32)]
///     Request { msg: String, code: u32 },
/// }
/// // generates: pub fn request(msg: impl Into<String>, code: u32) -> Self
/// //            pub fn request_with_defaults(msg: impl Into<String>) -> Self
/// ```
///
/// **On an enum**: generates a `new` function that constructs the named variant,
/// applying the specified defaults. The variant name must come first in the
/// attribute, before any field defaults. Only one enum-level `#[ctor]` is allowed.
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[ctor(NotFound, .code = 404u32)]
/// enum AppError {
///     NotFound { msg: String, code: u32 },
///     Other,
/// }
/// // generates: pub fn new(msg: impl Into<String>) -> Self
/// //            (constructs AppError::NotFound { msg, code: 404 })
/// //
/// // per-variant constructors are still generated:
/// // pub fn not_found(msg: impl Into<String>, code: u32) -> Self
/// // pub fn other() -> Self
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
/// `#[from(.field = expr)]` (named fields) or `#[from(.N = expr)]` (positional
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
///     #[from(.code = 404)]
///     NotFound { msg: String, code: u32 },
///
///     // From<u32>; label is always "unknown"
///     #[from(.0 = "unknown")]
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
/// ## Explicit source type (`@Type`)
///
/// `#[from(@SomeType)]` generates `From<SomeType>` instead of deriving the
/// source type from the field types. Non-defaulted fields are filled from
/// the input using field access that mirrors the output layout:
///
/// - **Named fields**: `value.field_name` — `SomeType` must have a field of
///   the same name.
/// - **Unnamed (tuple) fields**: `value.0`, `value.1`, … — `SomeType` must
///   support positional field access (i.e. be a tuple struct). Defaulted
///   fields are skipped in the positional counter.
///
/// If all fields have defaults, the input argument is named `_value` (unused);
/// the `From` impl still accepts `SomeType` but ignores the value.
///
/// ```rust,ignore
/// pub struct NamedSrc { pub msg: String, pub code: u32 }
///
/// #[derive(Error)]
/// #[from(@NamedSrc)]
/// struct MyError { msg: String, code: u32 }
/// // generates: impl From<NamedSrc> for MyError
/// //   { fn from(value: NamedSrc) -> Self { Self { msg: value.msg, code: value.code } } }
///
/// pub struct TupleSrc(pub String, pub u32);
///
/// #[derive(Error)]
/// #[from(@TupleSrc, .1 = 404u32)]
/// struct NotFound(String, u32);
/// // field 1 is defaulted; positional counter skips it: value.0 → field 0, 404 → field 1
/// // generates: impl From<TupleSrc> for NotFound
/// //   { fn from(value: TupleSrc) -> Self { Self(value.0, 404) } }
/// ```
///
/// ### Field references (`.a = @.b`)
///
/// `.a = @.b` maps output field `a` to input field `b`, where `b` is accessed as
/// `value.b`. Both `a` and `b` can be a field name or a positional index.
/// Field references are only valid inside `#[from(@Type, ...)]`.
///
/// Like expr defaults, field-reference-mapped output fields do not consume a
/// slot in the positional counter; the counter advances only for fully
/// auto-assigned (unmapped) unnamed fields.
///
/// ```rust,ignore
/// pub struct AltSrc { pub author: String, pub status: u32 }
///
/// #[derive(Error)]
/// #[from(@AltSrc, .msg = @.author, .code = @.status)]
/// struct Renamed { msg: String, code: u32 }
/// // generates: Self { msg: value.author, code: value.status }
///
/// pub struct Src3(String, u32, String);
///
/// #[derive(Error)]
/// #[from(@Src3, .1 = @.2)]
/// struct Rearranged(String, String, u32);
/// // field 0: value.0 (auto, counter=0)
/// // field 1: value.2 (field ref)
/// // field 2: value.1 (auto, counter=1)
/// ```
///
/// ## Function-call form (`fn_path(args...)`)
///
/// `#[from(fn_path(args...))]` generates a `From` impl whose body delegates to
/// an external function. Each argument is either:
///
/// - `@Type` — a type that becomes part of the `From` input, replaced by
///   `value` / `value.0`, `value.1`, … in the call.
/// - An expression — passed verbatim in the function call.
///
/// The `From` input type is determined by the `@Type` arguments:
///
/// - **Zero** `@Type` args → `From<()>`, parameter named `_value`.
/// - **One** `@Type` arg → `From<T>`, body passes `value` directly.
/// - **Multiple** `@Type` args → `From<(T1, T2, ...)>`, body passes
///   `value.0`, `value.1`, … in declaration order.
///
/// The attribute is allowed on structs and enums but **not** on enum variants;
/// place it on the enum itself. Multiple fn-call attrs may appear on the same
/// item and coexist with the existing `#[from]` / `#[from(@Type, ...)]` forms.
///
/// ```rust,ignore
/// fn wrap_io(e: std::io::Error) -> MyError { MyError::Io(e) }
/// fn wrap_pair(s: String, n: u32) -> MyError { MyError::Pair(s, n) }
/// fn make_default() -> MyError { MyError::Unknown }
///
/// #[derive(Error)]
/// #[from(wrap_io(@std::io::Error))]
/// #[from(wrap_pair(@String, @u32))]
/// #[from(make_default())]
/// enum MyError { Io(std::io::Error), Pair(String, u32), Unknown }
///
/// // generates:
/// // impl From<std::io::Error> for MyError { fn from(value: …) -> Self { wrap_io(value) } }
/// // impl From<(String, u32)>  for MyError { fn from(value: …) -> Self { wrap_pair(value.0, value.1) } }
/// // impl From<()>             for MyError { fn from(_value: ()) -> Self { make_default() } }
/// ```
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
///
/// ## `into` variant instantiation expression
///
/// Each target may optionally be followed by `into VIE` to generate a `From`
/// impl whose body is a single expression rather than a `match`. When `into`
/// is used, any `#[subset_into]` attrs on the source variants are ignored.
///
/// The variant instantiation expression (VIE) has the same three forms as
/// `#[subset_into]`: `Variant`, `Variant(args...)`, or
/// `Variant { field: val, ... }`. Args may be:
///
/// - **`@`** — replaced by the input (`value`); valid for both struct and
///   enum sources.
/// - **`.f` or `@.f`** — replaced by `value.f` (field access); valid for
///   struct sources only.
/// - A **plain expression** — emitted verbatim.
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[subsets(Outer into Wrapped(.msg, .code))]
/// struct Inner { msg: String, code: u32 }
///
/// enum Outer { Wrapped(String, u32) }
/// // generates: impl From<Inner> for Outer {
/// //   fn from(value: Inner) -> Self { Outer::Wrapped(value.msg, value.code) }
/// // }
///
/// // Enum source — use @ to pass the whole value:
/// #[derive(Error)]
/// #[subsets(Box_ into Boxed(@), Direct)]
/// enum Source { A(String), B }
/// enum Box_ { Boxed(Source) }
/// enum Direct { A(String), B }
/// ```
///
/// ## `#[subset_into]` per-variant control
///
/// Place `#[subset_into]` on an individual enum variant to override the default
/// forwarding for that variant when generating the `From` impl.
///
/// - **Bare** `#[subset_into]` — same as the default: forward source fields to
///   the identically-named target variant (with `.into()` on each field).
/// - **Rename** `#[subset_into(OtherVariant)]` — forward source fields to a
///   differently-named target variant (with `.into()`).
/// - **Custom tuple** `#[subset_into(Variant(arg, ...))]` — construct the target
///   variant with an explicit argument list.
/// - **Custom named** `#[subset_into(Variant { field: arg, ... })]` — construct
///   the target variant using struct-literal syntax.
///
/// In custom tuple and named forms, each argument is either:
/// - A **field reference** (`.N` for positional, `.field` for named) — replaced
///   by the corresponding bound variable from the source variant, with `.into()`
///   applied.
/// - A **plain expression** — emitted verbatim, without `.into()`.
///
/// ```rust,ignore
/// #[derive(Error)]
/// #[subsets(Big)]
/// enum Small {
///     // rename: forward fields to Renamed with .into()
///     #[subset_into(Renamed)]
///     Item { code: u32 },
///
///     // field-ref: .0 → _0.into(), 99u32 verbatim
///     #[subset_into(WithDefault(.0, 99u32))]
///     Value(String),
///
///     // named field ref: .msg → msg.into()
///     #[subset_into(Pair(.msg, .code))]
///     Named { msg: String, code: u32 },
/// }
/// ```
#[proc_macro_derive(Error, attributes(display, noctor, ctor, from, subsets, subset_into))]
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

/// Derives [`core::convert::From`] impls for a struct or enum.
///
/// This is the standalone form of the `#[from]` helper attribute that is also
/// available on [`derive(Error)`]. Use it when you need `From` impls but do not
/// want the full `derive(Error)` derivation.
///
/// All forms of `#[from]` are supported — bare, defaults, explicit source type,
/// field references, and the function-call form. The rules are identical to those
/// documented under the `#[from]` attribute section of [`derive(Error)`].
///
/// ```rust,ignore
/// use errare::From;
///
/// #[derive(From)]
/// #[from]
/// struct Wrapper(String);
/// // generates: impl From<String> for Wrapper
///
/// #[derive(From)]
/// pub enum MyEnum {
///     #[from]
///     Str(String),
///     #[from(.code = 0)]
///     WithDefault { msg: String, code: u32 },
/// }
/// ```
#[proc_macro_derive(From, attributes(from))]
pub fn derive_from(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    error::from_impls(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Generates [`From`] impls for a list of target types without deriving [`Error`].
///
/// This is the standalone form of the `#[subsets(...)]` helper attribute on
/// [`derive(Error)`]. Use it when you need `From<Self> for Target` impls but
/// do not want (or cannot use) the full `derive(Error)` derivation.
///
/// The attribute takes a comma-separated list of target types. The rules for
/// what gets generated are identical to those documented on [`derive(Error)`]:
///
/// - **Enums**: each variant is matched by name and its fields forwarded to the
///   identically-named variant in the target.
/// - **Structs**: all fields are forwarded positionally to a tuple variant in
///   the target whose name matches the struct.
///
/// ```rust,ignore
/// use errare_derive::subsets;
///
/// #[subsets(Full)]
/// enum Partial {
///     Io(std::io::Error),
///     Parse { source: std::num::ParseIntError },
/// }
///
/// enum Full {
///     Io(std::io::Error),
///     Parse { source: std::num::ParseIntError },
///     Other(String),
/// }
/// // generates: impl From<Partial> for Full
/// ```
#[proc_macro_attribute]
pub fn subsets(args: TokenStream, input: TokenStream) -> TokenStream {
    let entries = parse_macro_input!(args with syn::punctuated::Punctuated::<error::SubsetsEntry, syn::Token![,]>::parse_terminated);
    let entries: Vec<error::SubsetsEntry> = entries.into_iter().collect();

    let mut derive_input: DeriveInput = parse_macro_input!(input);

    let from_impls =
        error::subsets_for(&derive_input, &entries).unwrap_or_else(syn::Error::into_compile_error);

    let strip_errors = error::strip_subset_into(&mut derive_input)
        .err()
        .map(syn::Error::into_compile_error);

    quote! {
        #derive_input
        #from_impls
        #strip_errors
    }
    .into()
}

/// Marks an async `main` function as the errare entry point.
///
/// Applies `#[tokio::main]` and wraps the body in [`errare::Errare::run`] with
/// [`errare::Config::default()`], establishing the Tokio task-local context used
/// by errare. Requires the `tokio` feature.
///
/// ```rust,ignore
/// #[errare::main]
/// async fn main() {
///     // tokio runtime and errare context are both available here
/// }
/// ```
#[proc_macro_attribute]
pub fn main(args: TokenStream, input: TokenStream) -> TokenStream {
    let _ = args;
    main_::expand(input.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand(input: DeriveInput, with_error_impl: bool) -> syn::Result<TokenStream2> {
    let display = display::expand(&input)?;
    let error = with_error_impl.then(|| error::expand(&input)).transpose()?;
    Ok(quote! { #display #error })
}
