#![cfg(feature = "tracing")]
#![allow(dead_code)]

use std::sync::Once;

use errare::{Config, Context, Errare, Error, TracingLevel, TracingMode};
use tracing_test::traced_test;

static INIT: Once = Once::new();

fn setup() {
    INIT.call_once(|| {
        let e = Errare::init(Config {
            context: Context::ThreadLocal,
            tracing_mode: TracingMode::Force,
            tracing_level: TracingLevel::Backtrace,
            debug_mode: false,
            #[cfg(debug_assertions)]
            metadata_level: TracingLevel::Minimal,
        })
        .unwrap();
        let _ = Errare::set_global(e);
    });
}

#[derive(Debug, Error)]
#[display("backtrace test error")]
struct BtError(String);

#[traced_test]
#[test]
fn backtrace_field_appears_in_ctor_event() {
    setup();
    let _ = BtError::new("x");
    // The backtrace field name appears on the same log line as the span scope marker.
    // The value may or may not be captured depending on RUST_BACKTRACE, but the field
    // itself is always present when tracing_level.backtrace() is true.
    assert!(logs_contain("backtrace"));
}

#[traced_test]
#[test]
fn no_context_with_backtrace_level() {
    setup();
    let _ = BtError::new("x");
    assert!(!logs_contain("context="));
}
