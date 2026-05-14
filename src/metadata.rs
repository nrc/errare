#![allow(dead_code)]

use core::fmt;
use std::{
    backtrace::{Backtrace, BacktraceStatus},
    collections::HashMap,
    thread::{self, ThreadId},
};

use crate::{ContextKey, Errare};

#[derive(Debug)]
pub struct Metadata {
    pub cur_error: String,
    pub conversions: Vec<Conversion>,
    pub source_backtrace: Option<Backtrace>,
    pub source_context: HashMap<ContextKey, String>,
}

impl Metadata {
    #[track_caller]
    pub(crate) fn new(error: String, config: &crate::Config) -> Self {
        // TODO capture location in case missing backtrace, factor out from conversion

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

        let source_context = if config.metadata_level.backtrace() {
            get_context()
        } else {
            HashMap::new()
        };

        Metadata {
            cur_error: error,
            conversions: Vec::new(),
            source_backtrace,
            source_context,
        }
    }

    #[track_caller]
    pub(crate) fn add_conversion(&mut self, from: String, to: String) {
        self.conversions.push(Conversion::new(from));
        self.cur_error = to;
    }

    pub(crate) fn matches(&self, other: &str) -> bool {
        self.cur_error == other
    }
}

#[derive(Debug)]
pub struct Conversion {
    pub from: String,

    pub file: &'static str,
    pub line: u32,
    pub column: u32,
    pub thread_id: ThreadId,
    #[cfg(feature = "tokio")]
    pub task_id: Option<tokio::task::Id>,
}

impl Conversion {
    #[track_caller]
    pub(crate) fn new(from: String) -> Self {
        Conversion {
            from,
            file: file!(),
            line: line!(),
            column: column!(),
            thread_id: thread::current().id(),
            #[cfg(feature = "tokio")]
            task_id: tokio::task::try_id(),
        }
    }
}

fn get_context() -> HashMap<ContextKey, String> {
    let Ok(er) = Errare::get_global() else {
        return HashMap::new();
    };

    er.config.context.clone_debug().unwrap_or_default()
}

impl fmt::Display for Metadata {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[errare]: Error constructed\n  at: TODO\n  TODO\n")?;
        if let Some(source_backtrace) = &self.source_backtrace {
            writeln!(f, "  Backtrace to source: {source_backtrace}")?;
        }
        writeln!(f, "  Context at source: {:#?}", self.source_context)?;
        if !self.conversions.is_empty() {
            write!(f, "  Conversions:")?;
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
            "[errare]: Error conversion from `{:#?}`\n  at: {}:{} in {}\n  thread id: {:?}",
            self.from, self.line, self.column, self.file, self.thread_id
        )?;
        #[cfg(feature = "tokio")]
        if let Some(task_id) = &self.task_id {
            write!(f, "; task id: {task_id}")?;
        }
        Ok(())
    }
}
