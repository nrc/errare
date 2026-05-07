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

// #[subset_into] controls how each variant maps when generating the From impl.
// Tests bare form (forward fields), rename form, and custom-construction form.
#[derive(Debug, Error)]
#[subsets(BigWithAttr)]
pub enum SmallWithAttr {
    #[subset_into]
    Tuple(String),
    #[subset_into(Aliased)]
    Named { code: u32 },
    #[subset_into(WithCode(42u32))]
    Unit,
}

#[derive(Debug, Error)]
pub enum BigWithAttr {
    Tuple(String),
    Named { code: u32 },
    Unit,
    Extra,
    Aliased { code: u32 },
    WithCode(u32),
}

#[test]
fn subset_into_bare_forwards_fields() {
    let small = SmallWithAttr::tuple("oops");
    let big: BigWithAttr = small.into();
    assert!(matches!(big, BigWithAttr::Tuple(_)));
}

#[test]
fn subset_into_rename() {
    let small = SmallWithAttr::named(42u32);
    let big: BigWithAttr = small.into();
    assert!(matches!(big, BigWithAttr::Aliased { code: 42 }));
}

#[test]
fn subset_into_custom_construction() {
    let small = SmallWithAttr::unit();
    let big: BigWithAttr = small.into();
    assert!(matches!(big, BigWithAttr::WithCode(42)));
}

// Field-ref substitution: `.N` / `.field` replaced by the bound variable with `.into()`.
#[derive(Debug, Error)]
#[subsets(FieldRefTarget)]
pub enum FieldRefSource {
    #[subset_into(Mapped(.0))]
    Str(String),
    #[subset_into(Coded(.0, .1))]
    Both(String, u32),
}

#[derive(Debug, Error)]
pub enum FieldRefTarget {
    Mapped(String),
    Coded(String, u32),
}

#[test]
fn subset_into_field_ref_single() {
    let t: FieldRefTarget = FieldRefSource::Str("hi".to_string()).into();
    assert!(matches!(t, FieldRefTarget::Mapped(_)));
}

#[test]
fn subset_into_field_ref_multi() {
    let t: FieldRefTarget = FieldRefSource::Both("hi".to_string(), 7u32).into();
    assert!(matches!(t, FieldRefTarget::Coded(_, 7)));
}

// Named source: `.field` → `field.into()`
#[derive(Debug, Error)]
#[subsets(NamedRefTarget)]
pub enum NamedRefSource {
    #[subset_into(Pair(.msg, .code))]
    Item { msg: String, code: u32 },
}

#[derive(Debug, Error)]
pub enum NamedRefTarget {
    Pair(String, u32),
}

#[test]
fn subset_into_named_field_ref() {
    let t: NamedRefTarget = NamedRefSource::Item {
        msg: "x".to_string(),
        code: 3,
    }
    .into();
    assert!(matches!(t, NamedRefTarget::Pair(_, 3)));
}

// Mix of field ref and plain expr.
#[derive(Debug, Error)]
#[subsets(MixTarget)]
pub enum MixSource {
    #[subset_into(Mixed(.0, 99u32))]
    Foo(String),
}

#[derive(Debug, Error)]
pub enum MixTarget {
    Mixed(String, u32),
}

#[test]
fn subset_into_mix_ref_and_expr() {
    let t: MixTarget = MixSource::Foo("a".to_string()).into();
    assert!(matches!(t, MixTarget::Mixed(_, 99)));
}
