//! Thin JNI exports for the Tethys engine.
//!
//! Every export runs inside `EnvUnowned::with_env(..).resolve::<ThrowTyped>()`, so
//! argument decoding and engine calls sit inside the panic catch and arrive in Java as
//! `TethysPanicException` or `TethysEngineException`. The default panic hook still prints
//! to stderr, which lands in the game log. The workspace keeps the unwinding panic
//! strategy; an abort strategy would turn a panic into a JVM crash.

mod error;

use jni::objects::JClass;
use jni::sys::{jint, jlong};
use jni::{EnvUnowned, jni_mangle};
use tethys_engine::pipeline::EngineError;

use crate::error::{BridgeError, ThrowTyped};

/// Boundary self-test: mode 0 returns 42, mode 1 panics, mode 2 returns an engine error,
/// any other mode is an argument error.
#[jni_mangle("dev.tethys.nativebridge.TethysNative")]
pub fn self_test<'local>(mut env: EnvUnowned<'local>, _class: JClass<'local>, mode: jint) -> jlong {
    env.with_env(|_env| -> Result<jlong, BridgeError> {
        match mode {
            0 => Ok(42),
            1 => panic!("tethys self-test panic"),
            2 => Err(BridgeError::Engine(EngineError::Stage {
                stage: "self_test",
                message: "injected engine error".into(),
            })),
            other => Err(BridgeError::Argument(format!(
                "unknown self-test mode {other}"
            ))),
        }
    })
    .resolve::<ThrowTyped>()
}
