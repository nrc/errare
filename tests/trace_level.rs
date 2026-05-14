#![cfg(feature = "tracing")]
#![allow(dead_code)]

use std::sync::Once;

use errare::{Config, Context, ContextValue, Errare, Error, TracingLevel, TracingMode};
use tracing_test::traced_test;

static INIT: Once = Once::new();

fn setup() -> &'static Errare {
    INIT.call_once(|| {
        let e = Errare::init(Config {
            context: Context::ThreadLocal,
            tracing_mode: TracingMode::Force,
            tracing_level: TracingLevel::Context,
            debug_mode: false,
            #[cfg(debug_assertions)]
            metadata_level: TracingLevel::Minimal,
        })
        .unwrap();
        let _ = Errare::set_global(e);
    });
    Errare::get_global().unwrap()
}

#[derive(Debug, Error)]
#[from]
#[display("level test error")]
struct LevelError(String);

#[traced_test]
#[test]
fn context_field_appears_in_ctor_event() {
    let g = setup();
    g.with_context(
        [("my_key", Box::new("my_val".to_string()) as ContextValue)],
        || {
            let _ = LevelError::new("x");
        },
    )
    .unwrap();
    assert!(logs_contain("context"));
    assert!(logs_contain("my_key"));
}

#[traced_test]
#[test]
fn context_field_appears_in_from_event() {
    let g = setup();
    g.with_context(
        [("from_key", Box::new("from_val".to_string()) as ContextValue)],
        || {
            let _ = LevelError::from("hello".to_string());
        },
    )
    .unwrap();
    assert!(logs_contain("context"));
    assert!(logs_contain("from_key"));
}

#[traced_test]
#[test]
fn stack_trace_field_absent_with_context_level() {
    setup();
    let _ = LevelError::new("x");
    assert!(!logs_contain("backtrace"));
}
