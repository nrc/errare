#![deny(unused_variables)]

use errare::{Display, Error};

// Fields not used in the display string must not warn.
#[derive(Debug, Display)]
pub enum UnusedFieldDisplay {
    #[display("only {a}")]
    Named { a: u32, b: u32 },
}

#[derive(Debug, Display)]
#[display("only {a}")]
pub struct UnusedFieldStruct {
    pub a: u32,
    pub b: u32,
}

#[derive(Debug, Display)]
pub enum EmptyDisplay {}

#[derive(Debug, Display)]
pub struct EmptyBracesDisplay {}

// derive(Error) — display attribute on structs

#[derive(Debug, Error)]
#[display("Unit")]
pub struct UnitError;

#[derive(Debug, Error)]
#[display("struct {message}")]
pub struct StructError {
    pub message: String,
}

#[derive(Debug, Error)]
#[display("tuple {0}")]
pub struct TupleError(pub String);

#[derive(Debug, Error)]
#[display("{0} and {1}")]
pub struct TwoFieldTuple(pub String, pub i32);

#[derive(Debug, Error)]
pub struct NoDisplayStruct;

#[derive(Debug, Error)]
pub struct NoDisplayTuple(pub String);

#[derive(Debug, Error)]
#[display("{value}")]
pub struct GenericError<T: core::fmt::Debug + core::fmt::Display> {
    pub value: T,
}

#[test]
fn unit_struct_display_attr() {
    assert_eq!(UnitError.to_string(), "Unit");
}

#[test]
fn named_struct_display_attr() {
    let err = StructError {
        message: "oops".into(),
    };
    assert_eq!(err.to_string(), "struct oops");
}

#[test]
fn tuple_struct_display_attr() {
    assert_eq!(TupleError("oops".into()).to_string(), "tuple oops");
}

#[test]
fn tuple_struct_two_fields() {
    assert_eq!(
        TwoFieldTuple("hello".into(), 42).to_string(),
        "hello and 42"
    );
}

#[test]
fn no_display_struct_uses_name() {
    assert_eq!(NoDisplayStruct.to_string(), "NoDisplayStruct");
}

#[test]
fn no_display_tuple_struct_uses_name() {
    assert_eq!(NoDisplayTuple("oops".into()).to_string(), "NoDisplayTuple");
}

#[test]
fn generic_struct_display() {
    assert_eq!(GenericError { value: 42 }.to_string(), "42");
    assert_eq!(GenericError { value: "hello" }.to_string(), "hello");
}

// derive(Error) — display attribute on enums

#[derive(Debug, Error)]
pub enum EnumError {
    #[display("foo")]
    Foo,
    #[display("bar")]
    Bar,
}

#[derive(Debug, Error)]
pub enum FieldedEnum {
    #[display("named: {msg}")]
    Named { msg: String },
    #[display("tuple: {0}")]
    Tuple(String),
}

#[derive(Debug, Error)]
pub enum MixedEnum {
    #[display("explicit")]
    WithDisplay,
    WithoutDisplay,
}

#[derive(Debug, Error)]
pub enum NoDisplayEnum {
    Foo,
    Bar,
}

#[derive(Debug, Error)]
#[display("whole enum display")]
pub enum WholeEnumDisplay {
    Foo,
    Bar,
}

#[test]
fn enum_per_variant_display() {
    assert_eq!(EnumError::Foo.to_string(), "foo");
    assert_eq!(EnumError::Bar.to_string(), "bar");
}

#[test]
fn enum_named_field_variant_display() {
    assert_eq!(
        FieldedEnum::Named { msg: "hi".into() }.to_string(),
        "named: hi"
    );
}

#[test]
fn enum_tuple_variant_display() {
    assert_eq!(FieldedEnum::Tuple("hi".into()).to_string(), "tuple: hi");
}

#[test]
fn mixed_enum_display() {
    assert_eq!(MixedEnum::WithDisplay.to_string(), "explicit");
    assert_eq!(MixedEnum::WithoutDisplay.to_string(), "WithoutDisplay");
}

#[test]
fn no_display_enum_uses_variant_name() {
    assert_eq!(NoDisplayEnum::Foo.to_string(), "Foo");
    assert_eq!(NoDisplayEnum::Bar.to_string(), "Bar");
}

#[test]
fn whole_enum_display() {
    assert_eq!(WholeEnumDisplay::Foo.to_string(), "whole enum display");
    assert_eq!(WholeEnumDisplay::Bar.to_string(), "whole enum display");
}

// derive(Display) — no Error impl

#[derive(Debug, Display)]
#[display("display only")]
pub struct DisplayOnlyStruct;

#[derive(Debug, Display)]
#[display("{0}")]
pub struct DisplayOnlyTuple(pub i32);

#[derive(Debug, Display)]
pub enum DisplayOnlyEnum {
    #[display("alpha")]
    Alpha,
    #[display("beta: {msg}")]
    Beta { msg: String },
    #[display("gamma: {0}")]
    Gamma(u32),
}

#[test]
fn display_only_unit_struct() {
    assert_eq!(DisplayOnlyStruct.to_string(), "display only");
}

#[test]
fn display_only_tuple_struct() {
    assert_eq!(DisplayOnlyTuple(42).to_string(), "42");
}

#[test]
fn display_only_enum() {
    assert_eq!(DisplayOnlyEnum::Alpha.to_string(), "alpha");
    assert_eq!(
        DisplayOnlyEnum::Beta { msg: "hi".into() }.to_string(),
        "beta: hi"
    );
    assert_eq!(DisplayOnlyEnum::Gamma(7).to_string(), "gamma: 7");
}

#[test]
fn empty_enum_display() {
    fn assert_display<T: core::fmt::Display>() {}
    assert_display::<EmptyDisplay>();
}

#[test]
fn empty_braces_struct_display() {
    assert_eq!(EmptyBracesDisplay {}.to_string(), "EmptyBracesDisplay");
}

// A field named `f` doesn't clash with the formatter.
#[derive(Debug, Error)]
#[display("f is {f}")]
pub struct FieldNamedF {
    pub f: u32,
}

#[derive(Debug, Display)]
pub enum VariantFieldNamedF {
    #[display("f is {f}")]
    A { f: u32 },
}

#[test]
fn field_named_f() {
    assert_eq!(FieldNamedF { f: 1 }.to_string(), "f is 1");
    assert_eq!(VariantFieldNamedF::A { f: 2 }.to_string(), "f is 2");
}
