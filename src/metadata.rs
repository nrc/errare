use core::{
    any::type_name,
    fmt::{self, Write},
    panic::Location,
};
use std::{
    backtrace::{Backtrace, BacktraceStatus},
    collections::HashMap,
    thread::{self, ThreadId},
};

use crate::{ContextKey, Errare};

/// Identifies an error by a hash of its type name and `Debug` output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ErrorKey(u64);

impl ErrorKey {
    /// Hashes `value`'s `Debug` output as it is formatted, without allocating.
    pub(crate) fn of<T: fmt::Debug + ?Sized>(value: &T) -> Self {
        let mut hasher = Fnv::new::<T>();
        let _ = write!(hasher, "{value:#?}");
        ErrorKey(hasher.0)
    }

    /// The same as `of`, for a `T` whose `Debug` output is `text`.
    fn of_text<T: ?Sized>(text: &str) -> Self {
        let mut hasher = Fnv::new::<T>();
        hasher.write(text.as_bytes());
        ErrorKey(hasher.0)
    }
}

/// FNV-1a, which gives the same hash however the input is split between writes.
struct Fnv(u64);

impl Fnv {
    fn new<T: ?Sized>() -> Self {
        let mut hasher = Fnv(0xcbf2_9ce4_8422_2325);
        hasher.write(type_name::<T>().as_bytes());
        // Not valid UTF-8, so it separates the type name from the `Debug` output.
        hasher.write(&[0xff]);
        hasher
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

impl Write for Fnv {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.write(s.as_bytes());
        Ok(())
    }
}

/// The global `Errare`, if it is in debug mode.
fn debug_global() -> Option<&'static Errare> {
    Errare::get_global().ok().filter(|er| er.config.debug_mode)
}

/// Called by generated constructors.
#[track_caller]
pub fn record_error<T: fmt::Debug>(error: &T) {
    if let Some(er) = debug_global() {
        let _ = er.create_error_metadata(error);
    }
}

/// Called by generated `From` impls before converting `value`.
pub fn conversion_source<T: fmt::Debug>(value: &T) -> Option<ConversionSource> {
    debug_global().map(|_| ConversionSource::new(value))
}

/// Called by generated `From` impls after converting to `to`.
#[track_caller]
pub fn track_conversion<T: fmt::Debug>(from: Option<ConversionSource>, to: &T) {
    if let Some(from) = from
        && let Some(er) = debug_global()
    {
        let _ = er.track_conversion(from, to);
    }
}

/// The input to a `From` conversion, captured before the conversion consumes it.
pub struct ConversionSource {
    pub(crate) text: String,
    pub(crate) key: ErrorKey,
}

impl ConversionSource {
    fn new<T: fmt::Debug>(value: &T) -> Self {
        let text = format!("{value:#?}");
        let key = ErrorKey::of_text::<T>(&text);
        ConversionSource { text, key }
    }
}

/// TODO(docs)
#[derive(Debug)]
pub struct Metadata {
    cur_error: ErrorKey,
    /// TODO(docs)
    pub location: &'static Location<'static>,
    /// TODO(docs)
    pub conversions: Vec<Conversion>,
    /// TODO(docs)
    pub source_backtrace: Option<Backtrace>,
    /// TODO(docs)
    pub source_context: HashMap<ContextKey, String>,
}

impl Metadata {
    #[track_caller]
    pub(crate) fn new(error: ErrorKey, config: &crate::Config) -> Self {
        let source_backtrace = if config.metadata_level.backtrace() {
            let source_backtrace = Backtrace::force_capture();
            if source_backtrace.status() == BacktraceStatus::Captured {
                Some(source_backtrace)
            } else {
                None
            }
        } else {
            None
        };

        let source_context = if config.metadata_level.context() {
            config.context.clone_debug().unwrap_or_default()
        } else {
            HashMap::new()
        };

        Metadata {
            cur_error: error,
            location: Location::caller(),
            conversions: Vec::new(),
            source_backtrace,
            source_context,
        }
    }

    pub(crate) fn add_conversion(
        &mut self,
        from: String,
        to: ErrorKey,
        location: &'static Location<'static>,
    ) {
        self.conversions.push(Conversion::new(from, location));
        self.cur_error = to;
    }

    pub(crate) fn matches(&self, other: ErrorKey) -> bool {
        self.cur_error == other
    }
}

/// TODO(docs)
#[derive(Debug)]
pub struct Conversion {
    /// TODO(docs)
    pub from: String,
    /// TODO(docs)
    pub location: &'static Location<'static>,
    /// TODO(docs)
    pub thread_id: ThreadId,
}

impl Conversion {
    pub(crate) fn new(from: String, location: &'static Location<'static>) -> Self {
        Conversion {
            from,
            location,
            thread_id: thread::current().id(),
        }
    }
}

impl fmt::Display for Metadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "[errare]: Error constructed\n  at: {}", self.location)?;
        if let Some(source_backtrace) = &self.source_backtrace {
            writeln!(f, "  Backtrace to source: {source_backtrace}")?;
        }
        if !self.source_context.is_empty() {
            writeln!(f, "  Context at source: {:#?}", self.source_context)?;
        }
        if !self.conversions.is_empty() {
            writeln!(f, "  Conversions:")?;
            for c in &self.conversions {
                writeln!(f, "    {c}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Conversion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[errare]: Error conversion from `{}`\n  at: {}\n  thread id: {:?}",
            self.from, self.location, self.thread_id
        )
    }
}
