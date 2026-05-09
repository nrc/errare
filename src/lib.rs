//! # Errare - an error handling library
//!
//! TODO docs

pub mod context;
mod macros;
pub mod metadata;

use std::{any::Any, sync::OnceLock};

#[doc(inline)]
pub use macros::*;

#[derive(Debug)]
pub struct Errare {
    pub config: Config,
}

impl Errare {
    /// Initialize errare with the given configutation.
    ///
    /// If this function is not called, errare will use the default configuration.
    pub fn init(config: Config) -> Result<Self, ErrareError> {
        Ok(Errare { config })
    }

    #[cfg(feature = "tokio")]
    pub fn run_sync<T>(config: Config, f: impl FnOnce(Errare) -> T) -> Result<T, ErrareError> {
        let e = Errare {
            config: Config {
                context: Context::TokioTaskLocal,
                ..config
            },
        };
        Ok(context::TASK_LOCAL_CONTEXT.sync_scope(
            std::cell::RefCell::new(std::collections::HashMap::new()),
            move || f(e),
        ))
    }

    #[cfg(feature = "tokio")]
    pub async fn run<T>(
        config: Config,
        f: impl AsyncFnOnce(Errare) -> T,
    ) -> Result<T, ErrareError> {
        let e = Errare {
            config: Config {
                context: Context::TokioTaskLocal,
                ..config
            },
        };
        Ok(context::TASK_LOCAL_CONTEXT
            .scope(
                std::cell::RefCell::new(std::collections::HashMap::new()),
                async move { f(e).await },
            )
            .await)
    }

    /// Execute `f` with some data saved to errare's context.
    pub fn with_context<T>(
        &self,
        values: impl IntoIterator<Item = (ContextKey, ContextValue)>,
        f: impl FnOnce() -> T,
    ) -> Result<T, ErrareError> {
        // add context
        let to_restore: Result<Vec<(ContextKey, Option<ContextValue>)>, _> = values
            .into_iter()
            .map(|(k, v)| self.config.context.add(k, v).map(|v| (k, v)))
            .collect();
        let to_restore = to_restore?;

        let result = f();

        // remove and restore context
        to_restore.into_iter().try_for_each(|(k, v)| {
            match v {
                Some(v) => self.config.context.add(k, v),
                None => self.config.context.remove(k),
            }
            .map(|_| ())
        })?;

        Ok(result)
    }

    pub fn get_context<T: Any + Clone + Send>(&self, key: ContextKey) -> Result<T, ErrareError> {
        let value = self.config.context.with(key, |value| {
            let value: &T = value.downcast_ref()?;
            Some(value.clone())
        })?;

        let Some(value) = value else {
            return Err(ErrareError::missing_context(key));
        };

        let Some(value) = value else {
            return Err(ErrareError::cast_error(key));
        };

        Ok(value)
    }

    pub fn set_global(e: Errare) -> Result<(), ErrareError> {
        GLOBAL_ERRARE.set(e).map_err(|_| ErrareError::Global)
    }

    pub fn get_global() -> Result<&'static Errare, ErrareError> {
        GLOBAL_ERRARE.get().ok_or(ErrareError::Global)
    }
}

static GLOBAL_ERRARE: OnceLock<Errare> = OnceLock::new();

/// What kind of context is supported by errare.
#[derive(Copy, Clone, Eq, PartialEq, Default, Debug)]
pub enum Context {
    None,
    /// No context and ignore calls to save into context.
    Ignore,
    Global,
    #[cfg_attr(not(feature = "tokio"), default)]
    ThreadLocal,
    #[cfg(feature = "tokio")]
    #[default]
    TokioTaskLocal,
}

pub type ContextKey = &'static str;
pub type ContextValue = Box<dyn Any + Send>;

#[derive(Error, Clone, Debug)]
pub enum ErrareError {
    #[display("errare is not configured with context available")]
    NoContext,
    #[display("Poisoned lock")]
    Lock,
    #[display("Missing context for `{0}`")]
    MissingContext(ContextKey),
    #[display("Error downcasting context value for `{0}`")]
    CastError(ContextKey),
    #[display("Could not get or set a global or thread-local")]
    Global,
}

impl<T> From<std::sync::PoisonError<T>> for ErrareError {
    fn from(_: std::sync::PoisonError<T>) -> Self {
        ErrareError::Lock
    }
}

/// Configures errare.
#[derive(Clone, Debug)]
pub struct Config {
    /// What kind of context is supported by errare.
    pub context: Context,
    /// Whether errare operates in debug more. Default follows `debug_assertions`.
    ///
    /// Only checked if in a debug build, i.e., debug mode can be forced off, but not on.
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

#[macro_export]
macro_rules! with_context {
    ($($key:ident = $value:expr),* => $body:block) => {{
        let er = Errare::get_global().unwrap();
        er.with_context([$((stringify!($key), Box::new($value) as $crate::ContextValue)),*], || $body)
            .unwrap()
    }};
}

#[cfg(debug_assertions)]
#[macro_export]
macro_rules! with_debug_context {
    ($($key:ident = $value:expr),* => $body:block) => {{
        let er = Errare::get_global().unwrap();
        if er.config.debug_mode {
            er.with_context([$((stringify!($key), Box::new($value) as $crate::ContextValue)),*], || $body)
                .unwrap()
        }
    }};
}

#[cfg(not(debug_assertions))]
#[macro_export]
macro_rules! with_debug_context {
    ($($key:ident = $value:expr),* => $body:block) => {
        $body
    };
}
