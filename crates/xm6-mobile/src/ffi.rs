//! Exportaciones ABI C (`extern "C"`) congeladas para el contrato FFI v1 de `xm6-mobile`.
//!
//! Todas las cadenas devueltas como `*mut c_char` se asignan con [`std::ffi::CString::into_raw`] y
//! deben liberarse exactamente una vez llamando a [`crate::xm6_string_free`]. Todas las sesiones
//! creadas con [`crate::xm6_session_create_mock`] o [`crate::xm6_session_create_custom`] deben liberarse
//! con [`crate::xm6_session_destroy`].

use crate::callback_transport::{CallbackTransport, Xm6TransportVTable};
use crate::session::MobileSession;
use std::ffi::{c_char, CStr, CString};
use std::ptr;
use std::sync::Mutex;
use xm6_core::{IpcPayload, IpcResponse, Profile, SONY_MDR_V2_UUID};

/// Versión congelada de la ABI FFI v1 compartida con Android (JNI/Kotlin), Swift y C.
pub const FFI_API_VERSION: u32 = 1;

/// Cadena estática terminada en nulo con el UUID oficial Sony MDR v2.
const SONY_MDR_V2_UUID_CSTR: &[u8] = b"956c7b26-d49a-4ba8-b03f-b17d393cb6e2\0";

/// Manejador opaco thread-safe de una sesión móvil expuesto a código externo por puntero crudo.
pub struct Xm6SessionHandle {
    pub(crate) inner: Mutex<MobileSession>,
}

/// Convierte una cadena Rust en `*mut c_char` recién asignado (sanitizando bytes NUL internos).
pub(crate) fn string_to_c_ptr(s: String) -> *mut c_char {
    let clean = s.replace('\0', " ");
    CString::new(clean)
        .map(CString::into_raw)
        .unwrap_or(ptr::null_mut())
}

/// Devuelve la versión congelada del contrato FFI (`1`).
#[no_mangle]
pub extern "C" fn xm6_ffi_version() -> u32 {
    FFI_API_VERSION
}

/// Devuelve un puntero estático (no liberar) al UUID de servicio Bluetooth Sony MDR v2.
#[no_mangle]
pub extern "C" fn xm6_mdr_v2_uuid() -> *const c_char {
    let _ = SONY_MDR_V2_UUID;
    SONY_MDR_V2_UUID_CSTR.as_ptr().cast::<c_char>()
}

/// Crea una sesión FFI respaldada por el simulador en memoria [`xm6_transport::MockTransport`].
///
/// El puntero devuelto debe destruirse con [`xm6_session_destroy`].
#[no_mangle]
pub extern "C" fn xm6_session_create_mock() -> *mut Xm6SessionHandle {
    let handle = Box::new(Xm6SessionHandle {
        inner: Mutex::new(MobileSession::new_mock()),
    });
    Box::into_raw(handle)
}

/// Crea una sesión FFI respaldada por una tabla de callbacks C ([`Xm6TransportVTable`]).
///
/// Devuelve `NULL` si faltan callbacks obligatorios en `vtable`. Si `target_label` es `NULL`,
/// usa `"WH-1000XM6 (FFI)"`.
///
/// # Safety
/// Si `target_label` no es `NULL`, debe apuntar a una cadena UTF-8 válida terminada en `\0`.
#[no_mangle]
pub unsafe extern "C" fn xm6_session_create_custom(
    vtable: Xm6TransportVTable,
    target_label: *const c_char,
) -> *mut Xm6SessionHandle {
    let transport = match CallbackTransport::new(vtable) {
        Ok(t) => t,
        Err(_) => return ptr::null_mut(),
    };

    let label = if target_label.is_null() {
        "WH-1000XM6 (FFI)".to_string()
    } else {
        unsafe { CStr::from_ptr(target_label) }
            .to_string_lossy()
            .into_owned()
    };

    let handle = Box::new(Xm6SessionHandle {
        inner: Mutex::new(MobileSession::with_transport(Box::new(transport), label)),
    });
    Box::into_raw(handle)
}

/// Destruye una sesión FFI liberando su transporte y recursos asociados.
///
/// Es seguro llamarla con `NULL` (no-op).
///
/// # Safety
/// `handle` debe ser `NULL` o un puntero válido devuelto por `xm6_session_create_*` que no haya sido liberado antes.
#[no_mangle]
pub unsafe extern "C" fn xm6_session_destroy(handle: *mut Xm6SessionHandle) {
    if !handle.is_null() {
        drop(unsafe { Box::from_raw(handle) });
    }
}

/// Ejecuta un comando IPC v1 codificado en JSON y devuelve un JSON [`IpcResponse`] recién asignado.
///
/// El puntero devuelto debe liberarse con [`xm6_string_free`].
///
/// # Safety
/// `handle` debe ser un puntero válido no liberado y `request_json` una cadena UTF-8 terminada en `\0`.
#[no_mangle]
pub unsafe extern "C" fn xm6_session_execute_json(
    handle: *mut Xm6SessionHandle,
    request_json: *const c_char,
) -> *mut c_char {
    if handle.is_null() || request_json.is_null() {
        let resp = IpcResponse::err(
            0,
            "invalid_parameter",
            "null session handle or null request_json pointer",
        );
        return string_to_c_ptr(serde_json::to_string(&resp).unwrap_or_default());
    }

    let req_str = match unsafe { CStr::from_ptr(request_json) }.to_str() {
        Ok(s) => s,
        Err(_) => {
            let resp = IpcResponse::err(0, "invalid_json", "request_json is not valid UTF-8");
            return string_to_c_ptr(serde_json::to_string(&resp).unwrap_or_default());
        }
    };

    let session_ref = unsafe { &*handle };
    let json = match session_ref.inner.lock() {
        Ok(mut guard) => guard.execute_json(req_str),
        Err(_) => serde_json::to_string(&IpcResponse::err(
            0,
            "daemon_stopped",
            "session mutex poisoned",
        ))
        .unwrap_or_default(),
    };
    string_to_c_ptr(json)
}

/// Espera hasta `timeout_ms` por el siguiente evento espontáneo del auricular.
///
/// Devuelve un JSON [`xm6_core::IpcEventEnvelope`] recién asignado (liberar con [`xm6_string_free`])
/// o `NULL` si vence `timeout_ms` sin eventos.
///
/// # Safety
/// `handle` debe ser `NULL` o un puntero válido devuelto por `xm6_session_create_*`.
#[no_mangle]
pub unsafe extern "C" fn xm6_session_poll_event_json(
    handle: *mut Xm6SessionHandle,
    timeout_ms: u32,
) -> *mut c_char {
    if handle.is_null() {
        return ptr::null_mut();
    }
    let session_ref = unsafe { &*handle };
    let maybe_json = match session_ref.inner.lock() {
        Ok(mut guard) => guard.poll_event_json(timeout_ms),
        Err(_) => None,
    };
    match maybe_json {
        Some(json) => string_to_c_ptr(json),
        None => ptr::null_mut(),
    }
}

/// Valida un JSON de [`Profile`] sin necesidad de abrir una sesión Bluetooth.
///
/// Devuelve un JSON [`IpcResponse`] (`status: "ok"` con `kind: "pong"`, o `status: "err"` con
/// el motivo exacto de rechazo). Liberar con [`xm6_string_free`].
///
/// # Safety
/// `profile_json` debe ser `NULL` o una cadena UTF-8 terminada en `\0`.
#[no_mangle]
pub unsafe extern "C" fn xm6_validate_profile_json(profile_json: *const c_char) -> *mut c_char {
    if profile_json.is_null() {
        let resp = IpcResponse::err(0, "invalid_parameter", "null profile_json pointer");
        return string_to_c_ptr(serde_json::to_string(&resp).unwrap_or_default());
    }
    let raw = match unsafe { CStr::from_ptr(profile_json) }.to_str() {
        Ok(s) => s,
        Err(_) => {
            let resp = IpcResponse::err(0, "invalid_json", "profile_json is not valid UTF-8");
            return string_to_c_ptr(serde_json::to_string(&resp).unwrap_or_default());
        }
    };
    let resp = match Profile::from_json_str(raw) {
        Ok(_) => IpcResponse::ok(0, IpcPayload::Pong),
        Err(e) => IpcResponse::err(0, "invalid_parameter", e.to_string()),
    };
    string_to_c_ptr(serde_json::to_string(&resp).unwrap_or_default())
}

/// Libera una cadena C previamente devuelta por funciones `xm6_*_json`.
///
/// Es seguro llamarla con `NULL` (no-op).
///
/// # Safety
/// `ptr` debe ser `NULL` o un puntero obtenido de este crate y no liberado previamente.
#[no_mangle]
pub unsafe extern "C" fn xm6_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(unsafe { CString::from_raw(ptr) });
    }
}
