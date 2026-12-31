//! Puente Bluetooth RFCOMM nativo para Android dentro de Tauri v2 (`libxm6_app_lib.so`).
//!
//! Conecta `AppBackend` (Rust) con el adaptador `BluetoothSocket` de Android (Kotlin) mediante JNI:
//! - `MainActivity.onCreate` registra el `Context` y `filesDir` antes de iniciar Tauri.
//! - [`discover_android_devices`] consulta dispositivos emparejados y detecta Sony MDR v2.
//! - [`open_android_transport`] abre un [`Xm6BluetoothBridge`] Kotlin envuelto como [`BluetoothTransport`].

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jint, jlong};
use jni::{JNIEnv, JavaVM};
use std::io;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;
use xm6_core::transport::{BluetoothDeviceInfo, BluetoothTransport};
use xm6_core::{ProfileStore, TransportError};

struct AndroidRuntime {
    jvm: JavaVM,
    helper: GlobalRef,
    files_dir: PathBuf,
}

static ANDROID_RUNTIME: OnceLock<AndroidRuntime> = OnceLock::new();

/// Registrado desde `MainActivity.onCreate` (Kotlin) antes de `super.onCreate()` para disponibilizar
/// el `Context` de Android y el directorio interno `filesDir` al backend Rust de Tauri.
#[no_mangle]
pub extern "system" fn Java_dev_sonyxm6_control_Xm6AndroidPlugin_nativeRegister(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    helper: JObject<'_>,
    files_dir: JString<'_>,
) {
    let Ok(jvm) = env.get_java_vm() else {
        return;
    };
    let Ok(global_helper) = env.new_global_ref(helper) else {
        return;
    };
    let dir_str = env
        .get_string(&files_dir)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let files_path = if dir_str.is_empty() {
        ProfileStore::default_dir()
    } else {
        PathBuf::from(dir_str).join("sony-xm6-control").join("profiles")
    };

    let _ = ANDROID_RUNTIME.set(AndroidRuntime {
        jvm,
        helper: global_helper,
        files_dir: files_path,
    });
}

/// Devuelve el directorio grabable de perfiles/logs dentro de `Context.filesDir` en Android.
pub fn app_profiles_dir() -> PathBuf {
    ANDROID_RUNTIME
        .get()
        .map(|rt| rt.files_dir.clone())
        .unwrap_or_else(ProfileStore::default_dir)
}

/// Lista los dispositivos Bluetooth emparejados en Android vía `Xm6AndroidPlugin.discoverPairedDevicesJson`.
pub fn discover_android_devices() -> Result<Vec<BluetoothDeviceInfo>, String> {
    let rt = ANDROID_RUNTIME.get().ok_or_else(|| {
        "puente Bluetooth Android no inicializado (reinicia la aplicación)".to_string()
    })?;
    let mut env = rt
        .jvm
        .attach_current_thread()
        .map_err(|e| format!("error adjuntando hilo JNI: {e}"))?;

    let obj = env
        .call_method(
            rt.helper.as_obj(),
            "discoverPairedDevicesJson",
            "()Ljava/lang/String;",
            &[],
        )
        .and_then(|v| v.l())
        .map_err(|e| format!("error consultando dispositivos Bluetooth en Android: {e}"))?;

    if obj.is_null() {
        return Err(
            "permiso Bluetooth denegado en Android; concede 'Dispositivos cercanos' y reintenta"
                .to_string(),
        );
    }

    let jstr = JString::from(obj);
    let json = env
        .get_string(&jstr)
        .map_err(|e| format!("error leyendo JSON de dispositivos Android: {e}"))?
        .to_string_lossy()
        .into_owned();

    if let Some(err_msg) = json.strip_prefix("ERR:") {
        return Err(err_msg.trim().to_string());
    }

    serde_json::from_str::<Vec<BluetoothDeviceInfo>>(&json)
        .map_err(|e| format!("respuesta Bluetooth inválida desde Android: {e}"))
}

/// Abre un transporte RFCOMM nativo de Android (`Xm6BluetoothBridge`) hacia la MAC indicada.
pub fn open_android_transport(address: &str) -> Result<Box<dyn BluetoothTransport>, String> {
    let rt = ANDROID_RUNTIME.get().ok_or_else(|| {
        "puente Bluetooth Android no inicializado (reinicia la aplicación)".to_string()
    })?;
    let mut env = rt
        .jvm
        .attach_current_thread()
        .map_err(|e| format!("error adjuntando hilo JNI: {e}"))?;

    let mac_jstr = env
        .new_string(address)
        .map_err(|e| format!("error creando cadena MAC JNI: {e}"))?;
    let bridge_obj = env
        .call_method(
            rt.helper.as_obj(),
            "createBridge",
            "(Ljava/lang/String;)Ldev/sonyxm6/control/Xm6BluetoothBridge;",
            &[JValue::Object(&mac_jstr)],
        )
        .and_then(|v| v.l())
        .map_err(|e| format!("error creando puente RFCOMM Android: {e}"))?;

    if bridge_obj.is_null() {
        return Err("no se pudo crear el puente Bluetooth Android".to_string());
    }

    let global_bridge = env
        .new_global_ref(bridge_obj)
        .map_err(|e| format!("error reteniendo GlobalRef del puente Android: {e}"))?;

    let jvm = env
        .get_java_vm()
        .map_err(|e| format!("error obteniendo JavaVM: {e}"))?;

    Ok(Box::new(AndroidJniTransport {
        jvm,
        bridge: global_bridge,
    }))
}

struct AndroidJniTransport {
    jvm: JavaVM,
    bridge: GlobalRef,
}

impl AndroidJniTransport {
    fn attach(&self) -> Result<jni::AttachGuard<'_>, TransportError> {
        self.jvm.attach_current_thread().map_err(|e| {
            TransportError::ConnectionFailed(format!("failed to attach JNI thread: {e}"))
        })
    }
}

impl BluetoothTransport for AndroidJniTransport {
    fn connect(&mut self) -> Result<(), TransportError> {
        let mut env = self.attach()?;
        let rc = env
            .call_method(self.bridge.as_obj(), "connect", "()I", &[])
            .and_then(|v| v.i())
            .map_err(|e| TransportError::ConnectionFailed(format!("JNI connect() threw: {e}")))?;
        match rc {
            0 => Ok(()),
            -4 => Err(TransportError::ConnectionFailed(
                "permiso Bluetooth no concedido en Android (activa 'Dispositivos cercanos')".into(),
            )),
            _ => Err(TransportError::ConnectionFailed(format!(
                "fallo al conectar socket RFCOMM Android (código {rc})"
            ))),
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
