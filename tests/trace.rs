#![cfg(feature = "tracing")]
#![allow(dead_code)]

use std::sync::Once;

use errare::{Config, Context, Errare, Error, From, TracingLevel, TracingMode};
use tracing_test::traced_test;

static INIT: Once = Once::new();

fn setup() {
    INIT.call_once(|| {
        let e = Errare::init(Config {
            context: Context::ThreadLocal,
            tracing_mode: TracingMode::Force,
            tracing_level: TracingLevel::Minimal,
            debug_mode: false,
            #[cfg(debug_assertions)]
            metadata_level: TracingLevel::Verbose,
        })
        .unwrap();
        let _ = Errare::set_global(e);
    });
}

#[derive(Debug, Error)]
#[from]
#[display("plain error")]
struct PlainError(String);

#[derive(Debug, Error)]
#[trace(never)]
#[from]
#[display("never error")]
struct NeverError(String);

#[derive(Debug, Error)]
#[trace(no-from)]
#[from]
#[display("no-from error")]
struct NoFromError(String);

#[derive(Debug, Error)]
#[trace(on-drop)]
#[display("drop error")]
struct DropError(String);

#[derive(Debug, Error)]
enum EnumError {
    #[trace(yes)]
    A(String),
    B(String),
    #[trace(on-drop)]
    C(String),
}

#[traced_test]
#[test]
fn force_mode_traces_plain_ctor() {
    setup();
    let _ = PlainError::new("x");
    assert!(logs_contain("errare: creating error"));
}

#[traced_test]
#[test]
fn never_suppresses_ctor_even_in_force_mode() {
    setup();
    let _ = NeverError::new("x");
    assert!(!logs_contain("errare: creating error"));
}

#[traced_test]
#[test]
fn force_mode_from_impl_emits_two_events() {
    setup();
    let _ = PlainError::from("hello".to_string());
    assert!(logs_contain("errare: error conversion"));
    assert!(logs_contain("errare: error conversion done"));
}

#[traced_test]
#[test]
fn from_event_includes_input_debug() {
    setup();
    let _ = PlainError::from("hello_world_unique".to_string());
    assert!(logs_contain("hello_world_unique"));
}

#[traced_test]
#[test]
fn no_from_suppresses_from_events() {
    setup();
    let _ = NoFromError::from("x".to_string());
    assert!(!logs_contain("errare: error conversion"));
    assert!(!logs_contain("errare: error conversion done"));
}

#[traced_test]
#[test]
fn no_from_does_not_suppress_ctor_events() {
    setup();
    let _ = NoFromError::new("x");
    assert!(logs_contain("errare: creating error"));
}

#[traced_test]
#[test]
fn on_drop_emits_event() {
    setup();
    {
        let _ = DropError::new("x");
    }
    assert!(logs_contain("errare: destroying error"));
}

#[traced_test]
#[test]
fn on_drop_enum_traces_annotated_variant() {
    setup();
    {
        let _ = EnumError::c("x");
    }
    assert!(logs_contain("errare: destroying error"));
}

#[traced_test]
#[test]
fn on_drop_enum_no_trace_for_unannotated_variant() {
    setup();
    {
        let _ = EnumError::a("x");
    }
    assert!(!logs_contain("errare: destroying error"));
}

#[derive(Debug, From)]
#[from]
#[trace(yes)]
struct DerivedFromType(String);

#[derive(Debug, From)]
#[from]
#[trace(on-drop)]
struct OnDropFromType(String);

#[derive(Debug, From)]
#[from]
#[trace(no-from)]
struct NoFromDerived(String);

#[traced_test]
#[test]
fn derive_from_emits_from_events() {
    setup();
    let _ = DerivedFromType::from("hello".to_string());
    assert!(logs_contain("errare: error conversion"));
    assert!(logs_contain("errare: error conversion done"));
}

#[traced_test]
#[test]
fn derive_from_no_from_suppresses_events() {
    setup();
    let _ = NoFromDerived::from("x".to_string());
    assert!(!logs_contain("errare: error conversion"));
}

#[traced_test]
#[test]
fn on_drop_from_still_traces_from() {
    setup();
    let _ = OnDropFromType::from("x".to_string());
    assert!(logs_contain("errare: error conversion"));
}

#[traced_test]
#[test]
fn never_from_also_suppressed() {
    setup();
    let _ = NeverError::from("x".to_string());
    assert!(!logs_contain("errare: error conversion"));
}
