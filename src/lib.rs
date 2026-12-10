//! # Errare - an error handling library
//!
//! TODO(docs)
#![warn(missing_docs)]

extern crate self as errare;

/// TODO(docs)
pub mod context;
mod macros;
#[cfg(debug_assertions)]
mod metadata;

use core::any::Any;
use std::sync::OnceLock;

#[doc(inline)]
pub use macros::*;
#[cfg(debug_assertions)]
use metadata::ErrorKey;
#[cfg(debug_assertions)]
#[doc(inline)]
pub use metadata::{Conversion, Metadata};

/// Dependencies used by generated code, so that users don't need to depend on them directly.
#[doc(hidden)]
pub mod __private {
    #[cfg(feature = "tracing")]
    pub use tracing;

    #[cfg(debug_assertions)]
    pub use crate::metadata::{conversion_source, record_error, track_conversion};
    #[cfg(not(debug_assertions))]
    pub use crate::no_metadata::*;

    /// [`with_context!`](crate::with_context): runs `f` with `values` in the global `Errare`'s
    /// context, or without them if there is no global.
    pub fn with_context<T>(
        values: impl IntoIterator<Item = (crate::ContextKey, crate::ContextValue)>,
        f: impl FnOnce() -> T,
    ) -> T {
        match crate::Errare::get_global() {
            Ok(er) => er.with_context(values, f),
            Err(_) => f(),
        }
    }

    /// [`with_debug_context!`](crate::with_debug_context): like `with_context`, but `values` is
    /// only called in debug mode.
    pub fn with_debug_context<V, T>(values: impl FnOnce() -> V, f: impl FnOnce() -> T) -> T
    where
        V: IntoIterator<Item = (crate::ContextKey, crate::ContextValue)>,
    {
        match crate::Errare::get_global() {
            Ok(er) if cfg!(debug_assertions) && er.config.debug_mode => {
                er.with_context(values(), f)
            }
            _ => f(),
        }
    }
}

/// Release builds of the hooks generated code calls to record metadata. They do nothing, but have
/// the same bounds as the debug versions, so that code compiles the same way in either build.
#[cfg(not(debug_assertions))]
mod no_metadata {
    use core::fmt::Debug;

    /// TODO(docs)
    pub enum ConversionSource {}

    /// TODO(docs)
    #[inline(always)]
    pub fn record_error<T: Debug>(_error: &T) {}

    /// TODO(docs)
    #[inline(always)]
    pub fn conversion_source<T: Debug>(_value: &T) -> Option<ConversionSource> {
        None
    }

    /// TODO(docs)
    #[inline(always)]
    pub fn track_conversion<T: Debug>(_from: Option<ConversionSource>, _to: &T) {}
}

/// Errare's global state. There is one per process, created by [`Errare::init`], because all
/// context storage is process-wide or thread-local.
#[derive(Debug)]
#[non_exhaustive]
pub struct Errare {
    /// TODO(docs)
    pub config: Config,
}

const METADATA_CONTEXT_KEY: &str = "";

impl Errare {
    /// Creates the global `Errare` with the given configuration; returns
    /// `Err(ErrareError::AlreadyInitialized)` if it already exists.
    ///
    /// Until it is created, generated code records no metadata or tracing, and context lookups
    /// (`*.key`) give default values.
    pub fn init(config: Config) -> Result<&'static Errare, ErrareError> {
        GLOBAL_ERRARE
            .set(Errare { config })
            .map_err(|_| ErrareError::AlreadyInitialized)?;
        Self::get_global()
    }

    /// Execute `f` with some data saved to errare's context.
    ///
    /// Context is best-effort: `f` always runs, and values which can't be saved (e.g., with
    /// `Context::None`) are skipped. Previous values are restored when `f` returns or panics;
    /// errors while restoring are ignored.
    pub fn with_context<T>(
        &self,
        values: impl IntoIterator<Item = (ContextKey, ContextValue)>,
        f: impl FnOnce() -> T,
    ) -> T {
        struct Restore<'a> {
            context: &'a Context,
            saved: Vec<(ContextKey, Option<ContextValue>)>,
        }

        impl Drop for Restore<'_> {
            fn drop(&mut self) {
                // In reverse, so that the oldest value of a repeated key wins.
                for (k, v) in self.saved.drain(..).rev() {
                    let _ = match v {
                        Some(v) => self.context.add(k, v),
                        None => self.context.remove(k),
                    };
                }
            }
        }

        let mut restore = Restore {
            context: &self.config.context,
            saved: Vec::new(),
        };
        for (k, v) in values {
            debug_assert!(!k.is_empty());
            if let Ok(old) = self.config.context.add(k, v) {
                restore.saved.push((k, old));
            }
        }

        f()
    }

    /// TODO(docs)
    pub fn get_context<T: Any + Clone>(&self, key: ContextKey) -> Result<T, ErrareError> {
        debug_assert!(!key.is_empty());

        let value = self.config.context.with(key, |value| {
            let value: &dyn Any = &**value;
            let value: &T = value.downcast_ref()?;
            Some(value.clone())
        })?;

        let Some(value) = value else {
            return Err(ErrareError::MissingContext(key));
        };

        let Some(value) = value else {
            return Err(ErrareError::CastError(key));
        };

        Ok(value)
    }

    /// Runs `f` on the debug metadata of `error`, if it is the most recent error errare has seen.
    ///
    /// Metadata is found by the error's concrete type, so pass the error itself, not a
    /// `Box<dyn Error>` or other wrapper around it.
    #[cfg(debug_assertions)]
    pub fn with_error_metadata<T>(
        &self,
        error: &impl core::error::Error,
        f: impl FnOnce(&Metadata) -> T,
    ) -> Result<T, ErrareError> {
        let error = ErrorKey::of(error);
        self.config
            .context
            .with(METADATA_CONTEXT_KEY, |v| {
                let v: &dyn Any = &**v;
                let metadata = v.downcast_ref::<Metadata>().unwrap();
                metadata.matches(error).then(|| f(metadata))
            })?
            .flatten()
            .ok_or(ErrareError::MissingMetadata)
    }

    #[cfg(debug_assertions)]
    #[track_caller]
    pub(crate) fn track_conversion<T: core::fmt::Debug>(
        &self,
        from: metadata::ConversionSource,
        to: &T,
    ) -> Result<(), ErrareError> {
        let location = core::panic::Location::caller();
        let to = ErrorKey::of(to);
        let tracked = self.config.context.with_mut(METADATA_CONTEXT_KEY, |v| {
            let v: &mut dyn Any = &mut **v;
            let metadata = v.downcast_mut::<Metadata>().unwrap();
            let matches = metadata.matches(from.key);
            if matches {
                metadata.add_conversion(from.text.clone(), to, location);
            }
            matches
        })?;
        if tracked != Some(true) {
            let mut metadata = Box::new(Metadata::new(from.key, &self.config));
            metadata.add_conversion(from.text, to, location);
            self.config.context.add(METADATA_CONTEXT_KEY, metadata)?;
        }
        Ok(())
    }

    #[cfg(debug_assertions)]
    #[track_caller]
    pub(crate) fn create_error_metadata<T: core::fmt::Debug>(
        &self,
        error: &T,
    ) -> Result<(), ErrareError> {
        self.config.context.add(
            METADATA_CONTEXT_KEY,
            Box::new(Metadata::new(ErrorKey::of(error), &self.config)),
        )?;
        Ok(())
    }

    /// The error's `Display` output, followed in debug mode by its metadata (see
    /// [`Errare::with_error_metadata`], including its caveat about wrapped errors).
    pub fn error_to_string(&self, error: &impl core::error::Error) -> String {
        let result = error.to_string();

        #[cfg(debug_assertions)]
        if let Ok(extended) =
            self.with_error_metadata(error, |metadata| format!("{result}\n\n{metadata}"))
        {
            return extended;
        }

        result
    }

    /// TODO(docs)
    pub fn get_global() -> Result<&'static Errare, ErrareError> {
        GLOBAL_ERRARE.get().ok_or(ErrareError::NotInitialized)
    }
}

static GLOBAL_ERRARE: OnceLock<Errare> = OnceLock::new();

/// What kind of context is supported by errare.
#[derive(Copy, Clone, Eq, PartialEq, Default, Debug)]
pub enum Context {
    /// TODO(docs)
    None,
    /// No context and ignore calls to save into context.
    Ignore,
    /// TODO(docs)
    Global,
    /// TODO(docs)
    #[default]
    ThreadLocal,
}

/// TODO(docs)
pub type ContextKey = &'static str;
/// TODO(docs)
pub type ContextValue = Box<dyn ContextAny>;

/// A value that can be stored in errare's context: any `Debug + Send` type, so that context can
/// be included in error metadata.
pub trait ContextAny: Any + core::fmt::Debug + Send {}

impl<T: Any + core::fmt::Debug + Send> ContextAny for T {}

// No constructors: they record metadata, which would replace the record of the user's error
// when a context lookup fails while that error is being built.
/// TODO(docs)
#[derive(Error, Clone, Debug)]
#[noctor]
pub enum ErrareError {
    /// TODO(docs)
    #[display("errare is not configured with context available")]
    NoContext,
    /// TODO(docs)
    #[display("Poisoned lock")]
    Lock,
    /// TODO(docs)
    #[display("Missing context for `{0}`")]
    MissingContext(ContextKey),
    /// TODO(docs)
    #[cfg(debug_assertions)]
    #[display("Missing metadata for error")]
    MissingMetadata,
    /// TODO(docs)
    #[display("Error downcasting context value for `{0}`")]
    CastError(ContextKey),
    /// TODO(docs)
    #[display("errare has not been initialized")]
    NotInitialized,
    /// TODO(docs)
    #[display("errare has already been initialized")]
    AlreadyInitialized,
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

    /// Whether errare operates in debug mode. Default follows `debug_assertions`.
    ///
    /// Only checked if in a debug build, i.e., debug mode can be forced off, but not on.
    pub debug_mode: bool,

    /// TODO(docs)
    #[cfg(feature = "tracing")]
    pub tracing_level: TracingLevel,

    /// TODO(docs)
    #[cfg(feature = "tracing")]
    pub tracing_mode: TracingMode,

    /// TODO(docs)
    #[cfg(debug_assertions)]
    pub metadata_level: TracingLevel,
}

impl Config {
    /// The default configuration; debug mode follows `debug_assertions`.
    pub fn new() -> Self {
        let debug_mode = cfg!(debug_assertions);
        Config {
            context: Context::default(),
            debug_mode,
            #[cfg(feature = "tracing")]
            tracing_level: TracingLevel::Minimal,
            #[cfg(feature = "tracing")]
            tracing_mode: TracingMode::default(),
            #[cfg(debug_assertions)]
            metadata_level: TracingLevel::Verbose,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::new()
    }
}

/// TODO(docs)
#[derive(Debug, Clone, Copy, Eq, PartialEq, Default)]
pub enum TracingMode {
    /// TODO(docs)
    Off,
    /// TODO(docs)
    OptIn,
    /// TODO(docs)
    #[default]
    OptOut,
    /// TODO(docs)
    Force,
}

/// TODO(docs)
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum TracingLevel {
    /// TODO(docs)
    Minimal,
    /// TODO(docs)
    Backtrace,
    /// TODO(docs)
    Context,
    /// TODO(docs)
    Verbose,
}

impl TracingLevel {
    /// TODO(docs)
    pub fn backtrace(self) -> bool {
        matches!(self, Self::Backtrace | Self::Verbose)
    }

    /// TODO(docs)
    pub fn context(self) -> bool {
        matches!(self, Self::Context | Self::Verbose)
    }
}

/// Runs `$body` with the given values in the global errare's context; see
/// [`Errare::with_context`]. Evaluates to the body's value; if there is no global, the body runs
/// without the values.
#[macro_export]
macro_rules! with_context {
    ($($key:ident = $value:expr),* => $body:block) => {
        $crate::__private::with_context(
            [$((stringify!($key), Box::new($value) as $crate::ContextValue)),*],
            || $body,
        )
    };
}

/// Like [`with_context!`], but the values are only added (and evaluated) in debug mode.
#[macro_export]
macro_rules! with_debug_context {
    ($($key:ident = $value:expr),* => $body:block) => {
        $crate::__private::with_debug_context(
            || [$((stringify!($key), Box::new($value) as $crate::ContextValue)),*],
            || $body,
        )
    };
}
