use errare::{Display, Error, From};

#[derive(Debug, Error)]
#[from(.missing = 0)]
pub struct FromUnknownField {
    pub msg: String,
}

#[derive(Debug, Error)]
#[ctor(.1 = 0)]
pub struct CtorUnknownIndex(pub u32);

#[derive(Debug, Error)]
#[ctor(Variant)]
pub struct CtorVariantOnStruct(pub u32);

#[derive(Debug, Error)]
pub enum TwoFroms {
    #[from]
    #[from(.code = 0)]
    A { msg: String, code: u32 },
}

#[derive(Debug, Error)]
#[ctor(.code = 0, .code = 1)]
pub struct RepeatedDefault {
    pub msg: String,
    pub code: u32,
}

#[derive(Debug, Error)]
#[from]
pub enum FromOnEnum {
    A(String),
}

#[derive(Debug, Error)]
pub enum StraySubsetInto {
    #[subset_into(Other)]
    A,
}

#[derive(Debug, Error)]
#[subsets(PatTarget)]
pub enum PatArity {
    #[subset_into(Some(x) => A(x))]
    Two(Option<u32>, u32),
}

#[derive(Debug, Error)]
#[subsets(PatTarget)]
pub enum PatNamed {
    #[subset_into(x => B(x))]
    Named { x: u32 },
}

#[derive(Debug, Display)]
#[display("a")]
#[display("b")]
pub struct TwoDisplays;

#[derive(Debug, Error)]
#[trace]
pub struct BareTrace;

#[derive(Debug, From)]
#[from]
#[trace(on-drop)]
pub struct OnDropFrom(pub String);

#[errare::subsets(UnionTarget)]
pub union SubsetsOnUnion {
    a: u32,
}

#[derive(Debug, Error)]
#[subsets(PatTarget)]
pub enum TwoSubsetIntos {
    #[subset_into(A)]
    #[subset_into(B)]
    X(u32),
}

#[derive(Debug, Error)]
#[subsets(PatTarget)]
pub enum SubsetIntoBadField {
    #[subset_into(A(.0))]
    Named { x: u32 },
}

#[derive(Debug, Error)]
#[trace(yes on-drop)]
pub struct TraceNoComma;

#[errare::test(foo)]
fn test_with_args() {}

#[errare::main(foo)]
fn main_with_args() {}

fn main() {}
