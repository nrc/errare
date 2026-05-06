use errare::Error;

// defaults — partial
#[derive(Debug, Error)]
#[from(code = 0)]
pub struct PartialDefaultsNamed {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
#[from(1 = 99)]
pub struct PartialDefaultsTuple(pub String, pub u32);

#[derive(Debug, Error)]
pub enum EnumWithDefaults {
    // default on a named field; From<String>
    #[from(code = 404)]
    NotFound { msg: String, code: u32 },
    // default on a positional field; From<u32>
    #[from(0 = "unknown")]
    Detailed(String, u32),
}

#[derive(Debug, Error)]
#[from]
pub struct TupleFrom(pub String);

#[derive(Debug, Error)]
#[from]
pub struct NamedFrom {
    pub msg: String,
}

#[derive(Debug, Error)]
#[from]
pub struct MultiTupleFrom(pub String, pub u32);

#[derive(Debug, Error)]
#[from]
pub struct MultiNamedFrom {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
pub enum EnumFrom {
    #[from]
    Str(String),
    #[from]
    Num {
        code: u32,
    },
    #[from]
    Both(String, u32),
    NoFrom,
}

#[derive(Debug, Error)]
pub enum EnumFromNamed {
    #[from]
    BothNamed { msg: String, code: i32 },
}

#[test]
fn from_partial_defaults_named() {
    let err: PartialDefaultsNamed = "oops".to_string().into();
    assert_eq!(err.msg, "oops");
    assert_eq!(err.code, 0);
}

#[test]
fn from_partial_defaults_tuple() {
    let err: PartialDefaultsTuple = "oops".to_string().into();
    assert_eq!(err.0, "oops");
    assert_eq!(err.1, 99);
}

#[test]
fn from_variant_named_default() {
    let err: EnumWithDefaults = "oops".to_string().into();
    assert!(matches!(err, EnumWithDefaults::NotFound { code: 404, .. }));
}

#[test]
fn from_variant_positional_default() {
    let err: EnumWithDefaults = 42u32.into();
    assert!(matches!(err, EnumWithDefaults::Detailed(_, 42)));
}

#[test]
fn from_unnamed_struct() {
    let err: TupleFrom = "oops".to_string().into();
    assert_eq!(err.0, "oops");
}

#[test]
fn from_named_struct() {
    let err: NamedFrom = "oops".to_string().into();
    assert_eq!(err.msg, "oops");
}

#[test]
fn from_unnamed_variant() {
    let err: EnumFrom = "oops".to_string().into();
    assert!(matches!(err, EnumFrom::Str(_)));
}

#[test]
fn from_named_variant() {
    let err: EnumFrom = 42u32.into();
    assert!(matches!(err, EnumFrom::Num { code: 42 }));
}

#[test]
fn from_multi_unnamed_struct() {
    let err: MultiTupleFrom = ("oops".to_string(), 42u32).into();
    assert_eq!(err.0, "oops");
    assert_eq!(err.1, 42);
}

#[test]
fn from_multi_named_struct() {
    let err: MultiNamedFrom = ("oops".to_string(), 42u32).into();
    assert_eq!(err.msg, "oops");
    assert_eq!(err.code, 42);
}

#[test]
fn from_multi_unnamed_variant() {
    let err: EnumFrom = ("oops".to_string(), 42u32).into();
    assert!(matches!(err, EnumFrom::Both(_, 42)));
}

#[test]
fn from_multi_named_variant() {
    let err: EnumFromNamed = ("oops".to_string(), 99i32).into();
    assert!(matches!(err, EnumFromNamed::BothNamed { code: 99, .. }));
}

// --- @Type syntax: explicit source type ---
// Named-output types use named field access (value.field); tuple-output types use positional (value.0).

// Named source for named outputs
pub struct NamedSrc {
    pub msg: String,
    pub code: u32,
}
pub struct NamedSrc1 {
    pub msg: String,
}

// Tuple source for tuple outputs
pub struct TupleSrc(pub String, pub u32);

// Named struct: accesses value.msg, value.code
#[derive(Debug, Error)]
#[from(@NamedSrc)]
pub struct FromExplicitNamed {
    pub msg: String,
    pub code: u32,
}

#[test]
fn from_explicit_named_all_fields() {
    let err: FromExplicitNamed = NamedSrc {
        msg: "hello".to_string(),
        code: 7,
    }
    .into();
    assert_eq!(err.msg, "hello");
    assert_eq!(err.code, 7);
}

// Tuple struct: accesses value.0, value.1
#[derive(Debug, Error)]
#[from(@TupleSrc)]
pub struct FromExplicitTuple(pub String, pub u32);

#[test]
fn from_explicit_tuple_all_fields() {
    let err: FromExplicitTuple = TupleSrc("hi".to_string(), 3).into();
    assert_eq!(err.0, "hi");
    assert_eq!(err.1, 3);
}

// Named struct with a default: code is defaulted, value.msg fills msg
#[derive(Debug, Error)]
#[from(@NamedSrc1, code = 404u32)]
pub struct FromExplicitWithDefault {
    pub msg: String,
    pub code: u32,
}

#[test]
fn from_explicit_with_default() {
    let err: FromExplicitWithDefault = NamedSrc1 {
        msg: "missing".to_string(),
    }
    .into();
    assert_eq!(err.msg, "missing");
    assert_eq!(err.code, 404);
}

// Tuple variant with @Type and a default in the middle:
// Triple(String, u32, u32) with field 1 defaulted → value.0 → field 0, skip, value.1 → field 2
#[derive(Debug, Error)]
pub enum EnumExplicitTuple {
    #[from(@TupleSrc, 1 = 99u32)]
    Triple(String, u32, u32),
}

#[test]
fn from_explicit_enum_variant_tuple_with_default() {
    let err: EnumExplicitTuple = TupleSrc("err".to_string(), 2).into();
    let EnumExplicitTuple::Triple(s, mid, last) = err;
    assert_eq!(s, "err");
    assert_eq!(mid, 99);
    assert_eq!(last, 2);
}

// Named variant with @Type, no defaults: accesses value.msg, value.code
#[derive(Debug, Error)]
pub enum EnumExplicitNamed {
    #[from(@NamedSrc)]
    Pair { msg: String, code: u32 },
}

#[test]
fn from_explicit_enum_variant_named_no_defaults() {
    let err: EnumExplicitNamed = NamedSrc {
        msg: "ok".to_string(),
        code: 5,
    }
    .into();
    let EnumExplicitNamed::Pair { msg, code } = err;
    assert_eq!(msg, "ok");
    assert_eq!(code, 5);
}

// All fields defaulted: _value parameter, From<Type> ignores the input
pub struct Ignored;

#[derive(Debug, Error)]
#[from(@Ignored, 0 = "fixed", 1 = 42u32)]
pub struct AllDefaulted(pub String, pub u32);

#[test]
fn from_explicit_all_defaulted() {
    let err: AllDefaulted = Ignored.into();
    assert_eq!(err.0, "fixed");
    assert_eq!(err.1, 42);
}
