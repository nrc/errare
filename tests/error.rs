use errare::Error;

#[derive(Debug, Error)]
pub struct UnitError;

#[derive(Debug, Error)]
pub enum EnumError {
    Foo,
}

#[test]
fn struct_is_error() {
    let _: &dyn core::error::Error = &UnitError;
}

#[test]
fn enum_is_error() {
    let _: &dyn core::error::Error = &EnumError::Foo;
}

#[test]
fn source_is_none_by_default() {
    use core::error::Error;
    assert!(UnitError.source().is_none());
    assert!(EnumError::Foo.source().is_none());
}
