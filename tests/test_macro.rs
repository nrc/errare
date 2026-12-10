use errare::{Errare, Error};

// Verify that #[errare::test] sets up the global Errare instance.
#[errare::test]
fn test_macro_sets_global() {
    Errare::get_global().unwrap();
}

// Verify that a second test in the same binary also works (init fails after the first call, but
// get_global still returns the instance).
#[errare::test]
fn test_macro_second_test() {
    Errare::get_global().unwrap();
}

// Verify that with_context + get_context works via the global instance.
#[errare::test]
fn test_macro_with_context() {
    let result = errare::with_context!(test_key = "hello".to_string() => {
        Errare::get_global().unwrap().get_context::<String>("test_key").unwrap()
    });
    assert_eq!(result, "hello");
}

// Verify context isolation between tests (thread-local: each test thread is
// independent, so keys set in one test are not visible in another).
#[errare::test]
fn test_macro_context_isolation() {
    assert!(
        Errare::get_global()
            .unwrap()
            .get_context::<String>("test_key")
            .is_err()
    );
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
    let err = errare::with_context!(operation = "upload".to_string() => {
        TestOp::with_defaults("failed")
    });
    assert_eq!(err.op, "upload");
    assert_eq!(err.msg, "failed");
}

#[errare::test]
fn test_macro_with_debug_context() {
    let result = errare::with_debug_context!(debug_key = 1u32 => { 5 });
    assert_eq!(result, 5);
}
