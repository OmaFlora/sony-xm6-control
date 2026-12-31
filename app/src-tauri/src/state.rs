//! Estado de aplicación y gestor de backends (Daemon `xm6d`, RFCOMM directo o `MockTransport`).
//!
//! Diseñado para ser 100% testeable sin entorno gráfico X11/Wayland, permitiendo ejecutar
//! pruebas end-to-end completas de todos los flujos de la GUI contra [`MockTransport`] y un
//! [`ProfileStore`] temporal.

use serde::Serialize;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use xm6_core::frame::Frame;
use xm6_core::logger::{format_hex, FrameDirection, ProtocolLogger};
use xm6_core::{
    AutoPowerOffTimeout, BluetoothDeviceInfo, DeviceInfo, DeviceState, DseeMode, EqPreset, EqState,
    IpcCommand, IpcPayload, MultipointState, NoiseControlState, Profile, ProfileStore,
    SpeakToChatState, SystemSettings, Xm6Client,
};
use xm6_daemon::{default_ipc_endpoint, IpcClient};
use xm6_transport::{
    discover_devices, find_default_xm6_address, open_native_transport, DynamicTransport,
    MockTransport,
};

/// Límite de líneas hexadecimales retenidas en memoria para el visor de protocolo de la GUI.
const MAX_PROTOCOL_LOG_LINES: usize = 80;

/// Logger de protocolo en anillo que conserva las últimas tramas TX/RX para mostrarlas en la GUI.
#[derive(Default)]
pub struct RingHexLogger {
    lines: Mutex<VecDeque<String>>,
}

impl RingHexLogger {
    /// Devuelve una copia ordenada cronológicamente de las últimas tramas registradas.
    pub fn snapshot(&self) -> Vec<String> {
        self.lines
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Inserta una línea en el búfer circular descartando la más antigua si supera el límite.
    fn push(&self, line: String) {
        if let Ok(mut g) = self.lines.lock() {
            if g.len() >= MAX_PROTOCOL_LOG_LINES {
                g.pop_front();
            }
            g.push_back(line);
        }
    }
}

impl ProtocolLogger for RingHexLogger {
    fn log_frame(&self, dir: FrameDirection, wire: &[u8], frame: &Frame) {
        self.push(format!(
            "{} type={:?}(0x{:02X}) seq={} payload=[{}] wire=[{}]",
            dir.as_str(),
            frame.data_type,
            frame.data_type.as_u8(),
            frame.seq,
            format_hex(&frame.payload),
            format_hex(wire)
        ));
    }

    fn log_note(&self, message: &str) {
        self.push(format!("NOTE {message}"));
    }
}

/// Información de conexión activa enviada al frontend (`get_connection_info`).
#[derive(Debug, Clone, Serialize)]
pub struct BackendConnectionInfo {
    /// Tipo de transporte activo: `"mock"`, `"daemon"` o `"direct"`.
    pub backend_kind: String,
    /// `true` si la sesión actual está conectada al dispositivo o daemon.
    pub connected: bool,
    /// Etiqueta descriptiva del destino (endpoint `xm6d`, dirección MAC o simulador).
    pub target_label: String,
    /// Últimas líneas registradas por [`RingHexLogger`].
    pub protocol_log_tail: Vec<String>,
}

/// Backend concreto actualmente activo dentro de [`AppBackend`].
enum ActiveLink {
    /// Conexión directa en memoria o RFCOMM nativo gestionada por `Xm6Client`.
    Client {
        kind: &'static str,
        label: String,
        client: Xm6Client<DynamicTransport>,
        info: DeviceInfo,
    },
    /// Conexión delegada al daemon local compartido `xm6d` por IPC v1 (Unix Socket / Named Pipe).
    Daemon { endpoint: String, ipc: IpcClient },
}

/// Controlador principal de negocio de la GUI Tauri v2, protegido por `Mutex` en `tauri::State`.
pub struct AppBackend {
    link: ActiveLink,
    profiles: ProfileStore,
    logger: Arc<RingHexLogger>,
    last_state: DeviceState,
}

impl AppBackend {
    /// Inicializa la app intentando conectar primero a un `xm6d` en ejecución; si no existe,
    /// arranca directamente sobre el simulador [`MockTransport`] para ofrecer UI usable al instante.
    pub fn bootstrap(profiles: ProfileStore) -> Self {
        let logger = Arc::new(RingHexLogger::default());
        let endpoint = default_ipc_endpoint();
        if let Ok(mut ipc) = IpcClient::connect(&endpoint) {
            if let Ok(IpcPayload::State(state)) = ipc.request(IpcCommand::GetState) {
                logger.log_note(&format!("Conectado automáticamente a xm6d en {endpoint}"));
                return Self {
                    link: ActiveLink::Daemon { endpoint, ipc },
                    profiles,
                    logger,
                    last_state: state,
                };
            }
        }
        Self::new_mock(profiles)
    }

    /// Crea un backend inicializado directamente sobre [`MockTransport`] (ideal para tests E2E y demo).
    pub fn new_mock(profiles: ProfileStore) -> Self {
        let logger = Arc::new(RingHexLogger::default());
        let mut client = Xm6Client::new(DynamicTransport(Box::new(MockTransport::default())))
            .with_logger(Arc::clone(&logger) as Arc<dyn ProtocolLogger>);
        let info = client.connect_and_init().unwrap_or_default();
        let last_state = client.fetch_full_state(info.clone());
        Self {
            link: ActiveLink::Client {
                kind: "mock",
                label: "WH-1000XM6 (Simulador)".to_string(),
                client,
                info,
            },
            profiles,
            logger,
            last_state,
        }
    }

    /// Devuelve el último [`DeviceState`] conocido (útil para actualizar el título del System Tray).
    pub fn cached_state(&self) -> &DeviceState {
        &self.last_state
    }

    /// Cierra explícitamente un enlace RFCOMM directo previo para liberar el canal único del WH-1000XM6.
    fn release_direct_link(&mut self) {
        if let ActiveLink::Client {
            kind: "direct",
            client,
            ..
        } = &mut self.link
        {
            let _ = client.disconnect();
        }
    }

    /// Devuelve metadatos de conexión activa y las últimas líneas hexadecimales capturadas.
    ///
    /// En modo `daemon`, consulta `IpcCommand::DaemonInfo` (con un intento de reconexión IPC si
    /// `xm6d` se reinició) para reflejar con precisión si los auriculares están conectados.
    pub fn connection_info(&mut self) -> BackendConnectionInfo {
        match &mut self.link {
            ActiveLink::Client {
                kind,
                label,
                client,
                ..
            } => BackendConnectionInfo {
                backend_kind: (*kind).to_string(),
                connected: client.is_connected(),
                target_label: label.clone(),
                protocol_log_tail: self.logger.snapshot(),
            },
            ActiveLink::Daemon { endpoint, ipc } => {
                let info_res = ipc.request(IpcCommand::DaemonInfo).or_else(
                    |_| -> Result<IpcPayload, xm6_daemon::IpcClientError> {
                        let mut fresh = IpcClient::connect(endpoint)?;
                        let r = fresh.request(IpcCommand::DaemonInfo)?;
                        *ipc = fresh;
                        Ok(r)
                    },
                );
                let (connected, target_label) = match info_res {
                    Ok(IpcPayload::DaemonInfo(info)) => (
                        info.connected,
                        format!("xm6d ({endpoint}) · {}", info.target_label),
                    ),
                    _ => (false, format!("xm6d ({endpoint}) · sin respuesta")),
                };
                BackendConnectionInfo {
                    backend_kind: "daemon".to_string(),
                    connected,
                    target_label,
                    protocol_log_tail: self.logger.snapshot(),
                }
            }
        }
    }

    /// Escanea dispositivos Bluetooth emparejados en el SO (si falla o no hay adaptador, devuelve error).
    pub fn scan_devices(&self) -> Result<Vec<BluetoothDeviceInfo>, String> {
        discover_devices().map_err(|e| e.to_string())
    }

    /// Cambia el backend activo al simulador [`MockTransport`] y devuelve su estado inicial.
    pub fn connect_mock(&mut self) -> Result<DeviceState, String> {
        self.release_direct_link();
        let mut client = Xm6Client::new(DynamicTransport(Box::new(MockTransport::default())))
            .with_logger(Arc::clone(&self.logger) as Arc<dyn ProtocolLogger>);
        let info = client.connect_and_init().map_err(|e| e.to_string())?;
        let state = client.fetch_full_state(info.clone());
        self.last_state = state.clone();
        self.link = ActiveLink::Client {
            kind: "mock",
            label: "WH-1000XM6 (Simulador)".to_string(),
            client,
            info,
        };
        Ok(state)
    }

    /// Cambia el backend activo al daemon local compartido `xm6d` en `endpoint` (o por defecto).
    pub fn connect_daemon(&mut self, endpoint: Option<String>) -> Result<DeviceState, String> {
        self.release_direct_link();
        let ep = endpoint.unwrap_or_else(default_ipc_endpoint);
        let mut ipc = IpcClient::connect(&ep).map_err(|e| e.to_string())?;
        let state = match ipc
            .request(IpcCommand::GetState)
            .map_err(|e| e.to_string())?
        {
            IpcPayload::State(s) => s,
            other => return Err(format!("respuesta inesperada de xm6d: {other:?}")),
        };
        self.logger
            .log_note(&format!("Conectado a xm6d en {ep}"));
        self.last_state = state.clone();
        self.link = ActiveLink::Daemon { endpoint: ep, ipc };
        Ok(state)
    }

    /// Abre una conexión RFCOMM directa hacia `address` (o el primer Sony MDR v2 detectado).
    ///
    /// Libera cualquier socket RFCOMM directo previo antes de reconectar para evitar errores
    /// `EBUSY`/`ECONNREFUSED` en el canal único del Sony WH-1000XM6.
    pub fn connect_direct(&mut self, address: Option<String>) -> Result<DeviceState, String> {
        self.release_direct_link();
        let addr = match address {
            Some(a) => a,
            None => find_default_xm6_address().map_err(|e| e.to_string())?,
        };
        let transport = open_native_transport(&addr, None).map_err(|e| e.to_string())?;
        let mut client = Xm6Client::new(DynamicTransport(transport))
            .with_logger(Arc::clone(&self.logger) as Arc<dyn ProtocolLogger>);
        let info = client.connect_and_init().map_err(|e| e.to_string())?;
        let state = client.fetch_full_state(info.clone());
        self.last_state = state.clone();
        self.link = ActiveLink::Client {
            kind: "direct",
            label: addr,
            client,
            info,
        };
        Ok(state)
    }

    /// Consulta el estado completo actual (`refresh = true` fuerza lectura fresca en `xm6d`).
    pub fn get_state(&mut self, refresh: bool) -> Result<DeviceState, String> {
        let state = match &mut self.link {
            ActiveLink::Client { client, info, .. } => client.fetch_full_state(info.clone()),
            ActiveLink::Daemon { ipc, .. } => {
                let cmd = if refresh {
                    IpcCommand::RefreshState
                } else {
                    IpcCommand::GetState
                };
                match ipc.request(cmd).map_err(|e| e.to_string())? {
                    IpcPayload::State(s) => s,
                    other => return Err(format!("respuesta inesperada: {other:?}")),
                }
            }
        };
        self.last_state = state.clone();
        Ok(state)
    }

    /// Aplica configuración de control de ruido (ANC / Sonido Ambiente / Off).
    pub fn set_noise_control(&mut self, nc: NoiseControlState) -> Result<NoiseControlState, String> {
        let updated = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                client.set_noise_control(nc).map_err(|e| e.to_string())?
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetNoiseControl(nc))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::NoiseControl(u) => u,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.noise_control = Some(updated);
        Ok(updated)
    }

    /// Cambia el preset de ecualizador activo.
    pub fn set_eq_preset(&mut self, preset: EqPreset) -> Result<EqState, String> {
        let updated = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                client.set_eq_preset(preset).map_err(|e| e.to_string())?
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetEqPreset(preset))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::Eq(u) => u,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.eq = Some(updated.clone());
        Ok(updated)
    }

    /// Configura las 10 bandas de ecualización (`-6..=+6` dB) en un preset editable.
    pub fn set_eq_bands(&mut self, preset: EqPreset, bands: [i8; 10]) -> Result<EqState, String> {
        let updated = match &mut self.link {
            ActiveLink::Client { client, .. } => client
                .set_eq_bands(preset, &bands)
                .map_err(|e| e.to_string())?,
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetEqBands {
                    preset,
                    bands_db: bands,
                })
                .map_err(|e| e.to_string())?
            {
                IpcPayload::Eq(u) => u,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.eq = Some(updated.clone());
        Ok(updated)
    }

    /// Cambia el modo de DSEE Extreme (`Off` / `Auto`).
    pub fn set_dsee(&mut self, mode: DseeMode) -> Result<DseeMode, String> {
        let updated = match &mut self.link {
            ActiveLink::Client { client, .. } => client.set_dsee(mode).map_err(|e| e.to_string())?,
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetDsee(mode))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::Dsee(u) => u,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.dsee = Some(updated);
        Ok(updated)
    }

    /// Actualiza Speak-to-Chat (interruptor, sensibilidad y tiempo de cierre).
    pub fn set_speak_to_chat(&mut self, stc: SpeakToChatState) -> Result<SpeakToChatState, String> {
        let updated = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                client.set_speak_to_chat(stc).map_err(|e| e.to_string())?
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetSpeakToChat(stc))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::SpeakToChat(u) => u,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.speak_to_chat = Some(updated);
        Ok(updated)
    }

    /// Cambia pausa automática al quitarse los auriculares.
    pub fn set_pause_when_taken_off(&mut self, enabled: bool) -> Result<SystemSettings, String> {
        let sys = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                let confirmed = client
                    .set_pause_when_taken_off(enabled)
                    .map_err(|e| e.to_string())?;
                let mut cur = self.last_state.system.unwrap_or_else(SystemSettings::empty);
                cur.pause_when_taken_off = Some(confirmed);
                cur
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetPauseWhenTakenOff(enabled))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::System(s) => s,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.system = Some(sys);
        Ok(sys)
    }

    /// Configura el temporizador de apagado automático.
    pub fn set_auto_power_off(
        &mut self,
        timeout: AutoPowerOffTimeout,
    ) -> Result<SystemSettings, String> {
        let sys = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                let confirmed = client
                    .set_auto_power_off(timeout)
                    .map_err(|e| e.to_string())?;
                let mut cur = self.last_state.system.unwrap_or_else(SystemSettings::empty);
                cur.auto_power_off = Some(confirmed);
                cur
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetAutoPowerOff(timeout))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::System(s) => s,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.system = Some(sys);
        Ok(sys)
    }

    /// Activa o desactiva el panel táctil derecho.
    pub fn set_touch_panel(&mut self, enabled: bool) -> Result<SystemSettings, String> {
        let sys = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                let confirmed = client.set_touch_panel(enabled).map_err(|e| e.to_string())?;
                let mut cur = self.last_state.system.unwrap_or_else(SystemSettings::empty);
                cur.touch_panel_enabled = Some(confirmed);
                cur
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetTouchPanel(enabled))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::System(s) => s,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.system = Some(sys);
        Ok(sys)
    }

    /// Activa o desactiva sidetone en llamadas.
    pub fn set_sidetone(&mut self, enabled: bool) -> Result<SystemSettings, String> {
        let sys = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                let confirmed = client.set_sidetone(enabled).map_err(|e| e.to_string())?;
                let mut cur = self.last_state.system.unwrap_or_else(SystemSettings::empty);
                cur.sidetone_enabled = Some(confirmed);
                cur
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetSidetone(enabled))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::System(s) => s,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.system = Some(sys);
        Ok(sys)
    }

    /// Activa o desactiva el modo Multipoint (2 dispositivos simultáneos).
    pub fn set_multipoint_enabled(&mut self, enabled: bool) -> Result<MultipointState, String> {
        let mp = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                let confirmed = client
                    .set_multipoint_enabled(enabled)
                    .map_err(|e| e.to_string())?;
                let mut cur = self.last_state.multipoint.clone().unwrap_or_default();
                cur.enabled = Some(confirmed);
                cur
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SetMultipointEnabled(enabled))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::Multipoint(m) => m,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.multipoint = Some(mp.clone());
        Ok(mp)
    }

    /// Conmuta la fuente de reproducción Multipoint activa a la dirección MAC indicada.
    pub fn switch_multipoint_device(&mut self, address: &str) -> Result<MultipointState, String> {
        let mp = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                let devices = client
                    .switch_multipoint_device(address)
                    .map_err(|e| e.to_string())?;
                let mut cur = self.last_state.multipoint.clone().unwrap_or_default();
                cur.devices = devices;
                cur
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::SwitchMultipointDevice {
                    address: address.to_string(),
                })
                .map_err(|e| e.to_string())?
            {
                IpcPayload::Multipoint(m) => m,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.multipoint = Some(mp.clone());
        Ok(mp)
    }

    /// Desconecta un dispositivo Multipoint por dirección MAC.
    pub fn disconnect_multipoint_device(
        &mut self,
        address: &str,
    ) -> Result<MultipointState, String> {
        let mp = match &mut self.link {
            ActiveLink::Client { client, .. } => {
                let devices = client
                    .disconnect_multipoint_device(address)
                    .map_err(|e| e.to_string())?;
                let mut cur = self.last_state.multipoint.clone().unwrap_or_default();
                cur.devices = devices;
                cur
            }
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::DisconnectMultipointDevice {
                    address: address.to_string(),
                })
                .map_err(|e| e.to_string())?
            {
                IpcPayload::Multipoint(m) => m,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state.multipoint = Some(mp.clone());
        Ok(mp)
    }

    /// Lista todos los perfiles JSON válidos almacenados en disco.
    pub fn list_profiles(&self) -> Result<Vec<Profile>, String> {
        self.profiles.list().map_err(|e| e.to_string())
    }

    /// Captura el estado actual del auricular y lo persiste como un perfil JSON v1.
    pub fn save_current_profile(
        &mut self,
        name: &str,
        description: Option<String>,
    ) -> Result<Profile, String> {
        let state = self.get_state(true)?;
        let mut profile = Profile::new(name);
        profile.description = description;
        profile.noise_control = state.noise_control;
        profile.eq = state.eq;
        profile.dsee = state.dsee;
        profile.speak_to_chat = state.speak_to_chat;
        profile.system = state.system;
        profile.multipoint_enabled = state.multipoint.and_then(|m| m.enabled);
        self.profiles.save(&profile).map_err(|e| e.to_string())?;
        Ok(profile)
    }

    /// Carga un perfil del almacén local y lo aplica íntegramente al auricular.
    pub fn apply_profile(&mut self, name: &str) -> Result<DeviceState, String> {
        let profile = self.profiles.load(name).map_err(|e| e.to_string())?;
        let state = match &mut self.link {
            ActiveLink::Client { client, info, .. } => client
                .apply_profile(&profile, info.clone())
                .map_err(|e| e.to_string())?,
            ActiveLink::Daemon { ipc, .. } => match ipc
                .request(IpcCommand::ApplyProfile(profile))
                .map_err(|e| e.to_string())?
            {
                IpcPayload::State(s) => s,
                other => return Err(format!("respuesta inesperada: {other:?}")),
            },
        };
        self.last_state = state.clone();
        Ok(state)
    }

    /// Elimina un perfil del almacén local.
    pub fn delete_profile(&self, name: &str) -> Result<(), String> {
        self.profiles.delete(name).map_err(|e| e.to_string())
    }

    /// Valida e importa un perfil a partir de una cadena JSON externa.
    pub fn import_profile_json(&self, json: &str) -> Result<Profile, String> {
        let profile = Profile::from_json_str(json).map_err(|e| e.to_string())?;
        self.profiles.save(&profile).map_err(|e| e.to_string())?;
        Ok(profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use xm6_core::{AdaptiveSensitivity, NoiseControlMode, SpeakToChatSensitivity, SpeakToChatTimeout};

    /// Crea un almacén temporal aislado para pruebas E2E del backend Tauri.
    fn temp_store(label: &str) -> ProfileStore {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        ProfileStore::new(std::env::temp_dir().join(format!("xm6-gui-e2e-{label}-{nanos}")))
    }

    /// Gate 4 E2E: valida todo el ciclo del backend GUI (ANC, EQ 10 bandas, DSEE, Speak-to-Chat,
    /// sistema, Multipoint, perfiles JSON y visor hexadecimal) contra `MockTransport`.
    #[test]
    fn gate4_gui_backend_e2e_against_mock_transport() {
        let store = temp_store("full");
        let store_dir = store.root().to_path_buf();
        let mut backend = AppBackend::new_mock(store);

        let conn = backend.connection_info();
        assert_eq!(conn.backend_kind, "mock");
        assert!(conn.connected);
        assert!(!conn.protocol_log_tail.is_empty());

        let ambient = NoiseControlState {
            mode: NoiseControlMode::Ambient,
            ambient_level: 15,
            focus_on_voice: true,
            auto_ambient: true,
            adaptive_sensitivity: AdaptiveSensitivity::High,
        };
        assert_eq!(backend.set_noise_control(ambient).unwrap(), ambient);

        let bands = [2, 1, 0, -1, 0, 1, 2, 2, 1, 0];
        let eq = backend.set_eq_bands(EqPreset::Custom1, bands).unwrap();
        assert_eq!(eq.preset, EqPreset::Custom1);
        assert_eq!(eq.bands_db, bands.to_vec());

        assert_eq!(backend.set_dsee(DseeMode::Off).unwrap(), DseeMode::Off);
        let stc = SpeakToChatState {
            enabled: true,
            sensitivity: SpeakToChatSensitivity::High,
            timeout: SpeakToChatTimeout::Short,
        };
        assert_eq!(backend.set_speak_to_chat(stc).unwrap(), stc);

        let sys = backend
            .set_auto_power_off(AutoPowerOffTimeout::After30Min)
            .unwrap();
        assert_eq!(sys.auto_power_off, Some(AutoPowerOffTimeout::After30Min));

        let mp = backend
            .switch_multipoint_device("AA:BB:CC:DD:EE:FF")
            .unwrap();
        assert!(mp
            .devices
            .iter()
            .any(|d| d.address == "AA:BB:CC:DD:EE:FF" && d.active_playback));

        // Guardar, modificar estado y reaplicar perfil JSON v1.
        let saved = backend
            .save_current_profile("gui_e2e", Some("Prueba Fase 4".into()))
            .unwrap();
        assert_eq!(saved.name, "gui_e2e");
        assert_eq!(backend.list_profiles().unwrap().len(), 1);

        backend.set_dsee(DseeMode::Auto).unwrap();
        let restored = backend.apply_profile("gui_e2e").unwrap();
        assert_eq!(restored.dsee, Some(DseeMode::Off));
        assert_eq!(restored.eq.unwrap().preset, EqPreset::Custom1);

        // Importar perfil JSON y eliminar.
        let imported = backend
            .import_profile_json(r#"{"schema_version":1,"name":"importado","dsee":"auto"}"#)
            .unwrap();
        assert_eq!(imported.name, "importado");
        backend.delete_profile("importado").unwrap();
        backend.delete_profile("gui_e2e").unwrap();
        assert!(backend.list_profiles().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&store_dir);
    }
}
