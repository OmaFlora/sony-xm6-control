//! Puente JNI para Android (`dev.sonyxm6.control.Xm6Native` ↔ `Xm6BluetoothBridge`).
//!
//! Se compila cuando se activa la feature `jni` (`cargo build -p xm6-mobile --features jni`).
//! Implementa [`BluetoothTransport`] delegando en una instancia Kotlin de `Xm6BluetoothBridge`
//! retenida mediante `GlobalRef` y `JavaVM`, evitando escribir pegamento C/NDK manual.

use crate::ffi::{Xm6SessionHandle, FFI_API_VERSION};
use crate::session::MobileSession;
use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jint, jlong, jstring};
use jni::{JNIEnv, JavaVM};
use std::io;
use std::sync::Mutex;
use std::time::Duration;
use xm6_core::transport::BluetoothTransport;
use xm6_core::TransportError;

/// Transporte [`BluetoothTransport`] respaldado por un objeto Kotlin `Xm6BluetoothBridge` vía JNI.
struct JniBluetoothTransport {
    jvm: JavaVM,
    bridge: GlobalRef,
}

impl JniBluetoothTransport {
    /// Adjunta el hilo actual a la JVM Android para invocar métodos del puente Kotlin.
    fn attach(&self) -> Result<jni::AttachGuard<'_>, TransportError> {
        self.jvm.attach_current_thread().map_err(|e| {
            TransportError::ConnectionFailed(format!("failed to attach JNI thread: {e}"))
        })
    }
}

impl BluetoothTransport for JniBluetoothTransport {
    fn connect(&mut self) -> Result<(), TransportError> {
        let mut env = self.attach()?;
        let rc = env
            .call_method(self.bridge.as_obj(), "connect", "()I", &[])
            .and_then(|v| v.i())
            .map_err(|e| TransportError::ConnectionFailed(format!("JNI connect() threw: {e}")))?;
        if rc == 0 {
            Ok(())
        } else {
            Err(TransportError::ConnectionFailed(format!(
                "Android BluetoothSocket connect failed (code {rc})"
            )))
        }
    }

    fn disconnect(&mut self) -> Result<(), TransportError> {
        let mut env = self.attach()?;
        let _ = env.call_method(self.bridge.as_obj(), "disconnect", "()I", &[]);
        Ok(())
    }

    fn is_connected(&self) -> bool {
        let Ok(mut env) = self.attach() else {
            return false;
        };
        env.call_method(self.bridge.as_obj(), "isConnected", "()Z", &[])
            .and_then(|v| v.z())
            .unwrap_or(false)
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), TransportError> {
        let mut env = self.attach()?;
        let arr: JByteArray<'_> = env
            .byte_array_from_slice(data)
            .map_err(|e| TransportError::Io(io::Error::other(format!("JNI byte_array: {e}"))))?;
        let rc = env
            .call_method(
                self.bridge.as_obj(),
                "writeAll",
                "([B)I",
                &[JValue::Object(&arr)],
            )
            .and_then(|v| v.i())
            .map_err(|e| TransportError::Io(io::Error::other(format!("JNI writeAll: {e}"))))?;
        match rc {
            0 => Ok(()),
            -2 => Err(TransportError::Disconnected),
            -3 => Err(TransportError::NotConnected),
            _ => Err(TransportError::Io(io::Error::other(format!(
                "Android BluetoothSocket write failed (code {rc})"
            )))),
        }
    }

    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, TransportError> {
        let mut env = self.attach()?;
        let max_len = buf.len().min(i32::MAX as usize) as jint;
        let timeout_ms = timeout.as_millis().min(i64::MAX as u128) as jlong;

        let obj = env
            .call_method(
                self.bridge.as_obj(),
                "readTimeout",
                "(IJ)[B",
                &[JValue::Int(max_len), JValue::Long(timeout_ms)],
            )
            .and_then(|v| v.l())
            .map_err(|e| TransportError::Io(io::Error::other(format!("JNI readTimeout: {e}"))))?;

        if obj.is_null() {
            if !self.is_connected() {
                return Err(TransportError::Disconnected);
            }
            return Err(TransportError::Timeout);
        }

        let arr = JByteArray::from(obj);
        let bytes = env
            .convert_byte_array(arr)
            .map_err(|e| TransportError::Io(io::Error::other(format!("JNI convert array: {e}"))))?;
        if bytes.is_empty() {
            return Err(TransportError::Timeout);
        }
        let n = bytes.len().min(buf.len());
        buf[..n].copy_from_slice(&bytes[..n]);
        Ok(n)
    }
}

/// Devuelve la versión congelada del contrato FFI/JNI (`1`) a Kotlin.
#[no_mangle]
pub extern "system" fn Java_dev_sonyxm6_control_Xm6Native_nativeFfiVersion(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jint {
    FFI_API_VERSION as jint
}

/// Crea una sesión simulada (`MockTransport`) y devuelve su puntero opaco como `jlong`.
#[no_mangle]
pub extern "system" fn Java_dev_sonyxm6_control_Xm6Native_nativeCreateMockSession(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jlong {
    let handle = Box::new(Xm6SessionHandle {
        inner: Mutex::new(MobileSession::new_mock()),
    });
    Box::into_raw(handle) as jlong
}

/// Crea una sesión nativa Android vinculada a una instancia Kotlin de `Xm6BluetoothBridge`.
#[no_mangle]
pub extern "system" fn Java_dev_sonyxm6_control_Xm6Native_nativeCreateAndroidSession(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    bridge: JObject<'_>,
    target_label: JString<'_>,
) -> jlong {
    let Ok(jvm) = env.get_java_vm() else {
        return 0;
    };
    let Ok(global_bridge) = env.new_global_ref(bridge) else {
        return 0;
    };
    let label = env
        .get_string(&target_label)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "WH-1000XM6 (Android)".to_string());

    let transport = JniBluetoothTransport {
        jvm,
        bridge: global_bridge,
    };
    let handle = Box::new(Xm6SessionHandle {
        inner: Mutex::new(MobileSession::with_transport(Box::new(transport), label)),
    });
    Box::into_raw(handle) as jlong
}

/// Ejecuta un JSON `IpcRequest` en la sesión identificada por `handle_ptr` y devuelve el JSON `IpcResponse`.
#[no_mangle]
pub extern "system" fn Java_dev_sonyxm6_control_Xm6Native_nativeExecuteJson(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle_ptr: jlong,
    request_json: JString<'_>,
) -> jstring {
    let response_str = if handle_ptr == 0 {
        r#"{"version":1,"id":0,"status":"err","error":{"code":"invalid_parameter","message":"null session handle"}}"#
            .to_string()
    } else {
        let req = env
            .get_string(&request_json)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let handle = unsafe { &*(handle_ptr as *mut Xm6SessionHandle) };
        match handle.inner.lock() {
            Ok(mut guard) => guard.execute_json(&req),
            Err(_) => r#"{"version":1,"id":0,"status":"err","error":{"code":"daemon_stopped","message":"session mutex poisoned"}}"#
                .to_string(),
        }
    };

    env.new_string(response_str)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// Sondea un evento asíncrono del auricular durante `timeout_ms` ms; devuelve `null` si no hay eventos.
#[no_mangle]
pub extern "system" fn Java_dev_sonyxm6_control_Xm6Native_nativePollEventJson(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle_ptr: jlong,
    timeout_ms: jint,
) -> jstring {
    if handle_ptr == 0 {
        return std::ptr::null_mut();
    }
    let handle = unsafe { &*(handle_ptr as *mut Xm6SessionHandle) };
    let maybe = match handle.inner.lock() {
        Ok(mut guard) => guard.poll_event_json(timeout_ms.max(0) as u32),
        Err(_) => None,
    };
    match maybe {
        Some(json) => env
            .new_string(json)
            .map(|s| s.into_raw())
            .unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

/// Destruye la sesión nativa y libera el `GlobalRef` del puente Kotlin.
#[no_mangle]
pub extern "system" fn Java_dev_sonyxm6_control_Xm6Native_nativeDestroySession(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    handle_ptr: jlong,
) {
    if handle_ptr != 0 {
        drop(unsafe { Box::from_raw(handle_ptr as *mut Xm6SessionHandle) });
    }
}
