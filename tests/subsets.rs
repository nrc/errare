use errare::Error;

#[derive(Debug, Error)]
#[subsets(Big)]
pub enum Small {
    Tuple(String),
    Named { code: u32 },
    Unit,
}

#[derive(Debug, Error)]
pub enum Big {
    Tuple(String),
    Named { code: u32 },
    Unit,
    Extra,
}

#[test]
fn subset_tuple_variant() {
    let small = Small::tuple("oops");
    let big: Big = small.into();
    assert!(matches!(big, Big::Tuple(_)));
}

#[test]
fn subset_named_variant() {
    let small = Small::named(42u32);
    let big: Big = small.into();
    assert!(matches!(big, Big::Named { code: 42 }));
}

#[test]
fn subset_unit_variant() {
    let small = Small::unit();
    let big: Big = small.into();
    assert!(matches!(big, Big::Unit));
}

#[derive(Debug, Error)]
#[subsets(Container)]
pub struct NamedStruct {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
#[subsets(Container)]
pub struct TupleStruct(pub String, pub u32);

#[derive(Debug, Error)]
#[subsets(Container)]
pub struct UnitStruct;

#[derive(Debug, Error)]
pub enum Container {
    NamedStruct(String, u32),
    TupleStruct(String, u32),
    UnitStruct,
    Other,
}

#[test]
fn subset_named_struct() {
    let s = NamedStruct::new("oops", 42u32);
    let c: Container = s.into();
    assert!(matches!(c, Container::NamedStruct(_, 42)));
}

#[test]
fn subset_tuple_struct() {
    let s = TupleStruct::new("oops", 42u32);
    let c: Container = s.into();
    assert!(matches!(c, Container::TupleStruct(_, 42)));
}

#[test]
fn subset_unit_struct() {
    let s = UnitStruct::new();
    let c: Container = s.into();
    assert!(matches!(c, Container::UnitStruct));
}

#[derive(Debug, Error)]
#[subsets(TargetA, TargetB)]
pub enum MultiSubset {
    Foo(u32),
}

#[derive(Debug, Error)]
pub enum TargetA {
    Foo(u32),
    Bar,
}

#[derive(Debug, Error)]
pub enum TargetB {
    Foo(u32),
    Baz,
}

#[test]
fn subset_multiple_targets() {
    let a: TargetA = MultiSubset::Foo(1).into();
    let b: TargetB = MultiSubset::Foo(2).into();
    assert!(matches!(a, TargetA::Foo(1)));
    assert!(matches!(b, TargetB::Foo(2)));
}
