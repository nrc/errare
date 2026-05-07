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
- `display` attributes and `derive(Display)`: for deriving `Display`.
- Generates constructor functions (opt-out with `#[noctor]`).
- Generate `From` impls using `#[from]`. Sophisticated ways to inter-convert error types.
- 'Subtyping' of enums using a `#[subsets(...)]` attribute

## Guidelines for error type design

Errare is a library with some opinions on what errors should look like. It works best if you follow
these guidelines, but shouldn't force you into following them.

For more general advice on error handling see TODO.

- Design errors for handling, not debugging, logging, or reporting.
  - Prefer to log events (such as creating an error or adapting an error), rather than logging the
    actual error object. The downside of this is that if an error is caught and handled, there are
    still error logs.
  - Think about how an error can be handled and group kinds of error following that. E.g., if an
    error can sometimes be handled by retrying with the same inputs and sometimes will need different
    inputs, then these should be two variants of the error (or perhaps more if errors requiring
    changed inputs can be grouped together in a useful way).
  - Only include data useful for handling or reporting. Don't include info for debugging or logging.
    Don't include data 'just in case'.
- Use concrete types rather than `dyn Error`.
- Errors should be structured types just like other data.
  - Avoid string-ifying errors or even having strings within errors (unless that is the info provided
    by a third party).
  - Make impossible states unrepresentable, e.g., a function shouldn't return an error enum with
    variants which can't be created.
- Keep code as focussed on the happy path as possible. Avoid `map_error`, `with_context`, or other
  functions that mix the error path with the happy path.
  - Make use of `Into` for implicit conversion with `?`.
- Avoid nesting errors. Prefer to copy relevant variants or fields into an error rather than nest
  another error. I.e., prefer subsets to hierarchies
  - Errors should never need normalizing. There should only ever be one way to represent an error.

TODO:

- A 'module' is usually somewhere between a crate and a mod, might not correlate exactly with APIs (probably should be a crate, but crates get too big)
- Each module should have an errors module with public and private errors. No other errors. No fancy privacy other than the module.
  - Likely to have many private errors and few (usually one) public error. But reflect reality.
  - lib.rs should re-export public errors
  - errors.rs should re-export (pub(crate)) any foreign errors for the module
- Public errors are part of the API (of the module) should be considered for back compat, etc., should only provide info which is otherwise available via the API
- Errors can be enums or structs (one option or many), common to have struct and variant. Fine to use `kind` enum in a struct idiom. Liberally use 'intersection type' enums and `Into` to convert between subsets of errors.
- Use Into to convert private to public errors. This should only happen at API boundaries (i.e., pub functions should be the only ones returning public errors).
  - Functions which are used internally and publicly will often need wrappers with error conversion to do this.
- Private errors should have the info needed to recover locally or create public errors. Public errors should only have the info necessary for external recovery/reporting.
- Public errors should never nest. Internal errors might sometimes nest, but prefer not too. Always avoid avoid cycles.
  - Ok to nest foreign errors in private errors if necessary, but never in public errors
  - Never more than one nesting - errors must be in normal form (i.e., only one way an error value in an error)


## Features TODO

- share decls of variants for enum subsetting
- tracing integration - in ctor and from impls
  - opt-out by making error recoverable? Can we then store the info for logging somewhere?
  - pluggable logging integration
- somehow store the backtrace and/or conversion stack in the error, other metadata
  - backtrace/provide and source in Error trait
- context for creating errors/logging
  - thread-local, task-local, or global (or None), via feature
- debug mode
- minimise dependencies
- error handling which supports i18n and a10y, as well as multiple renderers (e.g., html, string, console with colour, etc.)
  - maybe in a separate crate

## About the name

Errāre is Latin for 'to wander', and is the etymological root for the word 'error' (according to the Oxford English Dictionary, via Wikipedia).
