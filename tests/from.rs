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
    let err = PartialDefaultsNamed::from("oops".to_string());
    assert_eq!(err.msg, "oops");
    assert_eq!(err.code, 0);
}

#[test]
fn from_partial_defaults_tuple() {
    let err = PartialDefaultsTuple::from("oops".to_string());
    assert_eq!(err.0, "oops");
    assert_eq!(err.1, 99);
}

#[test]
fn from_variant_named_default() {
    let err = EnumWithDefaults::from("oops".to_string());
    assert!(matches!(err, EnumWithDefaults::NotFound { code: 404, .. }));
}

#[test]
fn from_variant_positional_default() {
    let err = EnumWithDefaults::from(42u32);
    assert!(matches!(err, EnumWithDefaults::Detailed(_, 42)));
}

#[test]
fn from_unnamed_struct() {
    let err = TupleFrom::from("oops".to_string());
    assert_eq!(err.0, "oops");
}

#[test]
fn from_named_struct() {
    let err = NamedFrom::from("oops".to_string());
    assert_eq!(err.msg, "oops");
}

#[test]
fn from_unnamed_variant() {
    let err = EnumFrom::from("oops".to_string());
    assert!(matches!(err, EnumFrom::Str(_)));
}

#[test]
fn from_named_variant() {
    let err = EnumFrom::from(42u32);
    assert!(matches!(err, EnumFrom::Num { code: 42 }));
}

#[test]
fn from_multi_unnamed_struct() {
    let err = MultiTupleFrom::from(("oops".to_string(), 42u32));
    assert_eq!(err.0, "oops");
    assert_eq!(err.1, 42);
}

#[test]
fn from_multi_named_struct() {
    let err = MultiNamedFrom::from(("oops".to_string(), 42u32));
    assert_eq!(err.msg, "oops");
    assert_eq!(err.code, 42);
}

#[test]
fn from_multi_unnamed_variant() {
    let err = EnumFrom::from(("oops".to_string(), 42u32));
    assert!(matches!(err, EnumFrom::Both(_, 42)));
}

#[test]
fn from_multi_named_variant() {
    let err = EnumFromNamed::from(("oops".to_string(), 99i32));
    assert!(matches!(err, EnumFromNamed::BothNamed { code: 99, .. }));
}
