//! Sesión móvil en memoria sobre [`xm6_core::Xm6Client`] que habla el contrato JSON IPC v1.
//!
//! [`crate::MobileSession`] unifica la ejecución de comandos para Android (Kotlin/JNI), Tauri v2 Mobile
//! y consumidores C/Swift reutilizando exactamente [`xm6_core::IpcRequest`], [`xm6_core::IpcResponse`] e
//! [`xm6_core::IpcEventEnvelope`] sin requerir sockets ni pipes del sistema operativo.

use std::time::Duration;
use xm6_core::{
    BluetoothTransport, DaemonInfo, DeviceInfo, DeviceState, IpcCommand, IpcEventEnvelope,
    IpcPayload, IpcRequest, IpcResponse, MultipointState, SystemSettings, TransportError,
    Xm6Client, Xm6Error, IPC_PROTOCOL_VERSION,
};
use xm6_transport::{DynamicTransport, MockTransport};

/// Sesión autocontenida de control WH-1000XM6 pensada para integración móvil/FFI.
///
/// Mantiene un [`Xm6Client`], la caché en vivo del [`DeviceState`] y el contador de reconexiones,
/// atendiendo peticiones con el mismo contrato JSON v1 que el daemon `xm6d`.
pub struct MobileSession {
    client: Xm6Client<DynamicTransport>,
    target_label: String,
    connected: bool,
    has_connected_once: bool,
    reconnect_count: u64,
    device_info: DeviceInfo,
    cached_state: DeviceState,
}

impl MobileSession {
    /// Crea una sesión móvil conectada al simulador en memoria [`MockTransport`].
    pub fn new_mock() -> Self {
        Self::with_transport(Box::new(MockTransport::default()), "WH-1000XM6 (Simulated)")
    }

    /// Crea una sesión móvil sobre cualquier [`BluetoothTransport`] (p. ej. [`crate::CallbackTransport`] o puente JNI).
    pub fn with_transport(
        transport: Box<dyn BluetoothTransport>,
        target_label: impl Into<String>,
    ) -> Self {
        Self {
            client: Xm6Client::new(DynamicTransport(transport)),
            target_label: target_label.into(),
            connected: false,
            has_connected_once: false,
            reconnect_count: 0,
            device_info: DeviceInfo::default(),
            cached_state: DeviceState::default(),
        }
    }

    /// Garantiza que el transporte esté conectado y el handshake MDR v2 completado.
    fn ensure_connected(&mut self) -> Result<(), Xm6Error> {
        if self.connected && self.client.is_connected() {
            return Ok(());
        }
        let info = self.client.connect_and_init()?;
        if self.has_connected_once {
            self.reconnect_count += 1;
        }
        self.has_connected_once = true;
        self.connected = true;
        self.device_info = info.clone();
        self.cached_state = self.client.fetch_full_state(info);
        Ok(())
    }

    /// Procesa una cadena JSON con formato [`IpcRequest`] y devuelve siempre un JSON [`IpcResponse`].
    pub fn execute_json(&mut self, request_json: &str) -> String {
        let req: IpcRequest = match serde_json::from_str(request_json.trim()) {
            Ok(r) => r,
            Err(e) => {
                let resp = IpcResponse::err(0, "invalid_json", format!("malformed request: {e}"));
                return serialize_response(&resp);
            }
        };

        if req.version != IPC_PROTOCOL_VERSION {
            let resp = IpcResponse::err(
                req.id,
                "unsupported_version",
                format!(
                    "unsupported IPC version {} (library supports {})",
                    req.version, IPC_PROTOCOL_VERSION
                ),
            );
            return serialize_response(&resp);
        }

        let resp = self.execute_request(req.id, req.command);
        serialize_response(&resp)
    }

    /// Ejecuta un [`IpcCommand`] ya deserializado y construye su [`IpcResponse`].
    pub fn execute_request(&mut self, id: u64, command: IpcCommand) -> IpcResponse {
        match command {
            IpcCommand::Ping => return IpcResponse::ok(id, IpcPayload::Pong),
            IpcCommand::DaemonInfo => {
                return IpcResponse::ok(
                    id,
                    IpcPayload::DaemonInfo(DaemonInfo {
                        ipc_version: IPC_PROTOCOL_VERSION,
                        daemon_version: format!("xm6-mobile {}", env!("CARGO_PKG_VERSION")),
                        connected: self.connected && self.client.is_connected(),
                        target_label: self.target_label.clone(),
                        reconnect_count: self.reconnect_count,
                    }),
                );
            }
            IpcCommand::Shutdown => {
                self.connected = false;
                let _ = self.client.disconnect();
                return IpcResponse::ok(id, IpcPayload::ShuttingDown);
            }
            IpcCommand::SubscribeEvents => {
                return IpcResponse::ok(id, IpcPayload::Subscribed);
            }
            IpcCommand::GetState if self.connected => {
                return IpcResponse::ok(id, IpcPayload::State(self.cached_state.clone()));
            }
            _ => {}
        }

        if let Err(err) = self.ensure_connected() {
            return IpcResponse::err(id, map_error_code(&err), err.to_string());
        }

        let outcome = self.execute_connected(command);
        match outcome {
            Ok(payload) => IpcResponse::ok(id, payload),
            Err(err) => {
                if is_link_error(&err) {
                    self.connected = false;
                    let _ = self.client.disconnect();
                }
                IpcResponse::err(id, map_error_code(&err), err.to_string())
            }
        }
    }

    /// Despacha un comando que requiere enlace RFCOMM activo y sincroniza `cached_state`.
    fn execute_connected(&mut self, command: IpcCommand) -> Result<IpcPayload, Xm6Error> {
        match command {
            IpcCommand::GetState => Ok(IpcPayload::State(self.cached_state.clone())),
            IpcCommand::RefreshState => {
                let state = self.client.fetch_full_state(self.device_info.clone());
                self.cached_state = state.clone();
                Ok(IpcPayload::State(state))
            }
            IpcCommand::SetNoiseControl(nc) => self.client.set_noise_control(nc).map(|updated| {
                self.cached_state.noise_control = Some(updated);
                IpcPayload::NoiseControl(updated)
            }),
            IpcCommand::SetEqPreset(preset) => self.client.set_eq_preset(preset).map(|updated| {
                self.cached_state.eq = Some(updated.clone());
                IpcPayload::Eq(updated)
            }),
            IpcCommand::SetEqBands { preset, bands_db } => {
                self.client.set_eq_bands(preset, &bands_db).map(|updated| {
                    self.cached_state.eq = Some(updated.clone());
                    IpcPayload::Eq(updated)
                })
            }
            IpcCommand::SetDsee(mode) => self.client.set_dsee(mode).map(|updated| {
                self.cached_state.dsee = Some(updated);
                IpcPayload::Dsee(updated)
            }),
            IpcCommand::SetSpeakToChat(stc) => self.client.set_speak_to_chat(stc).map(|updated| {
                self.cached_state.speak_to_chat = Some(updated);
                IpcPayload::SpeakToChat(updated)
            }),
            IpcCommand::SetPauseWhenTakenOff(en) => self
                .client
                .set_pause_when_taken_off(en)
                .map(|v| IpcPayload::System(self.update_system(|s| s.pause_when_taken_off = Some(v)))),
            IpcCommand::SetAutoPowerOff(apo) => self
                .client
                .set_auto_power_off(apo)
                .map(|v| IpcPayload::System(self.update_system(|s| s.auto_power_off = Some(v)))),
            IpcCommand::SetTouchPanel(en) => self
                .client
                .set_touch_panel(en)
                .map(|v| IpcPayload::System(self.update_system(|s| s.touch_panel_enabled = Some(v)))),
            IpcCommand::SetSidetone(en) => self
                .client
                .set_sidetone(en)
                .map(|v| IpcPayload::System(self.update_system(|s| s.sidetone_enabled = Some(v)))),
            IpcCommand::SetMultipointEnabled(en) => self
                .client
                .set_multipoint_enabled(en)
                .map(|v| IpcPayload::Multipoint(self.update_multipoint(|m| m.enabled = Some(v)))),
            IpcCommand::SwitchMultipointDevice { address } => self
                .client
                .switch_multipoint_device(&address)
                .map(|devs| IpcPayload::Multipoint(self.update_multipoint(|m| m.devices = devs))),
            IpcCommand::DisconnectMultipointDevice { address } => self
                .client
                .disconnect_multipoint_device(&address)
                .map(|devs| IpcPayload::Multipoint(self.update_multipoint(|m| m.devices = devs))),
            IpcCommand::ApplyProfile(profile) => self
                .client
                .apply_profile(&profile, self.device_info.clone())
                .map(|state| {
                    self.cached_state = state.clone();
                    IpcPayload::State(state)
                }),
            IpcCommand::Ping
            | IpcCommand::DaemonInfo
            | IpcCommand::SubscribeEvents
            | IpcCommand::Shutdown => unreachable!(),
        }
    }

    /// Espera hasta `timeout_ms` por un evento espontáneo del auricular y devuelve su sobre JSON.
    ///
    /// Devuelve `None` si no hay eventos pendientes al expirar el tiempo o si la sesión está desconectada.
    pub fn poll_event_json(&mut self, timeout_ms: u32) -> Option<String> {
        if !self.connected {
            return None;
        }
        match self.client.poll_event(Duration::from_millis(u64::from(timeout_ms))) {
            Ok(Some(ev)) => {
                let env = IpcEventEnvelope::new(ev);
                serde_json::to_string(&env).ok()
            }
            Ok(None) => None,
            Err(err) => {
                if is_link_error(&err) {
                    self.connected = false;
                    let _ = self.client.disconnect();
                    let env = IpcEventEnvelope::new(xm6_core::ProtocolEvent::ConnectionStateChanged {
                        connected: false,
                        reason: Some(err.to_string()),
                    });
                    return serde_json::to_string(&env).ok();
                }
                None
            }
        }
    }

    /// Actualiza parcialmente `cached_state.system` sin inventar valores por defecto en campos `None`.
    fn update_system(&mut self, mutate: impl FnOnce(&mut SystemSettings)) -> SystemSettings {
        let mut sys = self.cached_state.system.unwrap_or_else(SystemSettings::empty);
        mutate(&mut sys);
        self.cached_state.system = Some(sys);
        sys
    }

    /// Actualiza parcialmente `cached_state.multipoint`.
    fn update_multipoint(&mut self, mutate: impl FnOnce(&mut MultipointState)) -> MultipointState {
        let mut mp = self.cached_state.multipoint.clone().unwrap_or_default();
        mutate(&mut mp);
        self.cached_state.multipoint = Some(mp.clone());
        mp
    }
}

/// Serializa un [`IpcResponse`] a JSON compacto con respaldo seguro en caso de error inesperado.
fn serialize_response(resp: &IpcResponse) -> String {
    serde_json::to_string(resp).unwrap_or_else(|_| {
        r#"{"version":1,"id":0,"status":"err","error":{"code":"protocol_error","message":"serialization failed"}}"#
            .to_string()
    })
}

/// Determina si un error indica pérdida del enlace RFCOMM.
fn is_link_error(err: &Xm6Error) -> bool {
    matches!(
        err,
        Xm6Error::Transport(
            TransportError::Disconnected
                | TransportError::NotConnected
                | TransportError::Io(_)
                | TransportError::ConnectionFailed(_)
        )
    )
}

/// Mapea un [`Xm6Error`] a su código estable en el contrato IPC/FFI v1.
fn map_error_code(err: &Xm6Error) -> &'static str {
    match err {
        Xm6Error::InvalidParameter(_) => "invalid_parameter",
        Xm6Error::DeviceRejected(_) => "device_rejected",
        Xm6Error::Timeout(_) | Xm6Error::Transport(TransportError::Timeout) => "timeout",
        Xm6Error::Transport(
            TransportError::NotConnected
            | TransportError::Disconnected
            | TransportError::ConnectionFailed(_),
        ) => "not_connected",
        _ => "protocol_error",
    }
}
