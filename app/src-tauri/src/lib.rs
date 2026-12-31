//! Biblioteca backend Tauri v2 compartida entre Escritorio (Linux/Windows/macOS) y Android.
//!
//! Expone comandos tipados `#[tauri::command]` sobre [`state::AppBackend`] reutilizando
//! `xm6-core`, `xm6-transport` y `xm6-daemon` sin duplicar lógica de protocolo.

/// Estado de aplicación, gestor de conexiones y logger hexadecimal en memoria.
pub mod state;

#[cfg(target_os = "android")]
/// Puente JNI Bluetooth RFCOMM y directorio de almacenamiento en Android.
pub mod android_bt;

#[cfg(desktop)]
/// Icono y menú de acceso rápido en la bandeja del sistema (Desktop).
pub mod tray;

use state::{AppBackend, BackendConnectionInfo, DebugLogStatus};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::State;
use xm6_core::{
    AutoPowerOffTimeout, BluetoothDeviceInfo, DeviceState, DseeMode, EqPreset, EqState,
    MultipointState, NoiseControlState, Profile, ProfileStore, SpeakToChatState, SystemSettings,
};

/// Alias compartido del estado principal protegido por `Mutex` para ejecución en hilos de fondo.
pub type SharedBackend = Arc<Mutex<AppBackend>>;

/// Comandos de consulta interna de logs que no deben autorregistrarse para evitar ruido recursivo.
fn is_log_meta_command(cmd_name: &str) -> bool {
    matches!(
        cmd_name,
        "get_debug_logs" | "get_connection_info" | "set_debug_logging" | "clear_debug_logs"
    )
}

/// Ejecuta una operación bloqueante de Bluetooth/IPC sobre [`AppBackend`] fuera del hilo principal UI,
/// registrando tiempos y resultados en el logger de desarrollo cuando está activado (y siempre los errores).
async fn with_backend<T, F>(
    state: State<'_, SharedBackend>,
    cmd_name: &'static str,
    op: F,
) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&mut AppBackend) -> Result<T, String> + Send + 'static,
{
    let backend = Arc::clone(state.inner());
    let started = Instant::now();
    tauri::async_runtime::spawn_blocking(move || {
        let mut guard = backend
            .lock()
            .map_err(|_| "estado interno de la app bloqueado".to_string())?;
        let res = op(&mut guard);
        let elapsed_ms = started.elapsed().as_millis();
        match &res {
            Ok(_) => {
                if !is_log_meta_command(cmd_name) {
                    guard
                        .logger()
                        .log_app("CMD", &format!("{cmd_name} -> OK ({elapsed_ms}ms)"));
                }
            }
            Err(err) => {
                guard
                    .logger()
                    .log_app("ERR", &format!("{cmd_name} ({elapsed_ms}ms): {err}"));
            }
        }
        res
    })
    .await
    .map_err(|e| format!("fallo ejecutando operación en segundo plano: {e}"))?
}

/// Devuelve información del backend activo (`mock`/`daemon`/`direct`) y últimas tramas hex.
#[tauri::command]
async fn get_connection_info(
    state: State<'_, SharedBackend>,
) -> Result<BackendConnectionInfo, String> {
    with_backend(state, "get_connection_info", |b| Ok(b.connection_info())).await
}

/// Activa o desactiva el registro detallado de logs de desarrollo (memoria + archivo `xm6-app.log`).
#[tauri::command]
async fn set_debug_logging(
    state: State<'_, SharedBackend>,
    enabled: bool,
) -> Result<DebugLogStatus, String> {
    with_backend(state, "set_debug_logging", move |b| {
        Ok(b.set_debug_logging(enabled))
    })
    .await
}

/// Devuelve el estado y todas las líneas retenidas del registro de desarrollo.
#[tauri::command]
async fn get_debug_logs(state: State<'_, SharedBackend>) -> Result<DebugLogStatus, String> {
    with_backend(state, "get_debug_logs", |b| Ok(b.debug_logs())).await
}

/// Limpia los logs en memoria y trunca el archivo `xm6-app.log` en disco.
#[tauri::command]
async fn clear_debug_logs(state: State<'_, SharedBackend>) -> Result<DebugLogStatus, String> {
    with_backend(state, "clear_debug_logs", |b| Ok(b.clear_debug_logs())).await
}

/// Escanea dispositivos Bluetooth emparejados detectando compatibilidad Sony MDR v2.
#[tauri::command]
async fn scan_devices(state: State<'_, SharedBackend>) -> Result<Vec<BluetoothDeviceInfo>, String> {
    with_backend(state, "scan_devices", |b| b.scan_devices()).await
}

/// Cambia la sesión activa al simulador en memoria WH-1000XM6 (`MockTransport`).
#[tauri::command]
async fn connect_mock(state: State<'_, SharedBackend>) -> Result<DeviceState, String> {
    with_backend(state, "connect_mock", |b| b.connect_mock()).await
}

/// Conecta la GUI al daemon compartido `xm6d` (Unix Socket o Named Pipe).
#[tauri::command]
async fn connect_daemon(
    state: State<'_, SharedBackend>,
    endpoint: Option<String>,
) -> Result<DeviceState, String> {
    with_backend(state, "connect_daemon", move |b| b.connect_daemon(endpoint)).await
}

/// Abre una conexión Bluetooth Classic RFCOMM directa contra unos WH-1000XM6.
#[tauri::command]
async fn connect_direct(
    state: State<'_, SharedBackend>,
    address: Option<String>,
) -> Result<DeviceState, String> {
    with_backend(state, "connect_direct", move |b| b.connect_direct(address)).await
}

/// Obtiene la instantánea completa de estado del auricular.
#[tauri::command]
async fn get_state(state: State<'_, SharedBackend>, refresh: bool) -> Result<DeviceState, String> {
    with_backend(state, "get_state", move |b| b.get_state(refresh)).await
}

/// Actualiza el control de ruido (ANC / Sonido Ambiente 1–20 / Auto Ambient / Off).
#[tauri::command]
async fn set_noise_control(
    backend_state: State<'_, SharedBackend>,
    state: NoiseControlState,
) -> Result<NoiseControlState, String> {
    with_backend(backend_state, "set_noise_control", move |b| {
        b.set_noise_control(state)
    })
    .await
}

/// Cambia el preset de ecualizador activo.
#[tauri::command]
async fn set_eq_preset(
    state: State<'_, SharedBackend>,
    preset: EqPreset,
) -> Result<EqState, String> {
    with_backend(state, "set_eq_preset", move |b| b.set_eq_preset(preset)).await
}

/// Ajusta las 10 bandas de EQ (`-6..=+6` dB) sobre `Custom`, `Custom1` o `Custom2`.
#[tauri::command]
async fn set_eq_bands(
    state: State<'_, SharedBackend>,
    preset: EqPreset,
    bands_db: Vec<i8>,
) -> Result<EqState, String> {
    let arr: [i8; 10] = bands_db
        .try_into()
        .map_err(|_| "se requieren exactamente 10 bandas para el WH-1000XM6".to_string())?;
    with_backend(state, "set_eq_bands", move |b| b.set_eq_bands(preset, arr)).await
}

/// Activa o desactiva DSEE Extreme (`Off` / `Auto`).
#[tauri::command]
async fn set_dsee(state: State<'_, SharedBackend>, mode: DseeMode) -> Result<DseeMode, String> {
    with_backend(state, "set_dsee", move |b| b.set_dsee(mode)).await
}

/// Actualiza estado, sensibilidad y tiempo de cierre de Speak-to-Chat.
#[tauri::command]
async fn set_speak_to_chat(
    backend_state: State<'_, SharedBackend>,
    state: SpeakToChatState,
) -> Result<SpeakToChatState, String> {
    with_backend(backend_state, "set_speak_to_chat", move |b| {
        b.set_speak_to_chat(state)
    })
    .await
}

/// Activa o desactiva la pausa automática al quitarse los auriculares.
#[tauri::command]
async fn set_pause_when_taken_off(
    state: State<'_, SharedBackend>,
    enabled: bool,
) -> Result<SystemSettings, String> {
    with_backend(state, "set_pause_when_taken_off", move |b| {
        b.set_pause_when_taken_off(enabled)
    })
    .await
}

/// Configura el temporizador de apagado automático.
#[tauri::command]
async fn set_auto_power_off(
    state: State<'_, SharedBackend>,
    timeout: AutoPowerOffTimeout,
) -> Result<SystemSettings, String> {
    with_backend(state, "set_auto_power_off", move |b| {
        b.set_auto_power_off(timeout)
    })
    .await
}

/// Activa o desactiva el panel táctil derecho.
#[tauri::command]
async fn set_touch_panel(
    state: State<'_, SharedBackend>,
    enabled: bool,
) -> Result<SystemSettings, String> {
    with_backend(state, "set_touch_panel", move |b| {
        b.set_touch_panel(enabled)
    })
    .await
}

/// Activa o desactiva el sidetone en llamadas.
#[tauri::command]
async fn set_sidetone(
    state: State<'_, SharedBackend>,
    enabled: bool,
) -> Result<SystemSettings, String> {
    with_backend(state, "set_sidetone", move |b| b.set_sidetone(enabled)).await
}

/// Activa o desactiva el modo Multipoint (2 dispositivos simultáneos).
#[tauri::command]
async fn set_multipoint_enabled(
    state: State<'_, SharedBackend>,
    enabled: bool,
) -> Result<MultipointState, String> {
    with_backend(state, "set_multipoint_enabled", move |b| {
        b.set_multipoint_enabled(enabled)
    })
    .await
}

/// Conmuta la fuente de audio Multipoint activa a la dirección MAC indicada.
#[tauri::command]
async fn switch_multipoint_device(
    state: State<'_, SharedBackend>,
    address: String,
) -> Result<MultipointState, String> {
    with_backend(state, "switch_multipoint_device", move |b| {
        b.switch_multipoint_device(&address)
    })
    .await
}

/// Desconecta el dispositivo Multipoint identificado por dirección MAC.
#[tauri::command]
async fn disconnect_multipoint_device(
    state: State<'_, SharedBackend>,
    address: String,
) -> Result<MultipointState, String> {
    with_backend(state, "disconnect_multipoint_device", move |b| {
        b.disconnect_multipoint_device(&address)
    })
    .await
}

/// Lista todos los perfiles JSON locales válidos.
#[tauri::command]
async fn list_profiles(state: State<'_, SharedBackend>) -> Result<Vec<Profile>, String> {
    with_backend(state, "list_profiles", |b| b.list_profiles()).await
}

/// Guarda el estado actual de los auriculares como perfil JSON v1.
#[tauri::command]
async fn save_current_profile(
    state: State<'_, SharedBackend>,
    name: String,
    description: Option<String>,
) -> Result<Profile, String> {
    with_backend(state, "save_current_profile", move |b| {
        b.save_current_profile(&name, description)
    })
    .await
}

/// Aplica un perfil almacenado al auricular y devuelve el estado resultante.
#[tauri::command]
async fn apply_profile(
    state: State<'_, SharedBackend>,
    name: String,
) -> Result<DeviceState, String> {
    with_backend(state, "apply_profile", move |b| b.apply_profile(&name)).await
}

/// Elimina un perfil almacenado.
#[tauri::command]
async fn delete_profile(state: State<'_, SharedBackend>, name: String) -> Result<(), String> {
    with_backend(state, "delete_profile", move |b| b.delete_profile(&name)).await
}

/// Valida e importa un perfil desde JSON externo.
#[tauri::command]
async fn import_profile_json(
    state: State<'_, SharedBackend>,
    json: String,
) -> Result<Profile, String> {
    with_backend(state, "import_profile_json", move |b| {
        b.import_profile_json(&json)
    })
    .await
}

/// Punto de entrada multiplataforma (Desktop y Android Tauri v2 Mobile).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "android")]
    let profiles_dir = android_bt::app_profiles_dir();
    #[cfg(not(target_os = "android"))]
    let profiles_dir = ProfileStore::default_dir();

    let backend: SharedBackend = Arc::new(Mutex::new(AppBackend::bootstrap(ProfileStore::new(
        profiles_dir,
    ))));

    tauri::Builder::default()
        .manage(backend)
        .setup(|app| {
            #[cfg(desktop)]
            {
                let _ = tray::setup_tray(app.handle());
            }
            let _ = app;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_connection_info,
            set_debug_logging,
            get_debug_logs,
            clear_debug_logs,
            scan_devices,
            connect_mock,
            connect_daemon,
            connect_direct,
            get_state,
            set_noise_control,
            set_eq_preset,
            set_eq_bands,
            set_dsee,
            set_speak_to_chat,
            set_pause_when_taken_off,
            set_auto_power_off,
            set_touch_panel,
            set_sidetone,
            set_multipoint_enabled,
            switch_multipoint_device,
            disconnect_multipoint_device,
            list_profiles,
            save_current_profile,
            apply_profile,
            delete_profile,
            import_profile_json,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Sony WH-1000XM6 Control (Tauri v2)");
}
