use errare::Error;

#[derive(Debug, Error)]
pub struct UnitCtor;

#[derive(Debug, Error)]
pub struct NamedCtor {
    pub code: u32,
    pub message: String,
}

#[derive(Debug, Error)]
pub struct TupleCtor(pub u32, pub String);

#[derive(Debug, Error)]
pub enum EnumCtor {
    Unit,
    Named { code: u32, message: String },
    Tuple(u32, String),
}

#[derive(Debug, Error)]
#[noctor]
pub struct NoctorStruct;

#[derive(Debug, Error)]
#[noctor]
pub enum NoctorEnum {
    Foo,
}

#[derive(Debug, Error)]
pub enum NoctorVariant {
    #[noctor]
    Skipped,
    Generated,
}

#[test]
fn ctor_unit_struct() {
    let err = UnitCtor::new();
    assert_eq!(err.to_string(), "UnitCtor");
}

#[test]
fn ctor_named_struct() {
    let err = NamedCtor::new(42, "oops".into());
    assert_eq!(err.code, 42);
    assert_eq!(err.message, "oops");
}

#[test]
fn ctor_tuple_struct() {
    let err = TupleCtor::new(42, "oops".into());
    assert_eq!(err.0, 42);
    assert_eq!(err.1, "oops");
}

#[test]
fn ctor_enum_unit_variant() {
    let err = EnumCtor::unit();
    assert!(matches!(err, EnumCtor::Unit));
}

#[test]
fn ctor_enum_named_variant() {
    let err = EnumCtor::named(42, "oops".into());
    assert!(matches!(err, EnumCtor::Named { code: 42, .. }));
}

#[test]
fn ctor_enum_tuple_variant() {
    let err = EnumCtor::tuple(42, "oops".into());
    assert!(matches!(err, EnumCtor::Tuple(42, _)));
}

#[test]
fn noctor_variant_skips_only_that_variant() {
    let err = NoctorVariant::generated();
    assert!(matches!(err, NoctorVariant::Generated));
}
