use errare::From;

// Bare #[from] on a single-field tuple struct — no derive(Error).
#[derive(Debug, From)]
#[from]
pub struct Wrapper(pub String);

#[test]
fn from_derive_single_field_tuple() {
    let w: Wrapper = "hello".to_string().into();
    assert_eq!(w.0, "hello");
}

// Bare #[from] on a named struct.
#[derive(Debug, From)]
#[from]
pub struct Named {
    pub msg: String,
}

#[test]
fn from_derive_single_field_named() {
    let n: Named = "hi".to_string().into();
    assert_eq!(n.msg, "hi");
}

// Defaults form: one field defaulted, one from the From type.
#[derive(Debug, From)]
#[from(.code = 404u32)]
pub struct WithDefault {
    pub msg: String,
    pub code: u32,
}

#[test]
fn from_derive_with_default() {
    let w: WithDefault = "not found".to_string().into();
    assert_eq!(w.msg, "not found");
    assert_eq!(w.code, 404);
}

// Explicit source type (@Type).
#[derive(Clone, Debug)]
pub struct Src {
    pub label: String,
    pub value: u32,
}

#[derive(Debug, From)]
#[from(@Src)]
pub struct ExplicitSrc {
    pub label: String,
    pub value: u32,
}

#[test]
fn from_derive_explicit_type() {
    let e: ExplicitSrc = Src {
        label: "x".to_string(),
        value: 7,
    }
    .into();
    assert_eq!(e.label, "x");
    assert_eq!(e.value, 7);
}

// #[from] on enum variants.
#[derive(Debug, From)]
pub enum MyEnum {
    #[from]
    Str(String),
    #[from]
    Num(u32),
}

#[test]
fn from_derive_enum_str_variant() {
    let e: MyEnum = "oops".to_string().into();
    assert!(matches!(e, MyEnum::Str(_)));
}

#[test]
fn from_derive_enum_num_variant() {
    let e: MyEnum = 42u32.into();
    assert!(matches!(e, MyEnum::Num(42)));
}

// #[from] on an enum variant with a default.
#[derive(Debug, From)]
pub enum EnumWithDefault {
    #[from(.code = 500u32)]
    Error { msg: String, code: u32 },
}

#[test]
fn from_derive_enum_variant_with_default() {
    let e: EnumWithDefault = "boom".to_string().into();
    assert!(matches!(e, EnumWithDefault::Error { code: 500, .. }));
}

// Fn-call form on a struct.
fn make_wrapper(s: String) -> FnCallStruct {
    FnCallStruct { inner: s, extra: 0 }
}

#[derive(Debug, From)]
#[from(make_wrapper(@String))]
pub struct FnCallStruct {
    pub inner: String,
    pub extra: u32,
}

#[test]
fn from_derive_fn_call_struct() {
    let f: FnCallStruct = "test".to_string().into();
    assert_eq!(f.inner, "test");
    assert_eq!(f.extra, 0);
}

// Fn-call form on an enum.
fn build_a(s: String) -> FnCallEnum {
    FnCallEnum::A(s)
}

fn build_b(n: u32) -> FnCallEnum {
    FnCallEnum::B(n)
}

#[derive(Debug, From)]
#[from(build_a(@String))]
#[from(build_b(@u32))]
pub enum FnCallEnum {
    A(String),
    B(u32),
}

#[test]
fn from_derive_fn_call_enum_str() {
    let e: FnCallEnum = "hi".to_string().into();
    assert!(matches!(e, FnCallEnum::A(_)));
}

#[test]
fn from_derive_fn_call_enum_u32() {
    let e: FnCallEnum = 9u32.into();
    assert!(matches!(e, FnCallEnum::B(9)));
}
