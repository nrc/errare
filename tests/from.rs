use errare::Error;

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
