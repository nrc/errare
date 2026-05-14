use errare::{Errare, Error};

// ── #[ctor(.field = *.key)] ───────────────────────────────────────────────────

#[derive(Debug, Error)]
#[ctor(.op = *.operation)]
pub struct CtorNamed {
    pub msg: String,
    pub op: String,
}

#[errare::test]
fn ctor_context_ref_named() {
    let err = errare::with_context!(operation = "upload".to_string() => {
        CtorNamed::with_defaults("failed")
    })
    .unwrap();
    assert_eq!(err.op, "upload");
    assert_eq!(err.msg, "failed");
}

#[derive(Debug, Error)]
#[ctor(.1 = *.operation)]
pub struct CtorTuple(pub String, pub String);

#[errare::test]
fn ctor_context_ref_tuple() {
    let err = errare::with_context!(operation = "export".to_string() => {
        CtorTuple::with_defaults("msg")
    })
    .unwrap();
    assert_eq!(err.1, "export");
}

// ── #[from(.field = *.key)] ───────────────────────────────────────────────────

#[derive(Debug, Error)]
#[from(.op = *.operation)]
pub struct FromNamed {
    pub msg: String,
    pub op: String,
}

#[errare::test]
fn from_context_ref_named() {
    let err = errare::with_context!(operation = "download".to_string() => {
        FromNamed::from("disk full".to_string())
    })
    .unwrap();
    assert_eq!(err.op, "download");
    assert_eq!(err.msg, "disk full");
}

#[derive(Debug, Error)]
pub enum FromEnum {
    #[from(.op = *.operation)]
    Request { msg: String, op: String },
}

#[errare::test]
fn from_context_ref_enum_variant() {
    let err = errare::with_context!(operation = "list".to_string() => {
        FromEnum::from("timeout".to_string())
    })
    .unwrap();
    assert!(matches!(&err, FromEnum::Request { op, .. } if op == "list"));
}

// ── #[from(@Type, .field = *.key)] ───────────────────────────────────────────

#[derive(Debug)]
pub struct Src {
    pub msg: String,
}

#[derive(Debug, Error)]
#[from(@Src, .op = *.operation)]
pub struct ExplicitCtx {
    pub msg: String,
    pub op: String,
}

#[errare::test]
fn from_explicit_context_ref() {
    let err = errare::with_context!(operation = "sync".to_string() => {
        ExplicitCtx::from(Src { msg: "connection lost".to_string() })
    })
    .unwrap();
    assert_eq!(err.msg, "connection lost");
    assert_eq!(err.op, "sync");
}

// ── #[from(fn(*.key, @Type))] ────────────────────────────────────────────────

#[derive(Debug, Error)]
#[display("{op}: {msg}")]
#[from(make_fn_ctx(*.operation, @String))]
pub struct FnCallCtx {
    pub msg: String,
    pub op: String,
}

fn make_fn_ctx(op: String, msg: String) -> FnCallCtx {
    FnCallCtx { msg, op }
}

#[errare::test]
fn from_fn_call_context_ref() {
    let err = errare::with_context!(operation = "export".to_string() => {
        FnCallCtx::from("send failed".to_string())
    })
    .unwrap();
    assert_eq!(err.op, "export");
    assert_eq!(err.msg, "send failed");
}

#[derive(Debug, Error)]
#[display("{op}: {msg}")]
#[from(make_fn_ctx2(@String, *.operation))]
pub struct FnCallCtx2 {
    pub msg: String,
    pub op: String,
}

fn make_fn_ctx2(msg: String, op: String) -> FnCallCtx2 {
    FnCallCtx2 { msg, op }
}

#[errare::test]
fn from_fn_call_context_ref_reversed() {
    let err = errare::with_context!(operation = "export".to_string() => {
        FnCallCtx2::from("send failed".to_string())
    })
    .unwrap();
    assert_eq!(err.op, "export");
    assert_eq!(err.msg, "send failed");
}

// ── #[subset_into(Variant(*.key, .field))] ────────────────────────────────────

#[derive(Debug, Error)]
#[subsets(FullError)]
pub enum SmallError {
    #[subset_into(Network(*.operation, .0))]
    Conn(String),
    Timeout,
}

#[derive(Debug, Error)]
pub enum FullError {
    Network(String, String),
    Timeout,
    Other,
}

#[errare::test]
fn subset_into_context_ref() {
    let full = errare::with_context!(operation = "connect".to_string() => {
        FullError::from(SmallError::conn("refused"))
    })
    .unwrap();
    assert!(matches!(&full, FullError::Network(op, _) if op == "connect"));
}

// ── #[subsets(Target into Variant(*.key, .field))] ───────────────────────────

#[derive(Clone, Debug, Error)]
#[subsets(Wrapper into Boxed(*.operation, .0))]
pub struct Source(pub String);

#[derive(Debug)]
pub enum Wrapper {
    Boxed(String, String),
}

#[errare::test]
fn subsets_into_vie_context_ref() {
    let w = errare::with_context!(operation = "wrap".to_string() => {
        Wrapper::from(Source("data".to_string()))
    })
    .unwrap();
    assert!(matches!(&w, Wrapper::Boxed(op, _) if op == "wrap"));
}

// ── Test `with_context!` macro itself ────────────────────────────────────────

#[errare::test]
fn with_context() {
    errare::with_context!(foo = 42u32, bar = "hello" => {
        let e = Errare::get_global().unwrap();
        let foo: u32 = e.get_context("foo").unwrap();
        assert_eq!(foo, 42);
        let bar: &str = e.get_context("bar").unwrap();
        assert_eq!(bar, "hello");
    })
    .unwrap();
}

#[cfg(not(debug_assertions))]
#[errare::test]
fn with_context_debug() {
    #[allow(unused_assignments)]
    let mut ran = false;
    errare::with_debug_context!(foo = 42u32, bar = "hello" => {
        let e = Errare::get_global().unwrap();
        e.get_context::<u32>("foo").unwrap_err();
        e.get_context::<&str>("bar").unwrap_err();
        ran = true;
    })
    .unwrap();
    assert!(ran);
}
