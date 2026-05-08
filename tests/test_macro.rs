use errare::Error;

// Verify that #[errare::test] sets up the global Errare instance.
#[errare::test]
fn test_macro_sets_global() {
    errare::Errare::get_global().unwrap();
}

// Verify that a second test in the same binary also works (set_global silently
// no-ops after the first call, but get_global still returns the instance).
#[errare::test]
fn test_macro_second_test() {
    errare::Errare::get_global().unwrap();
}

// Verify that with_context + get_context works via the global instance.
#[errare::test]
fn test_macro_with_context() {
    let e = errare::Errare::get_global().unwrap();
    let result = e
        .with_context(
            [(
                "test_key",
                Box::new("hello".to_string()) as errare::ContextValue,
            )],
            || e.get_context::<String>("test_key").unwrap(),
        )
        .unwrap();
    assert_eq!(result, "hello");
}

// Verify context isolation between tests (thread-local: each test thread is
// independent, so keys set in one test are not visible in another).
#[errare::test]
fn test_macro_context_isolation() {
    let e = errare::Errare::get_global().unwrap();
    // "test_key" set in test_macro_with_context above should not leak here
    assert!(e.get_context::<String>("test_key").is_err());
}

// Verify that *.key syntax works in test context.
#[derive(Debug, Error)]
#[ctor(.op = *.operation)]
pub struct TestOp {
    pub msg: String,
    pub op: String,
}

#[errare::test]
fn test_macro_context_ref_syntax() {
    let e = errare::Errare::get_global().unwrap();
    let err = e
        .with_context(
            [(
                "operation",
                Box::new("upload".to_string()) as errare::ContextValue,
            )],
            || TestOp::with_defaults("failed"),
        )
        .unwrap();
    assert_eq!(err.op, "upload");
    assert_eq!(err.msg, "failed");
}
