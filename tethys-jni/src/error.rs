//! Error policy for every JNI export: Rust failures become typed Java exceptions.

use std::any::Any;
use std::fmt;
use std::path::PathBuf;

use jni::errors::ErrorPolicy;
use jni::strings::JNIString;
use jni::{Env, jni_str};
use tethys_engine::params::ParamError;
use tethys_engine::pipeline::EngineError;

/// Why a JNI export failed without panicking.
#[derive(Debug)]
pub(crate) enum BridgeError {
    /// A JNI call failed while decoding arguments or building a result.
    Jni(jni::errors::Error),
    /// The engine reported an error.
    Engine(EngineError),
    /// The Java caller passed an argument the export rejects.
    Argument(String),
    /// The Java caller passed a handle this native never issued, or one already destroyed.
    UnknownHandle(i64),
    /// A lock was poisoned by an earlier panic, so the guarded state cannot be trusted.
    Poisoned(&'static str),
    /// The saved world pins different engine settings than this `create` call resolved.
    WorldPin {
        /// The pin file the settings were compared against.
        path: PathBuf,
        /// What to do about the mismatch.
        detail: String,
    },
    /// The save was made by the per-continent Tethys: its pin is the old layout.
    OldSave {
        /// The pin file that names the old layout.
        path: PathBuf,
    },
}

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BridgeError::Jni(e) => write!(f, "jni: {e}"),
            BridgeError::Engine(e) => write!(f, "engine: {e}"),
            BridgeError::Argument(msg) => write!(f, "argument: {msg}"),
            BridgeError::UnknownHandle(id) => write!(f, "unknown engine handle {id}"),
            BridgeError::Poisoned(what) => {
                write!(f, "{what} lock poisoned by an earlier panic")
            }
            BridgeError::WorldPin { path, detail } => {
                write!(f, "world pin {}: {detail}", path.display())
            }
            BridgeError::OldSave { path } => write!(
                f,
                "old save: world pin {} was written by the per-continent Tethys; \
                 this version opens only finite worlds",
                path.display()
            ),
        }
    }
}

impl std::error::Error for BridgeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            BridgeError::Jni(e) => Some(e),
            BridgeError::Engine(_)
            | BridgeError::Argument(_)
            | BridgeError::UnknownHandle(_)
            | BridgeError::Poisoned(_)
            | BridgeError::WorldPin { .. }
            | BridgeError::OldSave { .. } => None,
        }
    }
}

impl From<jni::errors::Error> for BridgeError {
    fn from(e: jni::errors::Error) -> Self {
        BridgeError::Jni(e)
    }
}

impl From<ParamError> for BridgeError {
    fn from(e: ParamError) -> Self {
        BridgeError::Engine(EngineError::Param(e))
    }
}

impl From<EngineError> for BridgeError {
    fn from(e: EngineError) -> Self {
        BridgeError::Engine(e)
    }
}

/// Throws `TethysPanicException` for a panic, a subclass of `TethysEngineException` for a save made
/// by the per-continent version, and `TethysEngineException` for any other error, then returns the default value so the JVM sees only the pending exception.
pub(crate) struct ThrowTyped;

impl<T: Default> ErrorPolicy<T, BridgeError> for ThrowTyped {
    type Captures<'unowned_env_local: 'native_method, 'native_method> = ();

    fn on_error<'unowned_env_local: 'native_method, 'native_method>(
        env: &mut Env<'unowned_env_local>,
        _cap: &mut Self::Captures<'unowned_env_local, 'native_method>,
        err: BridgeError,
    ) -> jni::errors::Result<T> {
        if env.exception_check() {
            return Ok(T::default()); // a Java exception is already on its way to the caller
        }
        // `throw_new` reports `Err(JavaException)` once the new exception is pending; that
        // is the success case here.
        let message = JNIString::new(err.to_string());
        let _ = if matches!(err, BridgeError::OldSave { .. }) {
            env.throw_new(
                jni_str!("dev/tethys/nativebridge/TethysOldSaveException"),
                message,
            )
        } else {
            env.throw_new(
                jni_str!("dev/tethys/nativebridge/TethysEngineException"),
                message,
            )
        };
        Ok(T::default())
    }

    fn on_panic<'unowned_env_local: 'native_method, 'native_method>(
        env: &mut Env<'unowned_env_local>,
        _cap: &mut Self::Captures<'unowned_env_local, 'native_method>,
        payload: Box<dyn Any + Send + 'static>,
    ) -> jni::errors::Result<T> {
        let text = panic_text(payload);
        let _ = env.throw_new(
            jni_str!("dev/tethys/nativebridge/TethysPanicException"),
            JNIString::new(format!("rust panic: {text}")),
        );
        Ok(T::default())
    }
}

/// Extracts the message of a panic payload; dropping a foreign payload cannot unwind
/// past this function.
fn panic_text(payload: Box<dyn Any + Send + 'static>) -> String {
    let payload = match payload.downcast::<&'static str>() {
        Ok(s) => return (*s).to_owned(),
        Err(other) => other,
    };
    match payload.downcast::<String>() {
        Ok(s) => *s,
        Err(other) => {
            // A payload's destructor may itself panic; leak that second payload rather than
            // risk a third panic while dropping it.
            if let Err(drop_panic) =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(other)))
            {
                std::mem::forget(drop_panic);
            }
            "non-string panic payload".to_owned()
        }
    }
}
