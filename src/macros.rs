// Doc tests in this module which use `derive(Error)` or `subsets` are `ignore`d
// since with `cargo test --release`, doc tests are still compiled with debug assertions, so the
// generated code calls metadata functions which don't exist in the release build of errare.

/// Derives [`core::fmt::Display`] for a struct or enum.
///
/// # `#[display("...")]` attribute
///
/// Controls the display string. The argument is a standard Rust format string.
///
/// For **structs**, named fields are referenced by name and unnamed (tuple)
/// fields by zero-based index:
///
/// ```rust
/// use errare::Display;
///
/// #[derive(Display)]
/// #[display("error {code}: {message}")]
/// struct CodeError {
///     code: u32,
///     message: String,
/// }
///
/// let e = CodeError { code: 404, message: "not found".to_string() };
/// assert_eq!(format!("{e}"), "error 404: not found");
///
/// #[derive(Display)]
/// #[display("value out of range: {0}")]
/// struct RangeError(i64);
///
/// let e = RangeError(-5);
/// assert_eq!(format!("{e}"), "value out of range: -5");
/// ```
///
/// For **enums**, `#[display]` may appear either on the enum itself (one
/// format string applied to all variants) or on individual variants, but not
/// both. Variant fields are referenced the same way as struct fields.
///
/// ```rust
/// use errare::Display;
///
/// #[derive(Display)]
/// enum Status {
///     #[display("ok")]
///     Ok,
///     #[display("failed: {reason}")]
///     Failed { reason: String },
///     #[display("code {0}")]
///     Code(u32),
/// }
///
/// assert_eq!(format!("{}", Status::Ok), "ok");
/// assert_eq!(format!("{}", Status::Failed { reason: "oops".to_string() }), "failed: oops");
/// assert_eq!(format!("{}", Status::Code(404)), "code 404");
/// ```
///
/// # Default behaviour
///
/// Without `#[display]`, an item uses its name for the `Display` impl.
///
/// ```rust
/// use errare::Display;
///
/// #[derive(Display)]
/// struct Timeout;
///
/// #[derive(Display)]
/// enum Direction { North, South }
///
/// assert_eq!(format!("{}", Timeout), "Timeout");
/// assert_eq!(format!("{}", Direction::North), "North");
/// assert_eq!(format!("{}", Direction::South), "South");
/// ```
pub use errare_derive::Display;
/// Derives [`core::error::Error`] and [`core::fmt::Display`] for a struct or enum.
///
/// The `Display` impl follows the same rules as [`derive(Display)`](derive@Display): the
/// `#[display("...")]` attribute controls formatting, and without it the type
/// or variant name is used. See [`derive(Display)`](derive@Display) for full details.
///
/// # Constructor functions
///
/// A `pub fn new(...)` is generated for structs and a `pub fn variant_name(...)`
/// (snake_case) is generated for each enum variant. Arguments match the fields
/// of the struct or variant. Acronyms are kept together (`HTTPError` becomes
/// `http_error`), and names which are keywords are escaped (`Type` becomes
/// `r#type`, and `Crate` and `Super` become `crate_` and `super_`).
///
/// Numeric fields (`u8`–`u128`, `i8`–`i128`, `usize`, `isize`, `f32`, `f64`)
/// use the plain field type. All other fields use `impl Into<FieldType>`, so
/// callers can pass `&str` where `String` is expected, for example.
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// #[display("not found: {id}")]
/// struct NotFound {
///     id: u32,
/// }
/// // generates: pub fn new(id: u32) -> Self
///
/// let err = NotFound::new(42);
/// assert_eq!(format!("{err}"), "not found: 42");
/// ```
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// #[display("error {code}: {message}")]
/// struct CodeError {
///     code: u32,
///     message: String,
/// }
/// // generates: pub fn new(code: u32, message: impl Into<String>) -> Self
///
/// let err = CodeError::new(404, "not found");
/// assert_eq!(format!("{err}"), "error 404: not found");
/// ```
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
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
/// assert_eq!(format!("{err}"), "not found: 42");
///
/// let err = AppError::timed_out();
/// assert_eq!(format!("{err}"), "timed out");
/// ```
///
/// # `#[noctor]` attribute
///
/// Suppresses constructor generation. On a struct or enum it suppresses all
/// constructors; on an individual variant it suppresses only that variant's
/// constructor.
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// #[noctor]
/// struct Manual {
///     msg: String,
/// } // no new() generated
///
/// #[derive(Debug, Error)]
/// enum Mixed {
///     #[noctor]
///     Internal,  // no internal() generated
///     Public,    // pub fn public() -> Self is generated
/// }
///
/// let _ = Mixed::public();
/// ```
///
/// # `#[ctor]` attribute
///
/// Generates an additional constructor alongside the default one; without
/// `#[ctor]` there are no `with_defaults` constructors. Combining `#[ctor]` and
/// `#[noctor]` on the same item is a compile error, as is a default for a field
/// which doesn't exist.
///
/// `#[ctor]` takes field defaults using the same syntax as `#[from]`:
/// `#[ctor(.field = expr)]` for named fields, `#[ctor(.N = expr)]` for positional
/// fields. Non-numeric default values are passed through [`Into`]. The `*.key`
/// context-lookup syntax is also valid as a default value (see below).
///
/// **On a struct**: generates the normal `new(all_fields)` plus
/// `with_defaults(non_defaulted_fields)` using the specified defaults for the
/// remaining fields.
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// #[ctor(.code = 0u32)]
/// struct Request {
///     msg: String,
///     code: u32,
/// }
/// // generates: pub fn new(msg: impl Into<String>, code: u32) -> Self
/// //            pub fn with_defaults(msg: impl Into<String>) -> Self  // .code = 0
///
/// let full = Request::new("test", 1u32);
/// assert_eq!(full.code, 1);
///
/// let defaults = Request::with_defaults("test");
/// assert_eq!(defaults.code, 0);
/// ```
///
/// **On an enum variant**: generates the normal `foo(all_fields)` plus
/// `foo_with_defaults(non_defaulted_fields)`.
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// enum AppError {
///     #[ctor(.code = 0u32)]
///     Request { msg: String, code: u32 },
/// }
/// // generates: pub fn request(msg: impl Into<String>, code: u32) -> Self
/// //            pub fn request_with_defaults(msg: impl Into<String>) -> Self
///
/// let r = AppError::request_with_defaults("test");
/// assert!(matches!(r, AppError::Request { code: 0, .. }));
/// ```
///
/// **On an enum**: generates a `new` function that constructs the named variant,
/// applying the specified defaults. The variant name must come first in the
/// attribute, before any field defaults. Only one enum-level `#[ctor]` is allowed.
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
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
///
/// let e = AppError::new("page missing");
/// assert!(matches!(e, AppError::NotFound { code: 404, .. }));
/// ```
///
/// # Context-lookup values (`*.id`)
///
/// In any position that accepts an expression or a read field reference
/// (`.field`), `*.key` may also be written. It looks up `key` with
/// [`Errare::get_context`](crate::Errare::get_context) on the global `Errare`. If there is no global, or no
/// value of the right type for `key`, it gives `Default::default()` instead, so
/// the type must implement [`Default`]; lookups happen while handling errors, so
/// they never panic.
///
/// The type is inferred from the field being assigned. This is valid in:
/// `#[ctor(.field = *.key)]`, `#[from(.field = *.key)]`,
/// `#[from(@Type, .field = *.key)]`, `#[from(fn(*.key, @Type))]`,
/// `#[subset_into(Variant(*.key, .field))]`, and
/// `#[subsets(Target into Variant(*.key, .field))]`.
///
/// ```rust
/// use errare::Error;
///
/// let e = errare::Errare::init(errare::Config::default()).unwrap();
///
/// #[derive(Debug, Error)]
/// #[ctor(.op = *.operation)]
/// struct Request {
///     msg: String,
///     op: String,
/// }
///
/// let err = e.with_context([("operation", Box::new("upload".to_string()) as errare::ContextValue)], || {
///     Request::with_defaults("failed")
/// });
/// assert_eq!(err.op, "upload");
/// ```
///
/// # `#[from]` attribute
///
/// Generates a [`core::convert::From`] impl. Applied to a struct, it goes on the
/// struct itself; applied to an enum, it goes on individual variants. When the
/// impl converts from a single type (not a tuple), that type must implement `Debug`.
/// A struct or variant may have only one `#[from]` besides the function-call form.
///
/// For a **single-field** struct or variant, `From<FieldType>` is generated:
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// #[from]
/// struct IoError(std::io::Error);
/// // generates: impl From<std::io::Error> for IoError
///
/// #[derive(Debug, Error)]
/// enum AppError {
///     #[from]
///     Io(std::io::Error),
///     #[from]
///     Parse { source: std::num::ParseIntError },
/// }
/// // generates: impl From<std::io::Error> for AppError
/// //            impl From<std::num::ParseIntError> for AppError
///
/// let e: AppError = std::io::Error::other("disk full").into();
/// assert!(matches!(e, AppError::Io(_)));
///
/// let e: AppError = "42a".parse::<i32>().unwrap_err().into();
/// assert!(matches!(e, AppError::Parse { .. }));
/// ```
///
/// For a **multi-field** struct or variant, `From<(T1, T2, ...)>` is generated
/// with the tuple destructured into the fields:
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// #[from]
/// struct Detailed(String, u32);
/// // generates: impl From<(String, u32)> for Detailed
///
/// let err = Detailed::from(("oops".to_string(), 42));
/// assert_eq!(err.0, "oops");
/// assert_eq!(err.1, 42);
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
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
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
/// let e: AppError = "page missing".to_string().into();
/// assert!(matches!(&e, AppError::NotFound { code: 404, .. }));
///
/// let e: AppError = 503u32.into();
/// assert!(matches!(e, AppError::Detailed(_, 503)));
/// ```
///
/// Using `#[from]` on a unit struct or variant, or when all fields have
/// defaults, is a compile error.
///
/// `*.key` (context lookup) is also valid as a default value. The field is
/// filled from context at conversion time rather than from the `From` input:
///
/// ```rust
/// use errare::Error;
///
/// let e = errare::Errare::init(errare::Config::default()).unwrap();
///
/// #[derive(Debug, Error)]
/// #[from(.op = *.operation)]
/// struct Request {
///     msg: String,
///     op: String,
/// }
/// // generates: impl From<String> for Request
/// //   { fn from(value: String) -> Self { Self { msg: value, op: get_context("operation") } } }
///
/// let err = e.with_context([("operation", Box::new("download".to_string()) as errare::ContextValue)], || {
///     Request::from("failed".to_string())
/// });
/// assert_eq!(err.op, "download");
/// ```
///
/// ## Explicit source type (`@Type`)
///
/// `#[from(@SomeType)]` generates `From<SomeType>` instead of deriving the
/// source type from the field types. `SomeType` may be any type, e.g.
/// `@(String, u32)` or `@&'static str`. Non-defaulted fields are filled from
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
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug)]
/// pub struct NamedSrc { pub msg: String, pub code: u32 }
///
/// #[derive(Debug, Error)]
/// #[from(@NamedSrc)]
/// struct MyError { msg: String, code: u32 }
/// // generates: impl From<NamedSrc> for MyError
/// //   { fn from(value: NamedSrc) -> Self { Self { msg: value.msg, code: value.code } } }
///
/// let src = NamedSrc { msg: "oops".to_string(), code: 1 };
/// let e = MyError::from(src);
/// assert_eq!(e.msg, "oops");
/// assert_eq!(e.code, 1);
/// ```
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug)]
/// pub struct TupleSrc(pub String, pub u32);
///
/// #[derive(Debug, Error)]
/// #[from(@TupleSrc, .1 = 404u32)]
/// struct NotFound(String, u32);
/// // field 1 is defaulted; positional counter skips it: value.0 → field 0, 404 → field 1
/// // generates: impl From<TupleSrc> for NotFound
///
/// let src = TupleSrc("not found".to_string(), 0);
/// let e = NotFound::from(src);
/// assert_eq!(e.0, "not found");
/// assert_eq!(e.1, 404);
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
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug)]
/// pub struct AltSrc { pub author: String, pub status: u32 }
///
/// #[derive(Debug, Error)]
/// #[from(@AltSrc, .msg = @.author, .code = @.status)]
/// struct Renamed { msg: String, code: u32 }
/// // generates: Self { msg: value.author, code: value.status }
///
/// let src = AltSrc { author: "Alice".to_string(), status: 200 };
/// let e = Renamed::from(src);
/// assert_eq!(e.msg, "Alice");
/// assert_eq!(e.code, 200);
/// ```
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug)]
/// pub struct Src3(pub String, pub u32, pub String);
///
/// #[derive(Debug, Error)]
/// #[from(@Src3, .1 = @.2)]
/// struct Rearranged(String, String, u32);
/// // field 0: value.0 (auto, counter=0)
/// // field 1: value.2 (field ref)
/// // field 2: value.1 (auto, counter=1)
///
/// let src = Src3("a".to_string(), 42, "b".to_string());
/// let e = Rearranged::from(src);
/// assert_eq!(e.0, "a");
/// assert_eq!(e.1, "b");
/// assert_eq!(e.2, 42);
/// ```
///
/// ## Function-call form (`fn_path(args...)`)
///
/// `#[from(fn_path(args...))]` generates a `From` impl whose body delegates to
/// an external function. Each argument is either:
///
/// - `@Type` — a type (any type, e.g. `@&'static str`) that becomes part of the `From` input, replaced by
///   `value` / `value.0`, `value.1`, … in the call.
/// - An expression — passed verbatim in the function call.
/// - `*.key` — a context lookup, expanded at conversion time.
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
/// ```rust
/// use errare::Error;
///
/// fn wrap_io(e: std::io::Error) -> MyError { MyError::Io(e) }
/// fn wrap_pair(s: String, n: u32) -> MyError { MyError::Pair(s, n) }
/// fn make_default() -> MyError { MyError::Unknown }
///
/// #[derive(Debug, Error)]
/// #[from(wrap_io(@std::io::Error))]
/// #[from(wrap_pair(@String, @u32))]
/// #[from(make_default())]
/// enum MyError { Io(std::io::Error), Pair(String, u32), Unknown }
///
/// // generates:
/// // impl From<std::io::Error> for MyError { fn from(value: …) -> Self { wrap_io(value) } }
/// // impl From<(String, u32)>  for MyError { fn from(value: …) -> Self { wrap_pair(value.0, value.1) } }
/// // impl From<()>             for MyError { fn from(_value: ()) -> Self { make_default() } }
///
/// let e: MyError = std::io::Error::other("oops").into();
/// assert!(matches!(e, MyError::Io(_)));
///
/// let e: MyError = ("msg".to_string(), 42u32).into();
/// assert!(matches!(e, MyError::Pair(_, 42)));
///
/// let e: MyError = ().into();
/// assert!(matches!(e, MyError::Unknown));
/// ```
///
/// # `#[subsets]` attribute
///
/// Generates `From<Self>` impls for a list of target types.
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// #[subsets(Full)]
/// enum Partial {
///     Io(std::io::Error),
///     Parse(std::num::ParseIntError),
/// }
///
/// #[derive(Debug, Error)]
/// enum Full {
///     Io(std::io::Error),
///     Parse(std::num::ParseIntError),
///     Other(String),
/// }
/// // generates: impl From<Partial> for Full
///
/// let p = Partial::Io(std::io::Error::other("disk full"));
/// let f = Full::from(p);
/// assert!(matches!(f, Full::Io(_)));
/// ```
///
/// For **enums**, each variant of `Self` is mapped to the identically-named
/// variant in the target, forwarding all fields by position or name with
/// `.into()`.
///
/// For **structs**, the struct's fields are forwarded positionally, with
/// `.into()`, to a tuple variant in the target whose name matches the struct:
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// #[subsets(Full)]
/// struct Io(std::io::Error);
///
/// #[derive(Debug, Error)]
/// enum Full {
///     Io(std::io::Error),
///     Other,
/// }
/// // generates: impl From<Io> for Full { fn from(value: Io) -> Self { Self::Io(value.0) } }
///
/// let io = Io(std::io::Error::other("oops"));
/// let full = Full::from(io);
/// assert!(matches!(full, Full::Io(_)));
/// ```
///
/// The target type must contain every variant required, and must implement `Debug`
/// (it is formatted for debug metadata); otherwise it is a compile error. Multiple targets can be listed, `#[subsets(A, B, C)]`, or
/// `#[subsets]` can be repeated. `#[subset_into]` without `#[subsets]` is a
/// compile error.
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
/// - **`@`** — replaced by the input, converted with `.into()`; valid for both
///   struct and enum sources.
/// - **`.f` or `@.f`** — replaced by `value.f`, converted with `.into()`; valid
///   for struct sources only.
/// - A **plain expression** — emitted verbatim.
/// - **`*.key`** — a context lookup, expanded at conversion time.
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
/// #[subsets(Outer into Wrapped(.msg, .code))]
/// struct Inner { msg: String, code: u32 }
///
/// #[derive(Debug)]
/// enum Outer { Wrapped(String, u32) }
/// // generates: impl From<Inner> for Outer {
/// //   fn from(value: Inner) -> Self { Outer::Wrapped(value.msg, value.code) }
/// // }
///
/// let inner = Inner::new("hi", 42u32);
/// let outer = Outer::from(inner);
/// assert!(matches!(outer, Outer::Wrapped(_, 42)));
/// ```
///
/// ```rust
/// use errare::Error;
///
/// // Enum source — use @ to pass the whole value:
/// #[derive(Debug, Error)]
/// #[subsets(Container into Boxed(@), Direct)]
/// enum Source { A(String), B }
///
/// #[derive(Debug)]
/// enum Container { Boxed(Source) }
/// #[derive(Debug)]
/// enum Direct { A(String), B }
///
/// let s = Source::a("hi");
/// let b = Container::from(s);
/// assert!(matches!(b, Container::Boxed(Source::A(_))));
///
/// let s = Source::B;
/// let d = Direct::from(s);
/// assert!(matches!(d, Direct::B));
/// ```
///
/// ## `#[subset_into]` per-variant control
///
/// Place `#[subset_into]` on an individual enum variant to override the default
/// forwarding for that variant when generating the `From` impl. A variant may
/// have at most one `#[subset_into]`.
///
/// - **Bare** `#[subset_into]` — same as the default: forward source fields to
///   the identically-named target variant (with `.into()` on each field).
/// - **Rename** `#[subset_into(OtherVariant)]` — forward source fields to a
///   differently-named target variant (with `.into()`).
/// - **Custom tuple** `#[subset_into(Variant(arg, ...))]` — construct the target
///   variant with an explicit argument list.
/// - **Custom named** `#[subset_into(Variant { field: arg, ... })]` — construct
///   the target variant using struct-literal syntax.
/// - **Pattern match** `#[subset_into(Pat => Variant(args), ...)]` — for a tuple
///   variant, one match arm per pattern. With one field, `Pat` matches that
///   field (`Some(x) => Present(x), None => Absent()`); with more, `Pat` is a
///   tuple pattern with one element per field (`(Some(x), code) => Present(x, code)`).
///   Each argument is an expression over the pattern's bindings, converted with
///   `.into()`.
///
/// In custom tuple and named forms, each argument is either:
/// - A **field reference** (`.N` for positional, `.field` for named) — replaced
///   by the corresponding bound variable from the source variant, with `.into()`
///   applied.
/// - A **plain expression** — emitted verbatim, without `.into()`.
/// - **`*.key`** — a context lookup, expanded without `.into()`.
///
/// ```rust
/// use errare::Error;
///
/// #[derive(Debug, Error)]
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
///     // named field ref: .msg → msg.into(), .code → code.into()
///     #[subset_into(Pair(.msg, .code))]
///     Named { msg: String, code: u32 },
/// }
///
/// #[derive(Debug, Error)]
/// enum Big {
///     Renamed { code: u32 },
///     WithDefault(String, u32),
///     Pair(String, u32),
///     Extra,
/// }
///
/// let s = Small::value("hello");
/// let b = Big::from(s);
/// assert!(matches!(b, Big::WithDefault(_, 99)));
/// ```
///
/// ## `#[trace]` attribute
///
/// Controls whether constructors, `From` conversions, and `Drop` emit
/// [`tracing`](https://docs.rs/tracing) events. Requires the `tracing` Cargo
/// feature; if the feature is absent the attribute is accepted but ignored.
/// Generated code uses errare's own `tracing` dependency, so a direct dependency
/// on `tracing` is not needed.
///
/// ### Placement
///
/// Place `#[trace]` on the struct/enum itself or on individual enum variants.
/// Variant flags **inherit** from the item level: the variant's `yes`/`no`/`never`
/// overrides the item's mode, while `on-drop` and `no-from` are OR-combined.
///
/// ### Syntax
///
/// ```text
/// #[trace(yes)]                    // opt this type in for OptIn mode
/// #[trace(no)]                     // opt this type out for OptOut mode
/// #[trace(never)]                  // never trace, even in Force mode
/// #[trace(on-drop)]                // also emit an event in Drop::drop
/// #[trace(no-from)]                // suppress From-conversion events
/// #[trace(yes, on-drop, no-from)]  // flags may be combined
/// ```
///
/// Flags are separated by commas. At most one of `yes`, `no`, `never` may appear
/// per attribute use.
///
/// ### Interaction with `TracingMode`
///
/// | `TracingMode` | no attr | `yes` | `no`  | `never` |
/// |---------------|---------|-------|-------|---------|
/// | `Off`         | silent  | silent| silent| silent  |
/// | `OptIn`       | silent  | trace | silent| silent  |
/// | `OptOut`      | trace   | trace | silent| silent  |
/// | `Force`       | trace   | trace | trace | silent  |
///
/// ### `on-drop`
///
/// Emits a `tracing::error!` event with `error_type` (and `variant` for enums)
/// fields when the value is dropped. The event obeys the same `TracingMode` /
/// `yes`/`no`/`never` rules.
///
/// `on-drop` on the type or any variant gives the type a `Drop` impl, so fields can't be moved out
/// of it. `#[subsets]` forms that move fields are a compile error (even without the `tracing`
/// feature); `#[subsets(Target into Variant(@))]` still works. `on-drop` is a compile error with
/// [`derive(From)`](crate::From), which generates no `Drop` impl.
///
/// ### `no-from`
///
/// Suppresses the `From`-conversion tracing event for this type/variant
/// while leaving constructor events unaffected.
///
/// ```rust
/// use errare::{Config, Error, TracingMode};
///
/// #[derive(Debug, Error)]
/// #[trace(yes)]
/// #[display("io error")]
/// struct IoError(String);
///
/// // With TracingMode::OptIn, the constructor emits a tracing event:
/// // tracing::error!(error_type = "...IoError", "errare: creating error")
/// let _ = IoError::new("read failed");
/// ```
pub use errare_derive::Error;
/// Derives [`core::convert::From`] impls for a struct or enum.
///
/// This is the standalone form of the `#[from]` helper attribute that is also
/// available on [`derive(Error)`](derive@Error). Use it when you need `From` impls but do not
/// want the full `derive(Error)` derivation.
///
/// All forms of `#[from]` are supported — bare, defaults, explicit source type,
/// field references, and the function-call form. The rules are identical to those
/// documented under the `#[from]` attribute section of [`derive(Error)`](derive@Error). Unlike
/// `derive(Error)`, conversions are not recorded in errare's debug metadata.
///
/// ```
/// use errare::From;
///
/// #[derive(From)]
/// #[from]
/// struct Wrapper(String);
/// // generates: impl From<String> for Wrapper
///
/// let w = Wrapper::from("hello".to_string());
/// assert_eq!(w.0, "hello");
/// ```
///
/// ```
/// use errare::From;
///
/// #[derive(From)]
/// pub enum MyEnum {
///     #[from]
///     Str(String),
///     #[from]
///     Num(u32),
/// }
///
/// let e: MyEnum = "test".to_string().into();
/// assert!(matches!(e, MyEnum::Str(_)));
///
/// let e: MyEnum = 42u32.into();
/// assert!(matches!(e, MyEnum::Num(42)));
/// ```
pub use errare_derive::From;
/// Marks a `main` function as the errare entry point.
///
/// Calls [`Errare::init`](crate::Errare::init) with [`Config::default()`](crate::Config::default) at the start of the body.
///
/// ```rust,ignore
/// #[errare::main]
/// fn main() {
///     // errare::Errare::init(Config::default()) is called automatically
/// }
/// ```
pub use errare_derive::main;
/// Generates [`From<Self>`] impls for a list of target types.
///
/// This is the standalone form of the `#[subsets(...)]` helper attribute that is
/// also available on [`derive(Error)`](derive@Error). Use it when you need `From<Self> for
/// Target` impls but do not want the full [`derive(Error)`](derive@Error) derivation.
///
/// The attribute takes a comma-separated list of target types. The rules for
/// what gets generated are identical to those documented on [`derive(Error)`](derive@Error):
///
/// - **Enums**: each variant is matched by name and its fields forwarded to the
///   identically-named variant in the target.
/// - **Structs**: all fields are forwarded positionally to a tuple variant in
///   the target whose name matches the struct.
///
/// The `into VIE` and `#[subset_into]` forms described under [`derive(Error)`](derive@Error)
/// are also supported.
///
/// ```rust
/// use errare::subsets;
///
/// #[subsets(Full)]
/// #[derive(Debug)]
/// enum Partial {
///     A(String),
///     B(u32),
/// }
///
/// #[derive(Debug)]
/// enum Full {
///     A(String),
///     B(u32),
///     C,
/// }
/// // generates: impl From<Partial> for Full
///
/// let p = Partial::A("hello".to_string());
/// let f = Full::from(p);
/// assert!(matches!(f, Full::A(_)));
/// ```
///
/// ```rust
/// use errare::subsets;
///
/// #[subsets(Outer into Wrapped(.msg, .code))]
/// #[derive(Debug)]
/// struct Inner { pub msg: String, pub code: u32 }
///
/// #[derive(Debug)]
/// enum Outer { Wrapped(String, u32) }
///
/// let inner = Inner { msg: "hi".to_string(), code: 42 };
/// let outer = Outer::from(inner);
/// assert!(matches!(outer, Outer::Wrapped(_, 42)));
/// ```
pub use errare_derive::subsets;
/// Marks a test function as an errare test.
///
/// Injects errare initialization into the test body so that
/// [`Errare::get_global`](crate::Errare::get_global) and context-lookup syntax (`*.key`) work without any
/// manual setup: calls [`Errare::init`](crate::Errare::init) with [`Config::default()`](crate::Config::default) at the top of the body, and
/// prepends `#[test]`.
///
/// There is one `Errare` per process. The first test to run creates it; later
/// tests' calls are ignored. All tests in the binary see the same global `Errare`
/// instance, but each test gets independent context storage.
///
/// ```rust,ignore
/// #[errare::test]
/// fn my_test() {
///     let e = errare::Errare::get_global().unwrap();
///     let result = e
///         .with_context([("key", Box::new("value".to_string()) as errare::ContextValue)], || {
///             errare::Errare::get_global().unwrap().get_context::<String>("key").unwrap()
///         });
///     assert_eq!(result, "value");
/// }
/// ```
pub use errare_derive::test;
