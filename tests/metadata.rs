// Tests for metadata collection: that constructors record creation metadata,
// From conversions are tracked, context is captured, and error_to_string works.

#[cfg(debug_assertions)]
use errare::Errare;
use errare::Error;

// ── Test error types ─────────────────────────────────────────────────────────

#[derive(Debug, Error)]
#[display("inner: {msg}")]
#[from]
pub struct InnerError {
    pub msg: String,
}

// Middle layer — wraps InnerError via From.
#[derive(Debug, Error)]
pub enum MiddleError {
    #[from]
    #[display("middle: {0}")]
    Inner(InnerError),
    Standalone,
}

// Outermost layer — wraps MiddleError via From.
#[derive(Debug, Error)]
pub enum OuterError {
    #[from]
    #[display("outer: {0}")]
    Middle(MiddleError),
}

// ── Constructor metadata ──────────────────────────────────────────────────────

// A struct constructor stores metadata with no conversions.
#[cfg(debug_assertions)]
#[errare::test]
fn constructor_creates_metadata() {
    let err = InnerError::new("test");
    let er = Errare::get_global().unwrap();
    er.with_error_metadata(&err, |m| {
        assert_eq!(
            m.conversions.len(),
            0,
            "fresh error should have no conversions"
        );
    })
    .unwrap();
}

// An enum variant constructor (unit variant) also stores metadata.
#[cfg(debug_assertions)]
#[errare::test]
fn enum_variant_constructor_creates_metadata() {
    let err = MiddleError::standalone();
    let er = Errare::get_global().unwrap();
    er.with_error_metadata(&err, |m| {
        assert_eq!(m.conversions.len(), 0);
    })
    .unwrap();
}

// ── From conversion tracking ──────────────────────────────────────────────────

// A single From conversion records the source's debug representation.
#[cfg(debug_assertions)]
#[errare::test]
fn from_conversion_records_source() {
    let inner = InnerError::new("original");
    let middle: MiddleError = inner.into();
    let er = Errare::get_global().unwrap();
    er.with_error_metadata(&middle, |m| {
        assert_eq!(m.conversions.len(), 1);
        assert!(
            m.conversions[0].from.contains("InnerError"),
            "conversion `from` should contain the source type name: {:?}",
            m.conversions[0].from
        );
        assert!(
            m.conversions[0].from.contains("original"),
            "conversion `from` should contain the source message: {:?}",
            m.conversions[0].from
        );
    })
    .unwrap();
}

// Two chained From conversions are both recorded in order.
#[cfg(debug_assertions)]
#[errare::test]
fn chained_conversions_all_recorded() {
    let inner = InnerError::new("root cause");
    let middle: MiddleError = inner.into();
    let outer: OuterError = middle.into();
    let er = Errare::get_global().unwrap();
    er.with_error_metadata(&outer, |m| {
        assert_eq!(
            m.conversions.len(),
            2,
            "two From hops should record two conversions"
        );
        assert!(
            m.conversions[0].from.contains("InnerError"),
            "first conversion should be from InnerError"
        );
        // Rust's derived Debug for enums uses the variant name, not the enum name.
        assert!(
            m.conversions[1].from.contains("Inner"),
            "second conversion should show the MiddleError::Inner variant: {:?}",
            m.conversions[1].from
        );
    })
    .unwrap();
}

// A From conversion without a prior errare constructor still creates metadata
// (track_conversion falls back to create_error_metadata when key METADATA_CONTEXT_KEY is absent).
#[cfg(debug_assertions)]
#[errare::test]
fn from_without_prior_constructor_creates_metadata() {
    // InnerError constructed directly (bypasses errare constructor).
    let inner = InnerError {
        msg: "direct".to_string(),
    };
    // Consuming it via From should create fresh metadata.
    let middle: MiddleError = inner.into();
    let er = Errare::get_global().unwrap();
    // Metadata should exist (created by track_conversion's fallback).
    let result = er.with_error_metadata(&middle, |_| ());
    assert!(
        result.is_ok(),
        "metadata should be created by track_conversion fallback"
    );
}

// ── Context capture ───────────────────────────────────────────────────────────

// Context values present at construction are captured in source_context.
#[cfg(debug_assertions)]
#[errare::test]
fn context_captured_at_construction() {
    let err = errare::with_context!(request_id = "req-99".to_string() => {
        InnerError::new("ctx test")
    })
    .unwrap();
    let er = Errare::get_global().unwrap();
    er.with_error_metadata(&err, |m| {
        assert!(
            m.source_context.contains_key("request_id"),
            "request_id should be present in source_context"
        );
    })
    .unwrap();
}

// Context is not present in source_context when the error is created outside any scope.
#[cfg(debug_assertions)]
#[errare::test]
fn context_not_captured_outside_scope() {
    // Purposely created without any with_context! wrapper.
    let err = InnerError::new("no context");
    let er = Errare::get_global().unwrap();
    er.with_error_metadata(&err, |m| {
        assert!(
            !m.source_context.contains_key("request_id"),
            "request_id should not be in source_context when created without it"
        );
    })
    .unwrap();
}

// Context at the From conversion site is NOT captured — only the construction site.
#[cfg(debug_assertions)]
#[errare::test]
fn context_captured_at_construction_not_conversion() {
    let inner = InnerError::new("no ctx here");
    // Now add context and convert — the source_context should still be empty,
    // since it was captured when InnerError was constructed, not during From.
    let middle = errare::with_context!(convert_ctx = "late".to_string() => {
        MiddleError::from(inner)
    })
    .unwrap();
    let er = Errare::get_global().unwrap();
    er.with_error_metadata(&middle, |m| {
        assert!(
            !m.source_context.contains_key("convert_ctx"),
            "context added after construction should not appear in source_context"
        );
    })
    .unwrap();
}

// ── error_to_string ───────────────────────────────────────────────────────────

// In debug mode, error_to_string appends the errare metadata block.
#[cfg(debug_assertions)]
#[errare::test]
fn error_to_string_appends_metadata() {
    let err = InnerError::new("the message");
    let er = Errare::get_global().unwrap();
    let s = er.error_to_string(&err);
    assert!(
        s.contains("inner: the message"),
        "plain error message should be included"
    );
    assert!(
        s.contains("[errare]"),
        "metadata section should be appended"
    );
}

// error_to_string for a conversion chain appends metadata with conversion info.
#[cfg(debug_assertions)]
#[errare::test]
fn error_to_string_includes_conversion_info() {
    let inner = InnerError::new("chain msg");
    let middle: MiddleError = inner.into();
    let er = Errare::get_global().unwrap();
    let s = er.error_to_string(&middle);
    assert!(s.contains("[errare]"), "metadata section should be present");
    assert!(
        s.contains("Conversion"),
        "conversion info should appear in output"
    );
}
