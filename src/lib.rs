pub mod context;
pub mod metadata;

#[doc(inline)]
pub use errare_derive::Display;
#[doc(inline)]
pub use errare_derive::Error;
#[doc(inline)]
pub use errare_derive::From;
#[doc(inline)]
pub use errare_derive::subsets;

/// What kind of context is supported by errare.
#[derive(Copy, Clone, Eq, PartialEq, Default, Debug)]
pub enum Context {
    None,
    /// No context and ignore calls to save into context.
    Ignore,
    Global,
    #[default]
    ThreadLocal,
    #[cfg(feature = "tokio")]
    TokioTaskLocal,
}

/// Initialize errare with the given configutation.
///
/// If this function is not called, errare will use the default configuration.
pub fn init(_config: Config) -> Result<(), ErrareError> {
    Ok(())
}

#[derive(Error, Clone, Debug)]
pub enum ErrareError {}

/// Configures errare.
#[derive(Clone, Debug)]
pub struct Config {
    /// What kind of context is supported by errare.
    pub context: Context,
    /// Whether errare operates in debug more. Default follows `debug_assertions`.
    pub debug_mode: bool,
}

impl Config {
    /// Create a debug configuration.
    pub fn new() -> Self {
        let debug_mode = cfg!(debug_assertions);
        Config {
            context: Context::default(),
            debug_mode,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::new()
    }
}
