#[doc(inline)]
pub use errare_derive::Display;
#[doc(inline)]
pub use errare_derive::Error;

/// What kind of context is supported by errare.
#[derive(Copy, Clone, Eq, PartialEq, Default, Debug)]
pub enum Context {
    None,
    /// No context and ignore calls to save into context.
    Ignore,
    Global,
    #[default]
    ThreadLocal,
    // TODO require tokio feature
    TokioTaskLocal,
}

pub fn init(_context: Context) -> Result<(), ErrareError> {
    Ok(())
}

#[derive(Error, Clone, Debug)]
pub enum ErrareError {}
