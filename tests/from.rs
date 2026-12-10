use errare::Error;

// defaults — partial
#[derive(Debug, Error)]
#[from(.code = 0)]
pub struct PartialDefaultsNamed {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
#[from(.1 = 99)]
pub struct PartialDefaultsTuple(pub String, pub u32);

#[derive(Debug, Error)]
pub enum EnumWithDefaults {
    // default on a named field; From<String>
    #[from(.code = 404)]
    NotFound { msg: String, code: u32 },
    // default on a positional field; From<u32>
    #[from(.0 = "unknown")]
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
#[derive(Clone, Debug)]
pub struct NamedSrc {
    pub msg: String,
    pub code: u32,
}
#[derive(Clone, Debug)]
pub struct NamedSrc1 {
    pub msg: String,
}

// Tuple source for tuple outputs
#[derive(Clone, Debug)]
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
#[from(@NamedSrc1, .code = 404u32)]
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
    #[from(@TupleSrc, .1 = 99u32)]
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
#[derive(Clone, Debug)]
pub struct Ignored;

#[derive(Debug, Error)]
#[from(@Ignored, .0 = "fixed", .1 = 42u32)]
pub struct AllDefaulted(pub String, pub u32);

#[test]
fn from_explicit_all_defaulted() {
    let err: AllDefaulted = Ignored.into();
    assert_eq!(err.0, "fixed");
    assert_eq!(err.1, 42);
}

// --- a = @b field-reference syntax (only valid with @Type) ---

// Source with differently-named fields
#[derive(Clone, Debug)]
pub struct AltSrc {
    pub author: String,
    pub status: u32,
}

// Named output: msg = @author redirects to a differently-named input field
#[derive(Debug, Error)]
#[from(@AltSrc, .msg = @.author, .code = @.status)]
pub struct FieldRefNamed {
    pub msg: String,
    pub code: u32,
}

#[test]
fn from_field_ref_named_output() {
    let err: FieldRefNamed = AltSrc {
        author: "alice".to_string(),
        status: 7,
    }
    .into();
    assert_eq!(err.msg, "alice");
    assert_eq!(err.code, 7);
}

// Named output: mix of field ref and auto (value.field_name for unmapped field)
#[derive(Clone, Debug)]
pub struct MixSrc {
    pub label: String,
    pub code: u32,
}

#[derive(Debug, Error)]
#[from(@MixSrc, .msg = @.label)]
pub struct FieldRefMixNamed {
    pub msg: String,
    pub code: u32,
}

#[test]
fn from_field_ref_mix_named_output() {
    // msg gets value.label; code gets value.code (auto by field name)
    let err: FieldRefMixNamed = MixSrc {
        label: "x".to_string(),
        code: 99,
    }
    .into();
    assert_eq!(err.msg, "x");
    assert_eq!(err.code, 99);
}

// Named output: @b with an integer index (accessing tuple-struct source by position)
#[derive(Clone, Debug)]
pub struct IndexedSrc(pub String, pub u32);

#[derive(Debug, Error)]
#[from(@IndexedSrc, .msg = @.0, .code = @.1)]
pub struct FieldRefNamedFromIndex {
    pub msg: String,
    pub code: u32,
}

#[test]
fn from_field_ref_named_output_integer_b() {
    let err: FieldRefNamedFromIndex = IndexedSrc("hello".to_string(), 5).into();
    assert_eq!(err.msg, "hello");
    assert_eq!(err.code, 5);
}

// Unnamed output: all fields mapped via named @b refs (source is a named struct).
// No auto fields means no positional counter needed, so a named source works fine.
#[derive(Clone, Debug)]
pub struct NamedRefSrc {
    pub x: String,
    pub y: u32,
}

#[derive(Debug, Error)]
#[from(@NamedRefSrc, .0 = @.x, .1 = @.y)]
pub struct AllRefFromNamed(pub String, pub u32);

#[test]
fn from_field_ref_unnamed_output_all_named_b() {
    let err: AllRefFromNamed = NamedRefSrc {
        x: "a".to_string(),
        y: 9,
    }
    .into();
    assert_eq!(err.0, "a");
    assert_eq!(err.1, 9);
}

// Unnamed output: @b with integer index; auto-counter skips no slots (it's sequential)
// output: Triple(String, u32, String); field 1 = @2 (input slot 2); fields 0,2 → value.0, value.1
#[derive(Clone, Debug)]
pub struct TupleSrc3(pub String, pub u32, pub String);

#[derive(Debug, Error)]
#[from(@TupleSrc3, .1 = @.2)]
pub struct FieldRefUnnamedIntB(pub String, pub String, pub u32);

#[test]
fn from_field_ref_unnamed_output_integer_b() {
    let err: FieldRefUnnamedIntB = TupleSrc3("p".to_string(), 3, "q".to_string()).into();
    // field 0: value.0 (counter=0)
    assert_eq!(err.0, "p");
    // field 1: value.2 (explicit @2)
    assert_eq!(err.1, "q");
    // field 2: value.1 (counter=1, sequential after field 0)
    assert_eq!(err.2, 3);
}

// Mix of expr default and field ref in same @Type attribute
#[derive(Debug, Error)]
#[from(@TupleSrc3, .1 = 99u32, .2 = @.2)]
pub struct FieldRefMixUnnamed(pub String, pub u32, pub String);

#[test]
fn from_field_ref_mix_unnamed() {
    let err: FieldRefMixUnnamed = TupleSrc3("r".to_string(), 0, "s".to_string()).into();
    // field 0: auto → value.0 ("r")
    assert_eq!(err.0, "r");
    // field 1: expr default 99
    assert_eq!(err.1, 99);
    // field 2: @2 → value.2 ("s")
    assert_eq!(err.2, "s");
}

// Field ref with all fields mapped: param is `value` not `_value` because we DO read from it
#[derive(Clone, Debug)]
pub struct AllRefSrc {
    pub a: String,
    pub b: u32,
}

#[derive(Debug, Error)]
#[from(@AllRefSrc, .msg = @.a, .code = @.b)]
pub struct AllFieldRefs {
    pub msg: String,
    pub code: u32,
}

#[test]
fn from_all_field_refs_reads_input() {
    let err: AllFieldRefs = AllRefSrc {
        a: "z".to_string(),
        b: 1,
    }
    .into();
    assert_eq!(err.msg, "z");
    assert_eq!(err.code, 1);
}

// --- fn-call form: #[from(fn_path(args...))] ---

extern crate self as from_test;

fn build_fn_global(n: u8) -> FnCallGlobalPath {
    FnCallGlobalPath(n)
}

#[derive(Debug, Error)]
#[from(::from_test::build_fn_global(@u8))]
pub struct FnCallGlobalPath(pub u8);

#[test]
fn from_fn_call_global_path() {
    let err: FnCallGlobalPath = 7u8.into();
    assert_eq!(err.0, 7);
}

fn build_fn_single(s: String) -> FnCallSingle {
    FnCallSingle { msg: s, code: 0 }
}

fn build_fn_multi(s: String, n: u32) -> FnCallMulti {
    FnCallMulti { msg: s, code: n }
}

fn build_fn_zero() -> FnCallZero {
    FnCallZero("fixed".to_string())
}

fn build_fn_mixed(s: String, code: u32) -> FnCallMixed {
    FnCallMixed { msg: s, code }
}

fn build_fn_enum_a(s: String) -> FnCallEnumTest {
    FnCallEnumTest::A { msg: s }
}

fn build_fn_enum_b(n: u32) -> FnCallEnumTest {
    FnCallEnumTest::B(n)
}

fn build_fn_coexist(n: u32) -> FnCallCoexist {
    FnCallCoexist {
        msg: String::new(),
        code: n,
    }
}

#[derive(Debug, Error)]
#[from(build_fn_single(@String))]
pub struct FnCallSingle {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
#[from(build_fn_multi(@String, @u32))]
pub struct FnCallMulti {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
#[from(build_fn_zero())]
pub struct FnCallZero(pub String);

#[derive(Debug, Error)]
#[from(build_fn_mixed(@String, 42u32))]
pub struct FnCallMixed {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
#[from(build_fn_enum_a(@String))]
#[from(build_fn_enum_b(@u32))]
pub enum FnCallEnumTest {
    A { msg: String },
    B(u32),
}

// Coexistence: regular defaults form + fn-call form on the same struct.
#[derive(Debug, Error)]
#[from(.code = 0)]
#[from(build_fn_coexist(@u32))]
pub struct FnCallCoexist {
    pub msg: String,
    pub code: u32,
}

#[test]
fn from_fn_call_single_type() {
    let err: FnCallSingle = "hello".to_string().into();
    assert_eq!(err.msg, "hello");
    assert_eq!(err.code, 0);
}

#[test]
fn from_fn_call_multi_type() {
    let err: FnCallMulti = ("hello".to_string(), 42u32).into();
    assert_eq!(err.msg, "hello");
    assert_eq!(err.code, 42);
}

#[test]
fn from_fn_call_zero_type() {
    let err: FnCallZero = ().into();
    assert_eq!(err.0, "fixed");
}

#[test]
fn from_fn_call_mixed() {
    let err: FnCallMixed = "hello".to_string().into();
    assert_eq!(err.msg, "hello");
    assert_eq!(err.code, 42);
}

#[test]
fn from_fn_call_enum_string() {
    let err: FnCallEnumTest = "hello".to_string().into();
    assert!(matches!(err, FnCallEnumTest::A { msg } if msg == "hello"));
}

#[test]
fn from_fn_call_enum_u32() {
    let err: FnCallEnumTest = 42u32.into();
    assert!(matches!(err, FnCallEnumTest::B(42)));
}

#[test]
fn from_fn_call_coexist_string() {
    let err: FnCallCoexist = "hello".to_string().into();
    assert_eq!(err.msg, "hello");
    assert_eq!(err.code, 0);
}

#[test]
fn from_fn_call_coexist_u32() {
    let err: FnCallCoexist = 7u32.into();
    assert_eq!(err.msg, "");
    assert_eq!(err.code, 7);
}

// Non-`Send` source type.
#[derive(Debug, Error)]
pub enum BoxedSource {
    #[from]
    Other(Box<dyn std::error::Error>),
}

#[test]
fn from_non_send_source() {
    let err: BoxedSource = Box::<dyn std::error::Error>::from("boom").into();
    assert!(matches!(err, BoxedSource::Other(e) if e.to_string() == "boom"));
}

// A trailing comma in the where clause, as rustfmt writes it.
#[derive(Debug, Error)]
#[from]
pub struct WhereTrailingComma<T>
where
    T: core::fmt::Debug,
{
    pub inner: T,
}

#[test]
fn from_where_trailing_comma() {
    let err: WhereTrailingComma<u32> = 5u32.into();
    assert_eq!(err.inner, 5);
}

// `@Type` may be any type, not only a path.
#[derive(Debug, Error)]
#[from(@(String, u32))]
pub struct FromTupleType(pub String, pub u32);

#[derive(Debug, Error)]
#[from(static_msg(@&'static str))]
pub struct FromStaticStr {
    pub msg: String,
}

fn static_msg(msg: &str) -> FromStaticStr {
    FromStaticStr {
        msg: msg.to_string(),
    }
}

#[test]
fn from_non_path_types() {
    let err = FromTupleType::from(("a".to_string(), 1));
    assert_eq!((err.0.as_str(), err.1), ("a", 1));
    let err: FromStaticStr = "boom".into();
    assert_eq!(err.msg, "boom");
}
