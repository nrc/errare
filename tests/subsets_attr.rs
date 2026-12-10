use errare::subsets;

// --- Enum: standalone #[subsets] without derive(Error) ---

#[subsets(Big)]
#[derive(Clone, Debug)]
pub enum Small {
    Tuple(String),
    Named { code: u32 },
    Unit,
}

#[derive(Debug)]
pub enum Big {
    Tuple(String),
    Named { code: u32 },
    Unit,
    Extra,
}

#[test]
fn standalone_enum_tuple_variant() {
    let small = Small::Tuple("oops".to_string());
    let big: Big = small.into();
    assert!(matches!(big, Big::Tuple(_)));
}

#[test]
fn standalone_enum_named_variant() {
    let small = Small::Named { code: 42 };
    let big: Big = small.into();
    assert!(matches!(big, Big::Named { code: 42 }));
}

#[test]
fn standalone_enum_unit_variant() {
    let small = Small::Unit;
    let big: Big = small.into();
    assert!(matches!(big, Big::Unit));
}

// --- Struct: standalone #[subsets] ---

#[subsets(Container)]
#[derive(Clone, Debug)]
pub struct Wrapper(pub String, pub u32);

#[derive(Debug)]
pub enum Container {
    Wrapper(String, u32),
    Other,
}

#[test]
fn standalone_struct() {
    let w = Wrapper("msg".to_string(), 7);
    let c: Container = w.into();
    assert!(matches!(c, Container::Wrapper(_, 7)));
}

// --- Multiple targets ---

#[subsets(TargetA, TargetB)]
#[derive(Clone, Debug)]
pub enum Multi {
    Foo(u32),
}

#[derive(Debug)]
pub enum TargetA {
    Foo(u32),
    Bar,
}

#[derive(Debug)]
pub enum TargetB {
    Foo(u32),
    Baz,
}

#[test]
fn standalone_multiple_targets() {
    let a: TargetA = Multi::Foo(1).into();
    let b: TargetB = Multi::Foo(2).into();
    assert!(matches!(a, TargetA::Foo(1)));
    assert!(matches!(b, TargetB::Foo(2)));
}

// subset_into on variants is stripped from the re-emitted item so it doesn't
// cause unknown-attribute errors when using the standalone #[subsets] attribute.
#[subsets(BigStandalone)]
#[derive(Clone, Debug)]
pub enum SmallStandalone {
    #[subset_into(Foo)]
    Foo(u32),
    #[subset_into(Extra(99u32))]
    Bar,
    #[subset_into(Named { code: 7u32 })]
    Named { _code: u32 },
}

#[derive(Debug)]
pub enum BigStandalone {
    Foo(u32),
    Bar,
    Extra(u32),
    Named { code: u32 },
}

#[test]
fn standalone_subset_into_forward() {
    let big: BigStandalone = SmallStandalone::Foo(9).into();
    assert!(matches!(big, BigStandalone::Foo(9)));
}

#[test]
fn standalone_subset_into_custom_tuple() {
    let big: BigStandalone = SmallStandalone::Bar.into();
    assert!(matches!(big, BigStandalone::Extra(99)));
}

#[test]
fn standalone_subset_into_struct_syntax() {
    let big: BigStandalone = SmallStandalone::Named { _code: 3 }.into();
    assert!(matches!(big, BigStandalone::Named { code: 7 }));
}

// `into` VIE in standalone #[subsets]: struct source with field access
#[subsets(StandaloneIntoTarget into Item(.0, .1))]
#[derive(Clone, Debug)]
pub struct StandaloneIntoSource(pub String, pub u32);

#[derive(Debug)]
pub enum StandaloneIntoTarget {
    Item(String, u32),
}

#[test]
fn standalone_subsets_into_struct() {
    let s = StandaloneIntoSource("hi".to_string(), 42);
    let t: StandaloneIntoTarget = s.into();
    assert!(matches!(t, StandaloneIntoTarget::Item(_, 42)));
}

// `into` VIE in standalone #[subsets]: enum source with `@` whole value
#[subsets(StandaloneEnumIntoTarget into Boxed(@))]
#[derive(Clone, Debug)]
pub enum StandaloneEnumIntoSource {
    Foo(u32),
    Bar,
}

#[derive(Debug)]
pub enum StandaloneEnumIntoTarget {
    Boxed(StandaloneEnumIntoSource),
}

#[test]
fn standalone_subsets_into_enum_at() {
    let t: StandaloneEnumIntoTarget = StandaloneEnumIntoSource::Bar.into();
    assert!(matches!(
        t,
        StandaloneEnumIntoTarget::Boxed(StandaloneEnumIntoSource::Bar)
    ));
}

// Pattern-match form in standalone #[subsets] (strip_subset_into must handle this syntax).
#[subsets(StandalonePatMatchTarget)]
#[derive(Clone, Debug)]
pub enum StandalonePatMatchSource {
    #[subset_into(Some(x) => Present(x), None => Absent())]
    Wrapped(Option<u32>),
}

#[derive(Debug)]
pub enum StandalonePatMatchTarget {
    Present(u32),
    Absent(),
}

#[test]
fn standalone_pattern_match_some() {
    let t: StandalonePatMatchTarget = StandalonePatMatchSource::Wrapped(Some(42)).into();
    assert!(matches!(t, StandalonePatMatchTarget::Present(42)));
}

#[test]
fn standalone_pattern_match_none() {
    let t: StandalonePatMatchTarget = StandalonePatMatchSource::Wrapped(None).into();
    assert!(matches!(t, StandalonePatMatchTarget::Absent()));
}

// Every standalone `#[subsets]` sees the `#[subset_into]` attributes.
#[subsets(RepeatedA)]
#[subsets(RepeatedB)]
#[derive(Debug)]
pub enum Repeated {
    #[subset_into(Renamed)]
    X,
}

#[derive(Debug)]
pub enum RepeatedA {
    Renamed,
    X,
}

#[derive(Debug)]
pub enum RepeatedB {
    Renamed,
    X,
}

#[test]
fn standalone_repeated_keeps_subset_into() {
    assert!(matches!(RepeatedA::from(Repeated::X), RepeatedA::Renamed));
    assert!(matches!(RepeatedB::from(Repeated::X), RepeatedB::Renamed));
}
