//! Pruebas de integración del contrato congelado FFI v1 (`crates/xm6-mobile`).
//!
//! Verifican la ABI C real (`extern "C"`):
//! 1. Versión congelada, UUID Sony MDR v2 y manejo seguro de punteros nulos / JSON malformado.
//! 2. Ciclo completo sobre `xm6_session_create_mock` (comandos ANC, EQ, perfiles y shutdown).
//! 3. Inyección de un transporte externo por `Xm6TransportVTable` (simulando Kotlin/Swift/C),
//!    verificando `connect`, `write_all`, `read_timeout`, `poll_event` y `drop_user_data`.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use xm6_core::commands::opcode;
use xm6_core::{
    BluetoothTransport, IpcCommand, IpcEventEnvelope, IpcPayload, IpcRequest, IpcResponse,
    IpcResult, NoiseControlMode, NoiseControlState, ProtocolEvent, TransportError,
};
use xm6_mobile::{
    xm6_ffi_version, xm6_mdr_v2_uuid, xm6_session_create_custom, xm6_session_create_mock,
    xm6_session_destroy, xm6_session_execute_json, xm6_session_poll_event_json, xm6_string_free,
    xm6_validate_profile_json, Xm6TransportVTable, FFI_API_VERSION,
    XM6_TRANSPORT_ERR_DISCONNECTED, XM6_TRANSPORT_ERR_IO, XM6_TRANSPORT_ERR_NOT_CONNECTED,
    XM6_TRANSPORT_OK,
};
use xm6_transport::MockTransport;

/// Helper que ejecuta una petición `IpcCommand` a través de la ABI C y libera el string devuelto.
unsafe fn exec_ffi_cmd(handle: *mut xm6_mobile::Xm6SessionHandle, cmd: IpcCommand) -> IpcResponse {
    let req = IpcRequest::new(1, cmd);
    let req_c = CString::new(serde_json::to_string(&req).unwrap()).unwrap();
    let raw = unsafe { xm6_session_execute_json(handle, req_c.as_ptr()) };
    assert!(!raw.is_null());
    let text = unsafe { CStr::from_ptr(raw) }.to_str().unwrap().to_owned();
    unsafe { xm6_string_free(raw) };
    serde_json::from_str(&text).unwrap()
}

/// Verifica constantes FFI, UUID oficial, validación de perfiles y seguridad frente a punteros nulos.
#[test]
fn ffi_metadata_validation_and_null_safety() {
    assert_eq!(xm6_ffi_version(), FFI_API_VERSION);
    let uuid = unsafe { CStr::from_ptr(xm6_mdr_v2_uuid()) }.to_str().unwrap();
    assert_eq!(uuid, "956c7b26-d49a-4ba8-b03f-b17d393cb6e2");

    // Liberar y destruir NULL debe ser no-op seguro.
    unsafe {
        xm6_string_free(std::ptr::null_mut());
        xm6_session_destroy(std::ptr::null_mut());
        assert!(xm6_session_poll_event_json(std::ptr::null_mut(), 10).is_null());
    }

    // Perfil válido y perfil con nombre peligroso.
    let valid = CString::new(r#"{"schema_version":1,"name":"android_commute","dsee":"auto"}"#).unwrap();
    let raw_ok = unsafe { xm6_validate_profile_json(valid.as_ptr()) };
    let resp_ok: IpcResponse =
        serde_json::from_str(unsafe { CStr::from_ptr(raw_ok) }.to_str().unwrap()).unwrap();
    unsafe { xm6_string_free(raw_ok) };
    assert!(matches!(resp_ok.result, IpcResult::Ok { .. }));

    let invalid = CString::new(r#"{"schema_version":1,"name":"../bad"}"#).unwrap();
    let raw_err = unsafe { xm6_validate_profile_json(invalid.as_ptr()) };
    let resp_err: IpcResponse =
        serde_json::from_str(unsafe { CStr::from_ptr(raw_err) }.to_str().unwrap()).unwrap();
    unsafe { xm6_string_free(raw_err) };
    assert!(matches!(resp_err.result, IpcResult::Err { .. }));
}

/// Verifica el flujo completo sobre una sesión mock por ABI C (`Ping`, `GetState`, `SetNoiseControl`, `Shutdown`).
#[test]
fn ffi_mock_session_executes_ipc_v1_contract() {
    let session = xm6_session_create_mock();
    assert!(!session.is_null());

    unsafe {
        let pong = exec_ffi_cmd(session, IpcCommand::Ping);
        assert!(matches!(
            pong.result,
            IpcResult::Ok {
                data: IpcPayload::Pong
            }
        ));

        let state = exec_ffi_cmd(session, IpcCommand::GetState);
        match state.result {
            IpcResult::Ok {
                data: IpcPayload::State(s),
            } => {
                assert_eq!(s.info.model_name.as_deref(), Some("WH-1000XM6"));
                assert_eq!(s.battery.unwrap().level, 84);
            }
            other => panic!("unexpected GetState response: {other:?}"),
        }

        let ambient = NoiseControlState {
            mode: NoiseControlMode::Ambient,
            ambient_level: 15,
            focus_on_voice: true,
            auto_ambient: true,
            adaptive_sensitivity: xm6_core::AdaptiveSensitivity::High,
        };
        let nc_resp = exec_ffi_cmd(session, IpcCommand::SetNoiseControl(ambient));
        assert!(matches!(
            nc_resp.result,
            IpcResult::Ok {
                data: IpcPayload::NoiseControl(nc)
            } if nc == ambient
        ));

        // JSON malformado devuelve error estructurado `invalid_json`.
        let bad_json = CString::new("{not-json").unwrap();
        let raw_bad = xm6_session_execute_json(session, bad_json.as_ptr());
        let resp_bad: IpcResponse =
            serde_json::from_str(CStr::from_ptr(raw_bad).to_str().unwrap()).unwrap();
        xm6_string_free(raw_bad);
        assert!(matches!(
            resp_bad.result,
            IpcResult::Err { error } if error.code == "invalid_json"
        ));

        let shut = exec_ffi_cmd(session, IpcCommand::Shutdown);
        assert!(matches!(
            shut.result,
            IpcResult::Ok {
                data: IpcPayload::ShuttingDown
            }
        ));

        xm6_session_destroy(session);
    }
}

/// Contexto de prueba respaldado por `MockTransport` para validar `Xm6TransportVTable` en ABI C.
struct CustomVTableCtx {
    mock: MockTransport,
    dropped: Arc<AtomicBool>,
}

/// Callback C `connect` para `CustomVTableCtx`.
unsafe extern "C" fn cb_connect(user_data: *mut c_void) -> c_int {
    let ctx = unsafe { &mut *(user_data as *mut CustomVTableCtx) };
    if ctx.mock.connect().is_ok() {
        XM6_TRANSPORT_OK
    } else {
        XM6_TRANSPORT_ERR_IO
    }
}

/// Callback C `disconnect` para `CustomVTableCtx`.
unsafe extern "C" fn cb_disconnect(user_data: *mut c_void) -> c_int {
    let ctx = unsafe { &mut *(user_data as *mut CustomVTableCtx) };
    if ctx.mock.disconnect().is_ok() {
        XM6_TRANSPORT_OK
    } else {
        XM6_TRANSPORT_ERR_IO
    }
}

/// Callback C `is_connected` para `CustomVTableCtx`.
unsafe extern "C" fn cb_is_connected(user_data: *mut c_void) -> c_int {
    let ctx = unsafe { &*(user_data as *const CustomVTableCtx) };
    c_int::from(ctx.mock.is_connected())
}

/// Callback C `write_all` para `CustomVTableCtx`.
unsafe extern "C" fn cb_write_all(user_data: *mut c_void, data: *const u8, len: usize) -> c_int {
    let ctx = unsafe { &mut *(user_data as *mut CustomVTableCtx) };
    let slice = unsafe { std::slice::from_raw_parts(data, len) };
    match ctx.mock.write_all(slice) {
        Ok(()) => XM6_TRANSPORT_OK,
        Err(TransportError::Disconnected) => XM6_TRANSPORT_ERR_DISCONNECTED,
        Err(TransportError::NotConnected) => XM6_TRANSPORT_ERR_NOT_CONNECTED,
        Err(_) => XM6_TRANSPORT_ERR_IO,
    }
}

/// Callback C `read_timeout` para `CustomVTableCtx`.
unsafe extern "C" fn cb_read_timeout(
    user_data: *mut c_void,
    buf: *mut u8,
    cap: usize,
    timeout_ms: u64,
) -> c_int {
    let ctx = unsafe { &mut *(user_data as *mut CustomVTableCtx) };
    let slice = unsafe { std::slice::from_raw_parts_mut(buf, cap) };
    match ctx.mock.read_timeout(slice, Duration::from_millis(timeout_ms)) {
        Ok(n) => n as c_int,
        Err(TransportError::Timeout) => 0,
        Err(TransportError::Disconnected) => XM6_TRANSPORT_ERR_DISCONNECTED,
        Err(TransportError::NotConnected) => XM6_TRANSPORT_ERR_NOT_CONNECTED,
        Err(_) => XM6_TRANSPORT_ERR_IO,
    }
}

/// Callback C `drop_user_data` para confirmar liberación limpia de contexto al destruir la sesión.
unsafe extern "C" fn cb_drop(user_data: *mut c_void) {
    let ctx = unsafe { Box::from_raw(user_data as *mut CustomVTableCtx) };
    ctx.dropped.store(true, Ordering::SeqCst);
}

/// Valida inyección de transporte externo vía `Xm6TransportVTable`, eventos y destructor `drop_user_data`.
#[test]
fn ffi_custom_vtable_transport_and_event_polling() {
    let dropped = Arc::new(AtomicBool::new(false));
    let mut mock = MockTransport::default();
    let controller = mock.controller();
    // Dejamos una notificación lista tras conectar para probar `xm6_session_poll_event_json`.
    mock.push_notification(vec![opcode::BATTERY_NTFY_STATUS, 0x00, 77, 0x01]);

    let ctx = Box::new(CustomVTableCtx {
        mock,
        dropped: Arc::clone(&dropped),
    });
    let vtable = Xm6TransportVTable {
        user_data: Box::into_raw(ctx).cast::<c_void>(),
        connect: Some(cb_connect),
        disconnect: Some(cb_disconnect),
        is_connected: Some(cb_is_connected),
        write_all: Some(cb_write_all),
        read_timeout: Some(cb_read_timeout),
        drop_user_data: Some(cb_drop),
    };
    let label = CString::new("Pixel-9-Bridge").unwrap();

    let session = unsafe { xm6_session_create_custom(vtable, label.as_ptr() as *const c_char) };
    assert!(!session.is_null());

    unsafe {
        let info = exec_ffi_cmd(session, IpcCommand::DaemonInfo);
        assert!(matches!(
            info.result,
            IpcResult::Ok {
                data: IpcPayload::DaemonInfo(d)
            } if d.target_label == "Pixel-9-Bridge"
        ));

        // Ejecutar RefreshState conecta y realiza handshake usando nuestra vtable C.
        let refreshed = exec_ffi_cmd(session, IpcCommand::RefreshState);
        assert!(matches!(
            refreshed.result,
            IpcResult::Ok {
                data: IpcPayload::State(_)
            }
        ));

        // Inyectar notificación y leerla por `xm6_session_poll_event_json`.
        controller.push_notification(
            xm6_core::DataType::DataMdr,
            vec![opcode::AUDIO_NTFY_PARAM, 0x01, 0x00],
        );
        let raw_ev = xm6_session_poll_event_json(session, 50);
        assert!(!raw_ev.is_null());
        let env: IpcEventEnvelope =
            serde_json::from_str(CStr::from_ptr(raw_ev).to_str().unwrap()).unwrap();
        xm6_string_free(raw_ev);
        // Puede llegar primero la notificación de batería encolada durante handshake o DSEE.
        assert!(matches!(
            env.event,
            ProtocolEvent::Battery(_) | ProtocolEvent::Dsee(_)
        ));

        xm6_session_destroy(session);
    }

    assert!(dropped.load(Ordering::SeqCst));
}
