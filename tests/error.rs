use errare::Error;

#[derive(Debug, Error)]
pub struct UnitError;

#[derive(Debug, Error)]
pub enum EmptyError {}

#[derive(Debug, Error)]
pub struct EmptyBracesError {}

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

#[test]
fn empty_enum_error() {
    fn assert_error<T: core::error::Error>() {}
    assert_error::<EmptyError>();
}

#[test]
fn empty_braces_struct_error() {
    let _: &dyn core::error::Error = &EmptyBracesError {};
}
