// The `Context` metadata level captures context but no backtrace. In its own binary, because
// there is one `Errare` configuration per process.
#![cfg(debug_assertions)]

use errare::{Config, Errare, Error, TracingLevel};

#[derive(Debug, Error)]
pub struct LevelError(pub String);

#[test]
fn context_level_captures_context_only() {
    let er = Errare::init(Config {
        metadata_level: TracingLevel::Context,
        ..Default::default()
    })
    .unwrap();
    let err = errare::with_context!(request_id = "req-1".to_string() => {
        LevelError::new("direct")
    });
    er.with_error_metadata(&err, |m| {
        assert!(m.source_context.contains_key("request_id"));
        assert!(m.source_backtrace.is_none());
    })
    .unwrap();
}
