use core::cell::RefCell;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

use crate::{Context, ContextKey, ContextValue, ErrareError};

type ContextMap = HashMap<ContextKey, ContextValue>;

impl Context {
    /// Runs `f` on this kind of context's storage; `Ok(None)` if context is ignored.
    fn with_map<T>(&self, f: impl FnOnce(&mut ContextMap) -> T) -> Result<Option<T>, ErrareError> {
        match self {
            Context::None => Err(ErrareError::NoContext),
            Context::Ignore => Ok(None),
            Context::Global => Ok(Some(f(&mut *GLOBAL_CONTEXT.lock()?))),
            Context::ThreadLocal => Ok(Some(THREAD_LOCAL_CONTEXT.with_borrow_mut(f))),
        }
    }

    pub(crate) fn add(
        &self,
        key: ContextKey,
        value: ContextValue,
    ) -> Result<Option<ContextValue>, ErrareError> {
        Ok(self.with_map(|m| m.insert(key, value))?.flatten())
    }

    pub(crate) fn remove(&self, key: ContextKey) -> Result<Option<ContextValue>, ErrareError> {
        Ok(self.with_map(|m| m.remove(key))?.flatten())
    }

    pub(crate) fn with<T>(
        &self,
        key: ContextKey,
        f: impl FnOnce(&ContextValue) -> T,
    ) -> Result<Option<T>, ErrareError> {
        Ok(self.with_map(|m| m.get(key).map(f))?.flatten())
    }

    #[cfg(debug_assertions)]
    pub(crate) fn with_mut<T>(
        &self,
        key: ContextKey,
        f: impl FnOnce(&mut ContextValue) -> T,
    ) -> Result<Option<T>, ErrareError> {
        Ok(self.with_map(|m| m.get_mut(key).map(f))?.flatten())
    }

    /// The `Debug` output of every context value, excluding errare's own metadata.
    pub fn clone_debug(&self) -> Option<HashMap<ContextKey, String>> {
        self.with_map(|m| {
            m.iter()
                .filter(|(k, _)| !k.is_empty())
                .map(|(k, v)| (*k, format!("{v:#?}")))
                .collect()
        })
        .ok()
        .map(Option::unwrap_or_default)
    }
}

static GLOBAL_CONTEXT: LazyLock<Mutex<ContextMap>> = LazyLock::new(Default::default);

thread_local! {
    static THREAD_LOCAL_CONTEXT: RefCell<ContextMap> = RefCell::default();
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{Config, Errare};

    #[test]
    fn test_context_none() {
        let e = Errare {
            config: Config {
                context: Context::None,
                debug_mode: false,
                ..Config::default()
            },
        };

        assert!(matches!(
            e.get_context::<&'static str>("foo"),
            Err(ErrareError::NoContext)
        ));
    }

    #[test]
    fn test_context_ignore() {
        let e = Errare {
            config: Config {
                context: Context::Ignore,
                debug_mode: false,
                ..Config::default()
            },
        };

        assert!(matches!(
            e.get_context::<&'static str>("foo"),
            Err(ErrareError::MissingContext(_))
        ));
    }

    #[test]
    fn test_context_none_still_runs_body() {
        let e = Errare {
            config: Config {
                context: Context::None,
                ..Config::default()
            },
        };

        assert_eq!(
            e.with_context([("foo", Box::new(1u32) as ContextValue)], || 5),
            5
        );
    }

    #[test]
    fn test_with_context_macro_without_global() {
        assert_eq!(crate::with_context!(foo = 1u32 => { 5 }), 5);
        assert_eq!(crate::with_debug_context!(foo = 1u32 => { 6 }), 6);
    }

    #[test]
    fn test_thread_local_context() {
        let e = Errare {
            config: Config {
                context: Context::ThreadLocal,
                debug_mode: false,
                ..Config::default()
            },
        };

        e.with_context(Some(("tl_foo", Box::new("world") as ContextValue)), || {
            let world: &'static str = e.get_context("tl_foo").unwrap();
            assert_eq!(world, "world");
            e.get_context::<&'static str>("tl_bar").unwrap_err();
        });

        e.get_context::<&'static str>("tl_foo").unwrap_err();
    }

    #[test]
    fn test_context_restored_with_repeated_keys_and_panics() {
        let e = Errare {
            config: Config {
                context: Context::ThreadLocal,
                ..Config::default()
            },
        };

        let repeated = [
            ("rp_foo", Box::new(1u32) as ContextValue),
            ("rp_foo", Box::new(2u32) as ContextValue),
        ];
        e.with_context(repeated, || {
            assert_eq!(e.get_context::<u32>("rp_foo").unwrap(), 2);
        });
        e.get_context::<u32>("rp_foo").unwrap_err();

        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            e.with_context([("rp_bar", Box::new(1u32) as ContextValue)], || panic!())
        }))
        .unwrap_err();
        e.get_context::<u32>("rp_bar").unwrap_err();
    }

    #[test]
    fn test_global_context() {
        let e = Errare {
            config: Config {
                context: Context::Global,
                debug_mode: false,
                ..Config::default()
            },
        };

        e.with_context([("foo", Box::new("hello") as ContextValue)], || {
            let hello: &'static str = e.get_context("foo").unwrap();
            assert_eq!(hello, "hello");
            e.get_context::<&'static str>("bar").unwrap_err();
        });

        e.get_context::<&'static str>("foo").unwrap_err();
    }
}
