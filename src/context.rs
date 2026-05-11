use core::{cell::RefCell, fmt::Write};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

use crate::{Context, ContextKey, ContextValue, ErrareError};

impl Context {
    pub(crate) fn add(
        &self,
        key: ContextKey,
        value: ContextValue,
    ) -> Result<Option<ContextValue>, ErrareError> {
        match self {
            Context::None => Err(ErrareError::NoContext),
            Context::Ignore => Ok(None),
            Context::Global => {
                let mut ctxt = GLOBAL_CONTEXT.lock()?;
                Ok(ctxt.insert(key, value))
            }
            Context::ThreadLocal => {
                Ok(THREAD_LOCAL_CONTEXT.with(|ctxt| ctxt.borrow_mut().insert(key, value)))
            }
            #[cfg(feature = "tokio")]
            Context::TokioTaskLocal => {
                Ok(TASK_LOCAL_CONTEXT.with(|cell| cell.borrow_mut().insert(key, value)))
            }
        }
    }

    pub(crate) fn remove(&self, key: ContextKey) -> Result<Option<ContextValue>, ErrareError> {
        match self {
            Context::None => Err(ErrareError::NoContext),
            Context::Ignore => Ok(None),
            Context::Global => {
                let mut ctxt = GLOBAL_CONTEXT.lock()?;
                Ok(ctxt.remove(key))
            }
            Context::ThreadLocal => {
                Ok(THREAD_LOCAL_CONTEXT.with(|ctxt| ctxt.borrow_mut().remove(key)))
            }
            #[cfg(feature = "tokio")]
            Context::TokioTaskLocal => {
                Ok(TASK_LOCAL_CONTEXT.with(|cell| cell.borrow_mut().remove(key)))
            }
        }
    }

    pub(crate) fn with<T>(
        &self,
        key: ContextKey,
        f: impl FnOnce(&ContextValue) -> T,
    ) -> Result<Option<T>, ErrareError> {
        match self {
            Context::None => Err(ErrareError::NoContext),
            Context::Ignore => Ok(None),
            Context::Global => {
                let ctxt = GLOBAL_CONTEXT.lock()?;
                let Some(value) = ctxt.get(key) else {
                    return Ok(None);
                };
                Ok(Some(f(value)))
            }
            Context::ThreadLocal => Ok(THREAD_LOCAL_CONTEXT.with(|ctxt| {
                let ctxt = ctxt.borrow();
                ctxt.get(key).map(f)
            })),
            #[cfg(feature = "tokio")]
            Context::TokioTaskLocal => Ok(TASK_LOCAL_CONTEXT.with(|cell| {
                let cell = cell.borrow();
                cell.get(key).map(f)
            })),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn with_mut<T>(
        &self,
        key: ContextKey,
        f: impl FnOnce(&mut ContextValue) -> T,
    ) -> Result<Option<T>, ErrareError> {
        match self {
            Context::None => Err(ErrareError::NoContext),
            Context::Ignore => Ok(None),
            Context::Global => {
                let mut ctxt = GLOBAL_CONTEXT.lock()?;
                let Some(value) = ctxt.get_mut(key) else {
                    return Ok(None);
                };
                Ok(Some(f(value)))
            }
            Context::ThreadLocal => Ok(THREAD_LOCAL_CONTEXT.with(|ctxt| {
                let mut ctxt = ctxt.borrow_mut();
                ctxt.get_mut(key).map(f)
            })),
            #[cfg(feature = "tokio")]
            Context::TokioTaskLocal => Ok(TASK_LOCAL_CONTEXT.with(|cell| {
                let mut cell = cell.borrow_mut();
                cell.get_mut(key).map(f)
            })),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn clone_debug(&self) -> Option<HashMap<ContextKey, String>> {
        fn clone_debug_inner(
            inner: &HashMap<ContextKey, ContextValue>,
        ) -> Option<HashMap<ContextKey, String>> {
            inner
                .iter()
                .map(|(k, v)| {
                    let mut buf = String::new();
                    write!(&mut buf, "{v:#?}").ok()?;
                    Some((*k, buf))
                })
                .collect()
        }

        match self {
            Context::None => None,
            Context::Ignore => Some(HashMap::new()),
            Context::Global => {
                let ctxt = GLOBAL_CONTEXT.lock().ok()?;
                clone_debug_inner(&ctxt)
            }
            Context::ThreadLocal => THREAD_LOCAL_CONTEXT.with(|cell| {
                let ctxt = cell.borrow();
                clone_debug_inner(&ctxt)
            }),
            #[cfg(feature = "tokio")]
            Context::TokioTaskLocal => TASK_LOCAL_CONTEXT.with(|cell| {
                let ctxt = cell.borrow();
                clone_debug_inner(&ctxt)
            }),
        }
    }
}

static GLOBAL_CONTEXT: LazyLock<Mutex<HashMap<ContextKey, ContextValue>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

thread_local! {
    static THREAD_LOCAL_CONTEXT: RefCell<HashMap<ContextKey, ContextValue>> = RefCell::new(HashMap::new());
}

#[cfg(feature = "tokio")]
tokio::task_local! {
    pub(crate) static TASK_LOCAL_CONTEXT: RefCell<HashMap<ContextKey, ContextValue>>;
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{Config, Errare};

    #[test]
    fn test_context_none() {
        let e = Errare::init(Config {
            context: Context::None,
            debug_mode: false,
            ..Config::default()
        })
        .unwrap();

        assert!(matches!(
            e.get_context::<&'static str>("foo"),
            Err(ErrareError::NoContext)
        ));
    }

    #[test]
    fn test_context_ignore() {
        let e = Errare::init(Config {
            context: Context::Ignore,
            debug_mode: false,
            ..Config::default()
        })
        .unwrap();

        assert!(matches!(
            e.get_context::<&'static str>("foo"),
            Err(ErrareError::MissingContext(_))
        ));
    }

    #[test]
    fn test_thread_local_context() {
        let e = Errare::init(Config {
            context: Context::ThreadLocal,
            debug_mode: false,
            ..Config::default()
        })
        .unwrap();

        e.with_context(Some(("tl_foo", Box::new("world") as ContextValue)), || {
            let world: &'static str = e.get_context("tl_foo").unwrap();
            assert_eq!(world, "world");
            e.get_context::<&'static str>("tl_bar").unwrap_err();
        })
        .unwrap();

        e.get_context::<&'static str>("tl_foo").unwrap_err();
    }

    #[cfg(feature = "tokio")]
    #[tokio::test]
    async fn test_tokio_task_local_context() {
        Errare::run_sync(
            Config {
                context: Context::TokioTaskLocal,
                debug_mode: false,
                ..Config::default()
            },
            |e| {
                e.with_context([("ttl_foo", Box::new("tokio") as ContextValue)], || {
                    let v: &'static str = e.get_context("ttl_foo").unwrap();
                    assert_eq!(v, "tokio");
                    e.get_context::<&'static str>("ttl_bar").unwrap_err();
                })
                .unwrap();
                e.get_context::<&'static str>("ttl_foo").unwrap_err();
            },
        )
        .unwrap();
    }

    #[test]
    fn test_global_context() {
        let e = Errare::init(Config {
            context: Context::Global,
            debug_mode: false,
            ..Config::default()
        })
        .unwrap();

        e.with_context([("foo", Box::new("hello") as ContextValue)], || {
            let hello: &'static str = e.get_context("foo").unwrap();
            assert_eq!(hello, "hello");
            e.get_context::<&'static str>("bar").unwrap_err();
        })
        .unwrap();

        e.get_context::<&'static str>("foo").unwrap_err();
    }
}
