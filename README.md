# Errare

NOT READY FOR USE! This is an early experiment. In particular, a lot of the code is LLM-generated and while there was a 'human in the loop' the code has not been human-reviewed to the extent that I would be comfortable advising anyone to use it. The documentation (where it's even present) is currently LLM-generated and I intend to rewrite it completely (I'd wanted to do this before making the code public, but I have a bit of a deadline).

A somewhat-opinionated crate for declaring and using errors.

Error handling often blurs together multiple tasks: error recovery, error reporting, debugging, etc.
Errare attempts to separate out these tasks somewhat to allow the errors and error handling to focus
on error recovery.

The main contributions of Errare are:

- Rich functionality for composing errors, to avoid the common default of error nesting.
- Composable abstractions: different derives facilitate, e.g., deriving `Display` without `Error`.
- Debug mode for debugging errors, so that non-debug-mode doesn't need to worry about error content
  for debugging.
- Integration with [tracing](https://docs.rs/tracing/latest/tracing/) so that errors don't need to
  contain data which would be unnecessary but for logging.
- Ability to add context to error messages and logging at convenient spots, rather than when an error
  is re-thrown.
- WIP (not in this repo): separate functionality for error reporting to avoid overloading `display`.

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
these guidelines, but shouldn't force you into following them. These are WIP and shouldn't be taken too seriously for now.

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
- Do not use `Display` to report errors to users. Prefer using an error reporting sub-system that 
  takes structured errors as input to allow for internationalisation and handline accessibility. Treat
  `Display` as a human-readable representation of an object targetting developers (for debugging or
  logging), rather than as targetting end-users.
- Errors can be enums or structs (one option or many). Fine to have struct and variant (e.g.,
  `enum Foo { Bar(Bar) }` and `struct Bar { ... }`). Fine to use `kind` enum in a struct idiom.
  Liberally use enums with different sets of variants and `Into` to convert between subsets of errors.


TODO:

- A 'module' is usually somewhere between a crate and a mod, might not correlate exactly with APIs (probably should be a crate, but crates get too big)
- Each module should have an errors module with public and private errors. No other errors. No fancy privacy other than the module.
  - Likely to have many private errors and few (usually one) public error. But reflect reality.
  - lib.rs should re-export public errors
  - errors.rs should re-export (pub(crate)) any foreign errors for the module
- Public errors are part of the API (of the module) should be considered for back compat, etc., should only provide info which is otherwise available via the API
- Use Into to convert private to public errors. This should only happen at API boundaries (i.e., pub functions should be the only ones returning public errors).
  - Functions which are used internally and publicly will often need wrappers with error conversion to do this.
- Private errors should have the info needed to recover locally or create public errors. Public errors should only have the info necessary for external recovery/reporting.
- Public errors should never nest. Internal errors might sometimes nest, but prefer not too. Always avoid avoid cycles.
  - Ok to nest foreign errors in private errors if necessary, but never in public errors
  - Never more than one nesting - errors must be in normal form (i.e., only one way an error value in an error)


## Features TODO

- map struct errors wrapping enums
  - like subset_into for structs but by default clones all the fields - what does subset_into look like? Could it have better defaults? (And change the name to map?)
- support dynamically limiting logging to certain errors or modules
- share decls of variants for enum subsetting
- no-std support
  - seems like we can't do any context or metadata stuff
  - but the basic macros should be OK?
- error handling which supports i18n and a10y, as well as multiple renderers (e.g., html, string, console with colour, etc.)
  - separate crate
- docs
- examples
- use and iterate

## About the name

Errāre is Latin for 'to wander', and is the etymological root for the word 'error' (according to the Oxford English Dictionary, via Wikipedia).
