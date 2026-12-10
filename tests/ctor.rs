use errare::Error;

/// Generated constructors are documented.
#[deny(missing_docs)]
pub mod documented {
    /// A struct.
    #[derive(Debug, errare::Error)]
    #[ctor(.code = 0u32)]
    pub struct Struct {
        /// A code.
        pub code: u32,
    }

    /// An enum.
    #[derive(Debug, errare::Error)]
    #[ctor(Coded, .0 = 0u32)]
    pub enum Enum {
        /// A variant.
        #[ctor(.0 = 0u32)]
        Coded(u32),
    }
}

// --- Struct: #[ctor] generates new + with_defaults ---

#[derive(Debug, Error)]
#[ctor(.code = 0u32)]
pub struct Request {
    pub msg: String,
    pub code: u32,
}

#[test]
fn struct_new_still_works() {
    let e = Request::new("oops", 42u32);
    assert_eq!(e.code, 42);
}

#[test]
fn struct_with_defaults() {
    let e = Request::with_defaults("oops");
    assert_eq!(e.code, 0);
}

// Tuple struct
#[derive(Debug, Error)]
#[ctor(.1 = 0u32)]
pub struct Pair(pub String, pub u32);

#[test]
fn tuple_struct_with_defaults() {
    let e = Pair::with_defaults("hello");
    assert_eq!(e.1, 0);
}

#[test]
fn tuple_struct_new_still_works() {
    let e = Pair::new("hello", 99u32);
    assert_eq!(e.1, 99);
}

// --- Enum variant: #[ctor] generates foo + foo_with_defaults ---

#[derive(Debug, Error)]
pub enum AppError {
    #[ctor(.code = 404u32)]
    NotFound {
        msg: String,
        code: u32,
    },
    #[ctor(.0 = "unknown")]
    Coded(String, u32),
    Plain(u32),
}

#[test]
fn variant_normal_ctor_still_works() {
    let e = AppError::not_found("page", 200u32);
    assert!(matches!(e, AppError::NotFound { code: 200, .. }));
}

#[test]
fn variant_with_defaults_named() {
    let e = AppError::not_found_with_defaults("page");
    assert!(matches!(e, AppError::NotFound { code: 404, .. }));
}

#[test]
fn variant_with_defaults_unnamed() {
    let e = AppError::coded_with_defaults(503u32);
    assert!(matches!(e, AppError::Coded(_, 503)));
    if let AppError::Coded(s, _) = e {
        assert_eq!(s, "unknown");
    }
}

#[test]
fn non_ctor_variant_unaffected() {
    let e = AppError::plain(7u32);
    assert!(matches!(e, AppError::Plain(7)));
}

// --- Enum-level #[ctor] generates new ---

#[derive(Debug, Error)]
#[ctor(Primary, .code = 0u32)]
pub enum StatusError {
    Primary { msg: String, code: u32 },
    Other(String),
}

#[test]
fn enum_level_new() {
    let e = StatusError::new("fail");
    assert!(matches!(e, StatusError::Primary { code: 0, .. }));
}

#[test]
fn enum_level_per_variant_ctors_still_generated() {
    let e = StatusError::primary("msg", 42u32);
    assert!(matches!(e, StatusError::Primary { code: 42, .. }));
    let e = StatusError::other("err");
    assert!(matches!(e, StatusError::Other(_)));
}

// Enum-level ctor with no defaults (unit variant)
#[derive(Debug, Error)]
#[ctor(Err)]
pub enum SimpleStatus {
    Ok,
    Err,
}

#[test]
fn enum_level_unit_variant_new() {
    let e = SimpleStatus::new();
    assert!(matches!(e, SimpleStatus::Err));
}
