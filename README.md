# Errare

A somewhat-opinionated crate for declaring and using errors.

Example:

```rust
#[derive(errare::Error)]
pub enum FooError {
  #[display("foo happened")]
  Foo,
  #[display("bar error")]
  Bar,
}
```

## Features

- `derive(Error)`: custom derive for implementing `core::error::Error`, and related `impl`s.
- `display` attributes and `derive(Display)`: for deriving `core::fmt::Display`.
- [tracing] integration: part of the Errare philosophy is that tracing/logging and error handled are
  closely related but distinct activities. Some logging is tightly integrated with Errare error handling.

## Guidelines for error design

Errare is a library with some opinions on what errors should look like. It works best if you follow
these guidelines, but doesn't force you into following them.

For more general advice on error handling see TODO.

## Features TODO

- derive(errare::Display) for non-error types (should integrate nicely with Error display strings)
- constructors
- refinement 'subtyping' - how to declare? Generate From impls.
  - handle From for foreign error types
  - sharing declarations for sub-setting or overlapping types
- tracing integration - in ctor and from impls
  - opt-out by making error recoverable? Can we then store the info for logging somewhere?
  - pluggable logging integration
- somehow store the backtrace and/or conversion stack in the error, other metadata
  - backtrace/provide and source in Error trait
- context for creating errors/logging
  - thread-local, task-local, or global (or None), via feature
- minimise dependencies
- error handling which supports i18n and a10y, as well as multiple renderers (e.g., html, string, console with colour, etc.)
  - maybe separate crate

## About the name

Errāre is Latin for 'to wander', and is the etymological root for the word 'error' (according to the Oxford English Dictionary, via Wikipedia).
