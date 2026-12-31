//! Puente FFI v1 (C ABI) y Android JNI/Kotlin para Sony WH-1000XM6.
//!
//! Expone el núcleo portable `xm6-core` como librería nativa (`cdylib` / `staticlib` / `rlib`)
//! lista para Android (`aarch64-linux-android`, `armv7-linux-androideabi`), Tauri v2 Mobile,
//! Swift y C/C++, reutilizando exactamente el contrato JSON congelado IPC v1 (`IpcRequest` /
//! `IpcResponse` / `IpcEventEnvelope`).
//!
//! # Módulos
//! - [`callback_transport`]: adaptador [`CallbackTransport`] y vtable C [`Xm6TransportVTable`].
//! - [`session`]: [`MobileSession`] en memoria sin sockets ni pipes del SO.
//! - [`ffi`]: funciones `extern "C"` congeladas (`xm6_session_*`, `xm6_validate_profile_json`, `xm6_string_free`).
//! - `jni_bridge` *(feature `jni`)*: bindings JNI para el módulo Kotlin de Android en `android/`.

#![warn(missing_docs)]

/// Adaptador de transporte RFCOMM basado en punteros de función C (`Xm6TransportVTable`).
pub mod callback_transport;
/// Exportaciones ABI C (`extern "C"`) del contrato FFI v1.
pub mod ffi;
/// Sesión autocontenida en memoria que ejecuta comandos IPC v1 sobre `Xm6Client`.
pub mod session;

#[cfg(feature = "jni")]
/// Puente JNI para Android (`dev.sonyxm6.control.Xm6Native` ↔ `Xm6BluetoothBridge`).
pub mod jni_bridge;

pub use callback_transport::{
    CallbackTransport, Xm6TransportVTable, XM6_TRANSPORT_ERR_DISCONNECTED, XM6_TRANSPORT_ERR_IO,
    XM6_TRANSPORT_ERR_NOT_CONNECTED, XM6_TRANSPORT_OK,
};
pub use ffi::{
    xm6_ffi_version, xm6_mdr_v2_uuid, xm6_session_create_custom, xm6_session_create_mock,
    xm6_session_destroy, xm6_session_execute_json, xm6_session_poll_event_json, xm6_string_free,
    xm6_validate_profile_json, Xm6SessionHandle, FFI_API_VERSION,
};
pub use session::MobileSession;
