use errare::{Errare, Error};

fn setup() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let e = errare::Errare::init(errare::Config::default()).unwrap();
        errare::Errare::set_global(e).unwrap();
    });
}

// ── #[ctor(.field = *.key)] ───────────────────────────────────────────────────

#[derive(Debug, Error)]
#[ctor(.op = *.operation)]
pub struct CtorNamed {
    pub msg: String,
    pub op: String,
}

#[test]
fn ctor_context_ref_named() {
    setup();
    let e = errare::Errare::get_global().unwrap();
    let err = e
        .with_context(
            [(
                "operation",
                Box::new("upload".to_string()) as errare::ContextValue,
            )],
            || CtorNamed::with_defaults("failed"),
        )
        .unwrap();
    assert_eq!(err.op, "upload");
    assert_eq!(err.msg, "failed");
}

#[derive(Debug, Error)]
#[ctor(.1 = *.operation)]
pub struct CtorTuple(pub String, pub String);

#[test]
fn ctor_context_ref_tuple() {
    setup();
    let e = errare::Errare::get_global().unwrap();
    let err = e
        .with_context(
            [(
                "operation",
                Box::new("export".to_string()) as errare::ContextValue,
            )],
            || CtorTuple::with_defaults("msg"),
        )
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

#[test]
fn from_context_ref_named() {
    setup();
    let e = errare::Errare::get_global().unwrap();
    let err = e
        .with_context(
            [(
                "operation",
                Box::new("download".to_string()) as errare::ContextValue,
            )],
            || FromNamed::from("disk full".to_string()),
        )
        .unwrap();
    assert_eq!(err.op, "download");
    assert_eq!(err.msg, "disk full");
}

#[derive(Debug, Error)]
pub enum FromEnum {
    #[from(.op = *.operation)]
    Request { msg: String, op: String },
}

#[test]
fn from_context_ref_enum_variant() {
    setup();
    let e = errare::Errare::get_global().unwrap();
    let err = e
        .with_context(
            [(
                "operation",
                Box::new("list".to_string()) as errare::ContextValue,
            )],
            || FromEnum::from("timeout".to_string()),
        )
        .unwrap();
    assert!(matches!(&err, FromEnum::Request { op, .. } if op == "list"));
}

// ── #[from(@Type, .field = *.key)] ───────────────────────────────────────────

pub struct Src {
    pub msg: String,
}

#[derive(Debug, Error)]
#[from(@Src, .op = *.operation)]
pub struct ExplicitCtx {
    pub msg: String,
    pub op: String,
}

#[test]
fn from_explicit_context_ref() {
    setup();
    let e = errare::Errare::get_global().unwrap();
    let err = e
        .with_context(
            [(
                "operation",
                Box::new("sync".to_string()) as errare::ContextValue,
            )],
            || {
                ExplicitCtx::from(Src {
                    msg: "connection lost".to_string(),
                })
            },
        )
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

#[test]
fn from_fn_call_context_ref() {
    setup();
    let e = errare::Errare::get_global().unwrap();
    let err = e
        .with_context(
            [(
                "operation",
                Box::new("export".to_string()) as errare::ContextValue,
            )],
            || FnCallCtx::from("send failed".to_string()),
        )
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

#[test]
fn from_fn_call_context_ref_reversed() {
    setup();
    let e = errare::Errare::get_global().unwrap();
    let err = e
        .with_context(
            [(
                "operation",
                Box::new("export".to_string()) as errare::ContextValue,
            )],
            || FnCallCtx2::from("send failed".to_string()),
        )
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

#[test]
fn subset_into_context_ref() {
    setup();
    let e = errare::Errare::get_global().unwrap();
    let full = e
        .with_context(
            [(
                "operation",
                Box::new("connect".to_string()) as errare::ContextValue,
            )],
            || FullError::from(SmallError::conn("refused")),
        )
        .unwrap();
    assert!(matches!(&full, FullError::Network(op, _) if op == "connect"));
}

// ── #[subsets(Target into Variant(*.key, .field))] ───────────────────────────

#[derive(Debug, Error)]
#[subsets(Wrapper into Boxed(*.operation, .0))]
pub struct Source(pub String);

pub enum Wrapper {
    Boxed(String, String),
}

#[test]
fn subsets_into_vie_context_ref() {
    setup();
    let e = errare::Errare::get_global().unwrap();
    let w = e
        .with_context(
            [(
                "operation",
                Box::new("wrap".to_string()) as errare::ContextValue,
            )],
            || Wrapper::from(Source("data".to_string())),
        )
        .unwrap();
    assert!(matches!(&w, Wrapper::Boxed(op, _) if op == "wrap"));
}

// Test `with_context`

#[errare::test]
fn with_context() {
    errare::with_context!(foo = 42u32, bar = "hello" => {
        let e = Errare::get_global().unwrap();
        let foo: u32 = e.get_context("foo").unwrap();
        assert_eq!(foo, 42);
        let bar: &str = e.get_context("bar").unwrap();
        assert_eq!(bar, "hello");
    })
}
