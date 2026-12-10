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

// Every `#[subsets]` attribute is used.
#[derive(Debug, Error)]
#[subsets(RepeatedA)]
#[subsets(RepeatedB)]
pub enum Repeated {
    X,
}

#[derive(Debug)]
pub enum RepeatedA {
    X,
}

#[derive(Debug)]
pub enum RepeatedB {
    X,
}

#[test]
fn subsets_repeated() {
    let _: RepeatedA = Repeated::X.into();
    let _: RepeatedB = Repeated::X.into();
}

// Forwarded fields are converted with `Into`.
#[derive(Debug, Error)]
#[subsets(Widened)]
pub enum Narrow {
    Code(u16),
    Named { code: u16 },
}

#[derive(Debug, Error)]
#[subsets(Widened)]
pub struct NarrowStruct(pub u16);

#[derive(Debug)]
pub enum Widened {
    Code(u32),
    Named { code: u32 },
    NarrowStruct(u32),
}

#[test]
fn subsets_forwarding_converts_fields() {
    assert!(matches!(Widened::from(Narrow::Code(1)), Widened::Code(1)));
    assert!(matches!(
        Widened::from(Narrow::Named { code: 2 }),
        Widened::Named { code: 2 }
    ));
    assert!(matches!(
        Widened::from(NarrowStruct(3)),
        Widened::NarrowStruct(3)
    ));
}

// `@` in `into` converts the input with `Into`.
#[derive(Debug, Error)]
#[subsets(KindWrapper into Wrapped(@))]
pub enum Leaf {
    X,
}

#[derive(Debug)]
pub struct Kind;

impl From<Leaf> for Kind {
    fn from(_: Leaf) -> Self {
        Kind
    }
}

#[derive(Debug)]
pub enum KindWrapper {
    Wrapped(Kind),
}

#[test]
fn subsets_into_converts_input() {
    assert!(matches!(
        KindWrapper::from(Leaf::X),
        KindWrapper::Wrapped(Kind)
    ));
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

// ── `into` VIE on `#[subsets]` ────────────────────────────────────────────────

// Named struct source: `.field` → `value.field`
#[derive(Debug, Error)]
#[subsets(IntoNamedTarget into Wrapped(.msg, .code))]
pub struct IntoNamedSource {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
pub enum IntoNamedTarget {
    Wrapped(String, u32),
}

#[test]
fn subsets_into_struct_named_fields() {
    let t: IntoNamedTarget = IntoNamedSource::new("hi", 42u32).into();
    assert!(matches!(t, IntoNamedTarget::Wrapped(_, 42)));
}

// Tuple struct source: `.N` → `value.N`
#[derive(Debug, Error)]
#[subsets(IntoTupleTarget into Item(.0, .1))]
pub struct IntoTupleSource(pub String, pub u32);

#[derive(Debug, Error)]
pub enum IntoTupleTarget {
    Item(String, u32),
}

#[test]
fn subsets_into_struct_positional_fields() {
    let t: IntoTupleTarget = IntoTupleSource::new("hi", 42u32).into();
    assert!(matches!(t, IntoTupleTarget::Item(_, 42)));
}

// Struct source: `@` → the whole value
#[derive(Debug, Error)]
#[subsets(IntoAtTarget into Contains(@))]
pub struct IntoAtSource {
    pub x: u32,
}

#[derive(Debug, Error)]
pub enum IntoAtTarget {
    Contains(IntoAtSource),
}

#[test]
fn subsets_into_struct_at_whole_value() {
    let s = IntoAtSource::new(7u32);
    let t: IntoAtTarget = s.into();
    let IntoAtTarget::Contains(inner) = t;
    assert_eq!(inner.x, 7);
}

// Struct source: `@.f` is equivalent to `.f`
#[derive(Debug, Error)]
#[subsets(IntoAtFieldTarget into Item(@.msg))]
pub struct IntoAtFieldSource {
    pub msg: String,
}

#[derive(Debug, Error)]
pub enum IntoAtFieldTarget {
    Item(String),
}

#[test]
fn subsets_into_struct_at_field() {
    let t: IntoAtFieldTarget = IntoAtFieldSource::new("hello").into();
    let IntoAtFieldTarget::Item(s) = t;
    assert_eq!(s, "hello");
}

// Mix of field access and plain expression
#[derive(Debug, Error)]
#[subsets(IntoMixTarget into Mixed(.code, 99u32))]
pub struct IntoMixSource {
    pub code: u32,
}

#[derive(Debug, Error)]
pub enum IntoMixTarget {
    Mixed(u32, u32),
}

#[test]
fn subsets_into_struct_mix_field_and_expr() {
    let t: IntoMixTarget = IntoMixSource::new(42u32).into();
    assert!(matches!(t, IntoMixTarget::Mixed(42, 99)));
}

// Named VIE syntax (`Variant { field: val }`)
#[derive(Debug, Error)]
#[subsets(IntoNamedVIETarget into Pair { x: .msg, y: .code })]
pub struct IntoNamedVIESource {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
pub enum IntoNamedVIETarget {
    Pair { x: String, y: u32 },
}

#[test]
fn subsets_into_named_vie_syntax() {
    let t: IntoNamedVIETarget = IntoNamedVIESource::new("hi", 5u32).into();
    assert!(matches!(t, IntoNamedVIETarget::Pair { x: _, y: 5 }));
}

// Unit VIE (no input referenced; param name is `_value`)
#[derive(Debug, Error)]
#[subsets(IntoUnitVIETarget into Sentinel)]
pub struct IntoUnitVIESource {
    pub x: u32,
}

#[derive(Debug, Error)]
pub enum IntoUnitVIETarget {
    Sentinel,
    Other,
}

#[test]
fn subsets_into_unit_vie() {
    let t: IntoUnitVIETarget = IntoUnitVIESource::new(7u32).into();
    assert!(matches!(t, IntoUnitVIETarget::Sentinel));
}

// Enum source: `@` wraps the whole enum value
#[derive(Debug, Error)]
#[subsets(IntoEnumAtTarget into Wrapped(@))]
pub enum IntoEnumAtSource {
    A(String),
    B,
}

#[derive(Debug, Error)]
pub enum IntoEnumAtTarget {
    Wrapped(IntoEnumAtSource),
    Other,
}

#[test]
fn subsets_into_enum_at_whole_value() {
    let t: IntoEnumAtTarget = IntoEnumAtSource::A("hi".to_string()).into();
    assert!(matches!(
        t,
        IntoEnumAtTarget::Wrapped(IntoEnumAtSource::A(_))
    ));
}

// Multiple targets: one with `into`, one with default match-based impl
#[derive(Debug, Error)]
#[subsets(MixedIntoA into Wrapped(@), MixedIntoB)]
pub enum MixedIntoSource {
    Foo(u32),
}

#[derive(Debug, Error)]
pub enum MixedIntoA {
    Wrapped(MixedIntoSource),
}

#[derive(Debug, Error)]
pub enum MixedIntoB {
    Foo(u32),
}

#[test]
fn subsets_into_mixed_targets() {
    let a: MixedIntoA = MixedIntoSource::Foo(1u32).into();
    let b: MixedIntoB = MixedIntoSource::Foo(2u32).into();
    assert!(matches!(a, MixedIntoA::Wrapped(MixedIntoSource::Foo(1))));
    assert!(matches!(b, MixedIntoB::Foo(2)));
}

// Default path: multiple fields in a tuple variant — confirm all field values forwarded.
#[derive(Debug, Error)]
#[subsets(MultiUnnamedTarget)]
pub enum MultiUnnamedSource {
    Both(String, u32),
}

#[derive(Debug, Error)]
pub enum MultiUnnamedTarget {
    Both(String, u32),
    Other,
}

#[test]
fn subset_default_multi_unnamed_fields() {
    let t: MultiUnnamedTarget = MultiUnnamedSource::Both("hi".to_string(), 99).into();
    assert!(matches!(&t, MultiUnnamedTarget::Both(s, 99) if s == "hi"));
}

// Default path: multiple named fields — confirm all field values forwarded.
#[derive(Debug, Error)]
#[subsets(MultiNamedTarget)]
pub enum MultiNamedSource {
    Pair { label: String, count: u32 },
}

#[derive(Debug, Error)]
pub enum MultiNamedTarget {
    Pair { label: String, count: u32 },
    Other,
}

#[test]
fn subset_default_multi_named_fields() {
    let t: MultiNamedTarget = MultiNamedSource::Pair {
        label: "x".to_string(),
        count: 5,
    }
    .into();
    assert!(matches!(&t, MultiNamedTarget::Pair { label, count: 5 } if label == "x"));
}

// Custom named `#[subset_into(Variant { field: expr })]` form.
#[derive(Debug, Error)]
#[subsets(NamedFormTarget)]
pub enum NamedFormSource {
    #[subset_into(Built { label: .msg, value: .code })]
    Item { msg: String, code: u32 },
}

#[derive(Debug, Error)]
pub enum NamedFormTarget {
    Built { label: String, value: u32 },
}

#[test]
fn subset_into_custom_named_form() {
    let t: NamedFormTarget = NamedFormSource::Item {
        msg: "hello".to_string(),
        code: 7,
    }
    .into();
    assert!(matches!(&t, NamedFormTarget::Built { label, value: 7 } if label == "hello"));
}

// Mix: some variants annotated with #[subset_into], some using the default path.
#[derive(Debug, Error)]
#[subsets(PartialOverrideTarget)]
pub enum PartialOverrideSource {
    #[subset_into(Renamed)]
    Original(String),
    Passthrough(u32),
}

#[derive(Debug, Error)]
pub enum PartialOverrideTarget {
    Renamed(String),
    Passthrough(u32),
    Other,
}

#[test]
fn subset_partial_override_annotated_variant() {
    let t: PartialOverrideTarget = PartialOverrideSource::Original("hi".to_string()).into();
    assert!(matches!(t, PartialOverrideTarget::Renamed(_)));
}

#[test]
fn subset_partial_override_default_variant() {
    let t: PartialOverrideTarget = PartialOverrideSource::Passthrough(42).into();
    assert!(matches!(t, PartialOverrideTarget::Passthrough(42)));
}

// `into` VIE on an enum source (unit VIE — no fields referenced).
#[derive(Debug, Error)]
#[subsets(IntoEnumUnitTarget into Sentinel)]
pub enum IntoEnumUnitSource {
    A(String),
    B,
}

#[derive(Debug, Error)]
pub enum IntoEnumUnitTarget {
    Sentinel,
    Other,
}

#[test]
fn subsets_into_enum_unit_vie() {
    let t: IntoEnumUnitTarget = IntoEnumUnitSource::A("hi".to_string()).into();
    assert!(matches!(t, IntoEnumUnitTarget::Sentinel));
}

// Second variant for the enum `@` whole-value test.
#[test]
fn subsets_into_enum_at_second_variant() {
    let t: IntoEnumAtTarget = IntoEnumAtSource::B.into();
    assert!(matches!(t, IntoEnumAtTarget::Wrapped(IntoEnumAtSource::B)));
}

// `#[subset_into(Pat => Variant(args))]` pattern-match form
#[derive(Debug, Error)]
#[subsets(PatMatchTarget)]
pub enum PatMatchSource {
    #[subset_into(Some(x) => Present(x), None => Absent())]
    Wrapped(Option<u32>),
    #[subset_into(x => Other(x))]
    Plain(u32),
}

#[derive(Debug, Error)]
pub enum PatMatchTarget {
    Present(u32),
    Absent(),
    Other(u32),
}

#[test]
fn subset_into_pattern_match_some() {
    let t: PatMatchTarget = PatMatchSource::Wrapped(Some(7)).into();
    assert!(matches!(t, PatMatchTarget::Present(7)));
}

#[test]
fn subset_into_pattern_match_none() {
    let t: PatMatchTarget = PatMatchSource::Wrapped(None).into();
    assert!(matches!(t, PatMatchTarget::Absent()));
}

#[test]
fn subset_into_pattern_match_plain() {
    let t: PatMatchTarget = PatMatchSource::Plain(3).into();
    assert!(matches!(t, PatMatchTarget::Other(3)));
}

// Pattern-match on a multi-field variant: one tuple element per field, and args converted with
// `Into`.
#[derive(Debug, Error)]
#[subsets(MultiPatTarget)]
pub enum MultiPatSource {
    #[subset_into((Some(x), code) => Present(x, code), (None, code) => Absent(code))]
    Wrapped(Option<u16>, u16),
}

#[derive(Debug)]
pub enum MultiPatTarget {
    Present(u32, u32),
    Absent(u32),
}

#[test]
fn subset_into_pattern_multi_field() {
    let t: MultiPatTarget = MultiPatSource::Wrapped(Some(1), 2).into();
    assert!(matches!(t, MultiPatTarget::Present(1, 2)));
    let t: MultiPatTarget = MultiPatSource::Wrapped(None, 3).into();
    assert!(matches!(t, MultiPatTarget::Absent(3)));
}

// Pattern-match with a wildcard: bound variable not needed on the RHS.
#[derive(Debug, Error)]
#[subsets(WildcardPatTarget)]
pub enum WildcardPatSource {
    #[subset_into(_ => Ignored())]
    Dropped(String),
}

#[derive(Debug, Error)]
pub enum WildcardPatTarget {
    Ignored(),
    Other,
}

#[test]
fn subset_into_pattern_wildcard() {
    let t: WildcardPatTarget = WildcardPatSource::Dropped("anything".to_string()).into();
    assert!(matches!(t, WildcardPatTarget::Ignored()));
}

// Pattern-match with an OR pattern (`0 | 1` is one pattern, not two arms).
#[derive(Debug, Error)]
#[subsets(OrPatTarget)]
pub enum OrPatSource {
    #[subset_into(0 | 1 => Small(), _ => Large())]
    Num(u32),
}

#[derive(Debug, Error)]
pub enum OrPatTarget {
    Small(),
    Large(),
}

#[test]
fn subset_into_pattern_or() {
    let t: OrPatTarget = OrPatSource::Num(1).into();
    assert!(matches!(t, OrPatTarget::Small()));
}

#[test]
fn subset_into_pattern_or_fallthrough() {
    let t: OrPatTarget = OrPatSource::Num(99).into();
    assert!(matches!(t, OrPatTarget::Large()));
}

// Pattern-match with a complex expression in the RHS argument (not just identity).
#[derive(Debug, Error)]
#[subsets(ComplexExprTarget)]
pub enum ComplexExprSource {
    #[subset_into(x => Doubled(x * 2))]
    Num(u32),
}

#[derive(Debug, Error)]
pub enum ComplexExprTarget {
    Doubled(u32),
}

#[test]
fn subset_into_pattern_complex_rhs_expr() {
    let t: ComplexExprTarget = ComplexExprSource::Num(5).into();
    assert!(matches!(t, ComplexExprTarget::Doubled(10)));
}

// Fields which `#[subset_into]` doesn't use don't warn.
#[deny(unused_variables)]
pub mod unused_fields {
    use errare::Error;

    #[derive(Debug, Error)]
    #[subsets(Target)]
    pub enum Source {
        #[subset_into(Msg(.msg))]
        Named { msg: String, code: u32 },
    }

    #[derive(Debug)]
    pub enum Target {
        Msg(String),
    }
}
