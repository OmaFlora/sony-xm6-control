//! Simulador en memoria de unos auriculares Sony WH-1000XM6 sobre tramas MDR v2 reales.
//!
//! Implementa [`BluetoothTransport`] mediante [`MockTransport`] y permite inyectar caídas
//! de enlace, cambios de disponibilidad y notificaciones asíncronas desde otro hilo con
//! [`MockController`]. Todo el tráfico pasa por el mismo entramado binario (`Frame::encode` /
//! `FrameStreamDecoder`), ACKs Stop-and-Wait y payloads de Tabla 1 (`0x0C`) y Tabla 2 (`0x0E`)
//! que el transporte real.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use xm6_core::commands::{self, opcode, subtype, table2_opcode};
use xm6_core::frame::{DataType, Frame, FrameStreamDecoder, XM6_DEFAULT_RFCOMM_CHANNEL};
use xm6_core::transport::{BluetoothDeviceInfo, BluetoothTransport};
use xm6_core::types::{
    AutoPowerOffTimeout, BatteryState, DseeMode, EqPreset, EqState, MultipointDevice,
    NoiseControlState, SpeakToChatSensitivity, SpeakToChatState, SpeakToChatTimeout,
    SystemSettings, XM6_EQ_RAW_OFFSET,
};
use xm6_core::TransportError;

/// Estado interno virtual mantenido por el simulador Sony WH-1000XM6.
#[derive(Debug, Clone)]
pub struct MockHeadsetState {
    /// Nombre de modelo reportado en `CONNECT_RET_DEVICE_INFO`.
    pub model_name: String,
    /// Versión de firmware reportada por el simulador.
    pub firmware_version: String,
    /// Nivel de batería y estado de carga simulados.
    pub battery: BatteryState,
    /// Configuración activa de control de ruido (ANC / Ambiente / Off).
    pub noise_control: NoiseControlState,
    /// Preset y 10 bandas activas del ecualizador.
    pub eq: EqState,
    /// Modo activo de DSEE Extreme.
    pub dsee: DseeMode,
    /// Estado completo de Speak-to-Chat.
    pub speak_to_chat: SpeakToChatState,
    /// Ajustes de sistema simulados (wear-pause, auto-off, táctil, sidetone).
    pub system: SystemSettings,
    /// Interruptor de Multipoint (Tabla 1 slot `0x03`).
    pub multipoint_enabled: bool,
    /// Lista de dispositivos emparejados/conectados Multipoint (Tabla 2 `0x0E`).
    pub multipoint_devices: Vec<MultipointDevice>,
}

impl Default for MockHeadsetState {
    fn default() -> Self {
        Self {
            model_name: "WH-1000XM6".to_string(),
            firmware_version: "3.1.5-sim".to_string(),
            battery: BatteryState {
                level: 84,
                charging: false,
            },
            noise_control: NoiseControlState::default(),
            eq: EqState {
                preset: EqPreset::Custom,
                bands_db: vec![1, 0, -1, 0, 1, 2, 1, 0, 1, 2],
            },
            dsee: DseeMode::Auto,
            speak_to_chat: SpeakToChatState::default(),
            system: SystemSettings::default(),
            multipoint_enabled: true,
            multipoint_devices: vec![
                MultipointDevice {
                    address: "11:22:33:44:55:66".to_string(),
                    name: "Linux Workstation".to_string(),
                    connected: true,
                    active_playback: true,
                },
                MultipointDevice {
                    address: "AA:BB:CC:DD:EE:FF".to_string(),
                    name: "Android Phone".to_string(),
                    connected: true,
                    active_playback: false,
                },
                MultipointDevice {
                    address: "77:88:99:AA:BB:CC".to_string(),
                    name: "Tablet".to_string(),
                    connected: false,
                    active_playback: false,
                },
            ],
        }
    }
}

/// Estado compartido protegido por `Mutex` entre [`MockTransport`] y [`MockController`].
struct MockShared {
    connected: bool,
    reachable: bool,
    drop_pending: bool,
    connect_attempts: u64,
    state: MockHeadsetState,
    rx_decoder: FrameStreamDecoder,
    tx_to_host: VecDeque<u8>,
    device_seq: u8,
}

impl MockShared {
    /// Inicializa la máquina de estados del simulador desconectada pero alcanzable.
    fn new(state: MockHeadsetState) -> Self {
        Self {
            connected: false,
            reachable: true,
            drop_pending: false,
            connect_attempts: 0,
            state,
            rx_decoder: FrameStreamDecoder::new(),
            tx_to_host: VecDeque::new(),
            device_seq: 0,
        }
    }

    /// Verifica si el enlace virtual sigue activo, consumiendo cualquier desconexión forzada pendiente.
    fn ensure_connected(&mut self) -> Result<(), TransportError> {
        if self.drop_pending {
            self.drop_pending = false;
            self.connected = false;
            return Err(TransportError::Disconnected);
        }
        if !self.connected {
            return Err(TransportError::NotConnected);
        }
        Ok(())
    }

    /// Codifica y encola los bytes de una trama hacia el host en `tx_to_host`.
    fn enqueue_frame(&mut self, frame: &Frame) {
        self.tx_to_host.extend(frame.encode());
    }

    /// Construye una trama de datos del dispositivo alternando `device_seq` (`0 <-> 1`) y la encola.
    fn enqueue_data_frame(&mut self, data_type: DataType, payload: Vec<u8>) {
        let frame = Frame::new(data_type, self.device_seq, payload);
        self.device_seq = 1 - self.device_seq;
        self.enqueue_frame(&frame);
    }

    /// Despacha una trama recibida desde el host: responde con `ACK(1 - seq)` y delega por dominio.
    fn handle_host_frame(&mut self, frame: Frame) {
        if frame.data_type == DataType::Ack {
            return;
        }

        // Every valid host data frame is acknowledged with `1 - seq`.
        self.enqueue_frame(&Frame::ack(1 - (frame.seq & 0x01)));

        let payload = &frame.payload;
        if payload.is_empty() {
            return;
        }

        if frame.data_type == DataType::DataMdrNo2 {
            self.handle_table2_payload(payload);
            return;
        }

        if !self.handle_handshake_or_power(payload)
            && !self.handle_audio_and_noise(payload)
        {
            self.handle_system(payload);
        }
    }

    /// Atiende opcodes de handshake, metadatos del dispositivo, batería y apagado automático.
    fn handle_handshake_or_power(&mut self, payload: &[u8]) -> bool {
        match payload[0] {
            opcode::CONNECT_GET_PROTOCOL_INFO => {
                self.enqueue_data_frame(
                    DataType::DataMdr,
                    vec![opcode::CONNECT_RET_PROTOCOL_INFO, 0x00, 0x02, 0x00],
                );
            }
            opcode::CONNECT_GET_SUPPORT_FUNCTION => {
                self.enqueue_data_frame(
                    DataType::DataMdr,
                    vec![opcode::CONNECT_RET_SUPPORT_FUNCTION, 0x00, 0x01],
                );
            }
            opcode::CONNECT_GET_DEVICE_INFO => {
                let st = payload.get(1).copied().unwrap_or(0);
                let text = match st {
                    subtype::DEVICE_INFO_MODEL_NAME => self.state.model_name.as_bytes(),
                    subtype::DEVICE_INFO_FW_VERSION => self.state.firmware_version.as_bytes(),
                    _ => b"",
                };
                let mut reply = vec![opcode::CONNECT_RET_DEVICE_INFO, st, text.len() as u8];
                reply.extend_from_slice(text);
                self.enqueue_data_frame(DataType::DataMdr, reply);
            }
            opcode::BATTERY_GET_STATUS => {
                self.enqueue_data_frame(
                    DataType::DataMdr,
                    vec![
                        opcode::BATTERY_RET_STATUS,
                        subtype::BATTERY_SINGLE,
                        self.state.battery.level,
                        u8::from(self.state.battery.charging),
                    ],
                );
            }
            opcode::POWER_GET_PARAM if payload.get(1) == Some(&subtype::POWER_AUTO_OFF) => {
                let apo = self
                    .state
                    .system
                    .auto_power_off
                    .unwrap_or(AutoPowerOffTimeout::Off);
                let (en, elem) = apo.to_wire();
                self.enqueue_data_frame(
                    DataType::DataMdr,
                    vec![opcode::POWER_RET_PARAM, subtype::POWER_AUTO_OFF, en, elem],
                );
            }
            opcode::POWER_SET_PARAM
                if payload.len() >= 4 && payload[1] == subtype::POWER_AUTO_OFF =>
            {
                self.state.system.auto_power_off =
                    Some(AutoPowerOffTimeout::from_wire(payload[2], payload[3]));
            }
            _ => return false,
        }
        true
    }

    /// Atiende opcodes de control de ruido (ANC/Ambiente), ecualizador de 10 bandas y DSEE Extreme.
    fn handle_audio_and_noise(&mut self, payload: &[u8]) -> bool {
        match payload[0] {
            opcode::NCASM_GET_PARAM => {
                if let Ok(mut bytes) = commands::build_set_noise_control(self.state.noise_control) {
                    bytes[0] = opcode::NCASM_RET_PARAM;
                    self.enqueue_data_frame(DataType::DataMdr, bytes);
                }
            }
            opcode::NCASM_SET_PARAM => {
                let mut pseudo_ret = payload.to_vec();
                pseudo_ret[0] = opcode::NCASM_RET_PARAM;
                if let Ok(new_nc) = commands::parse_noise_control(&pseudo_ret) {
                    self.state.noise_control = new_nc;
                    if let Ok(mut ntfy) = commands::build_set_noise_control(new_nc) {
                        ntfy[0] = opcode::NCASM_NTFY_PARAM;
                        self.enqueue_data_frame(DataType::DataMdr, ntfy);
                    }
                }
            }
            opcode::EQ_GET_CAPABILITY => {
                let reply = vec![
                    opcode::EQ_RET_CAPABILITY,
                    0x04,
                    0x0A,
                    0x0D,
                    0x08,
                    EqPreset::Off.to_wire(),
                    0x00,
                    EqPreset::Heavy.to_wire(),
                    0x00,
                    EqPreset::Clear.to_wire(),
                    0x00,
                    EqPreset::Hard.to_wire(),
                    0x00,
                    EqPreset::Soft.to_wire(),
                    0x00,
                    EqPreset::Custom.to_wire(),
                    0x00,
                    EqPreset::Custom1.to_wire(),
                    0x00,
                    EqPreset::Custom2.to_wire(),
                    0x00,
                ];
                self.enqueue_data_frame(DataType::DataMdr, reply);
            }
            opcode::EQ_GET_PARAM => {
                let mut reply = vec![
                    opcode::EQ_RET_PARAM,
                    subtype::EQ_PRESET_BANDS,
                    self.state.eq.preset.to_wire(),
                    self.state.eq.bands_db.len() as u8,
                ];
                for &db in &self.state.eq.bands_db {
                    reply.push((db + XM6_EQ_RAW_OFFSET) as u8);
                }
                self.enqueue_data_frame(DataType::DataMdr, reply);
            }
            opcode::EQ_SET_PARAM if payload.len() >= 4 => {
                let preset = EqPreset::from_wire(payload[2]);
                let count = payload[3] as usize;
                let mut changed = false;
                if count == 0 {
                    self.state.eq.preset = preset;
                    changed = true;
                } else if count == 10 && preset.is_editable() && payload.len() >= 14 {
                    self.state.eq.preset = preset;
                    self.state.eq.bands_db = payload[4..14]
                        .iter()
                        .map(|&raw| raw.min(12) as i8 - XM6_EQ_RAW_OFFSET)
                        .collect();
                    changed = true;
                }
                if changed {
                    let mut ntfy = vec![
                        opcode::EQ_NTFY_PARAM,
                        subtype::EQ_PRESET_BANDS,
                        self.state.eq.preset.to_wire(),
                        self.state.eq.bands_db.len() as u8,
                    ];
                    for &db in &self.state.eq.bands_db {
                        ntfy.push((db + XM6_EQ_RAW_OFFSET) as u8);
                    }
                    self.enqueue_data_frame(DataType::DataMdr, ntfy);
                }
            }
            opcode::AUDIO_GET_PARAM => {
                self.enqueue_data_frame(
                    DataType::DataMdr,
                    vec![
                        opcode::AUDIO_RET_PARAM,
                        subtype::AUDIO_DSEE,
                        self.state.dsee.to_wire(),
                    ],
                );
            }
            opcode::AUDIO_SET_PARAM
                if payload.len() >= 3 && payload[1] == subtype::AUDIO_DSEE =>
            {
                self.state.dsee = DseeMode::from_wire(payload[2]);
            }
            _ => return false,
        }
        true
    }

    /// Atiende opcodes de Speak-to-Chat, detección de uso, panel táctil, sidetone y toggle Multipoint.
    ///
    /// Respeta `OnOffSettingValue` invertido de Sony MDR v2 (`0x00 = ON`, `0x01 = OFF`).
    fn handle_system(&mut self, payload: &[u8]) {
        let on_off_byte = |b: bool| if b { 0x00 } else { 0x01 };
        match payload[0] {
            opcode::SYSTEM_GET_PARAM => match payload.get(1).copied() {
                Some(subtype::SYSTEM_SPEAK_TO_CHAT) => {
                    self.enqueue_data_frame(
                        DataType::DataMdr,
                        vec![
                            opcode::SYSTEM_RET_PARAM,
                            subtype::SYSTEM_SPEAK_TO_CHAT,
                            on_off_byte(self.state.speak_to_chat.enabled),
                            0x01,
                        ],
                    );
                }
                Some(subtype::SYSTEM_PAUSE_WHEN_TAKEN_OFF) => {
                    let val = self.state.system.pause_when_taken_off.unwrap_or(false);
                    self.enqueue_data_frame(
                        DataType::DataMdr,
                        vec![
                            opcode::SYSTEM_RET_PARAM,
                            subtype::SYSTEM_PAUSE_WHEN_TAKEN_OFF,
                            on_off_byte(val),
                        ],
                    );
                }
                _ => {}
            },
            opcode::SYSTEM_SET_PARAM if payload.len() >= 3 => match payload[1] {
                subtype::SYSTEM_SPEAK_TO_CHAT => {
                    self.state.speak_to_chat.enabled = payload[2] == 0x00;
                }
                subtype::SYSTEM_PAUSE_WHEN_TAKEN_OFF => {
                    self.state.system.pause_when_taken_off = Some(payload[2] == 0x00);
                }
                _ => {}
            },
            opcode::SYSTEM_GET_EXT_PARAM
                if payload.get(1) == Some(&subtype::SYSTEM_SPEAK_TO_CHAT) =>
            {
                self.enqueue_data_frame(
                    DataType::DataMdr,
                    vec![
                        opcode::SYSTEM_RET_EXT_PARAM,
                        subtype::SYSTEM_SPEAK_TO_CHAT,
                        self.state.speak_to_chat.sensitivity.to_wire(),
                        self.state.speak_to_chat.timeout.to_wire(),
                    ],
                );
            }
            opcode::SYSTEM_SET_EXT_PARAM
                if payload.len() >= 4 && payload[1] == subtype::SYSTEM_SPEAK_TO_CHAT =>
            {
                self.state.speak_to_chat.sensitivity =
                    SpeakToChatSensitivity::from_wire(payload[2]);
                self.state.speak_to_chat.timeout = SpeakToChatTimeout::from_wire(payload[3]);
            }
            opcode::SYSTEM_EXT_GET_PARAM if payload.len() >= 2 => {
                let slot = payload[1];
                let val = match slot {
                    subtype::SLOT_TOUCH_PANEL => {
                        self.state.system.touch_panel_enabled.unwrap_or(true)
                    }
                    subtype::SLOT_SIDETONE => self.state.system.sidetone_enabled.unwrap_or(false),
                    subtype::SLOT_MULTIPOINT_MODE => self.state.multipoint_enabled,
                    _ => false,
                };
                self.enqueue_data_frame(
                    DataType::DataMdr,
                    vec![opcode::SYSTEM_EXT_RET_PARAM, slot, 0x00, on_off_byte(val)],
                );
            }
            opcode::SYSTEM_EXT_SET_PARAM if payload.len() >= 4 => {
                let enabled = payload[3] == 0x00;
                match payload[1] {
                    subtype::SLOT_TOUCH_PANEL => {
                        self.state.system.touch_panel_enabled = Some(enabled);
                    }
                    subtype::SLOT_SIDETONE => {
                        self.state.system.sidetone_enabled = Some(enabled);
                    }
                    subtype::SLOT_MULTIPOINT_MODE => {
                        self.state.multipoint_enabled = enabled;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Atiende opcodes de Tabla 2 (`DataMdrNo2`, `0x0E`) para listar, conmutar o desconectar hosts Multipoint.
    fn handle_table2_payload(&mut self, payload: &[u8]) {
        match payload[0] {
            table2_opcode::MULTIPOINT_GET_DEVICES => {
                let reply = commands::encode_multipoint_devices_payload(
                    table2_opcode::MULTIPOINT_RET_DEVICES,
                    &self.state.multipoint_devices,
                );
                self.enqueue_data_frame(DataType::DataMdrNo2, reply);
            }
            table2_opcode::MULTIPOINT_SET_DEVICE if payload.len() >= 2 => match payload[1] {
                subtype::MULTIPOINT_ACTION_SWITCH if payload.len() >= 19 => {
                    let target_mac = String::from_utf8_lossy(&payload[2..19]).to_ascii_uppercase();
                    for dev in &mut self.state.multipoint_devices {
                        if dev.address.eq_ignore_ascii_case(&target_mac) {
                            dev.connected = true;
                            dev.active_playback = true;
                        } else {
                            dev.active_playback = false;
                        }
                    }
                }
                subtype::MULTIPOINT_DEVICE_LIST
                    if payload.len() >= 20
                        && payload[2] == subtype::MULTIPOINT_CONNECTIVITY_DISCONNECT =>
                {
                    let target_mac = String::from_utf8_lossy(&payload[3..20]).to_ascii_uppercase();
                    for dev in &mut self.state.multipoint_devices {
                        if dev.address.eq_ignore_ascii_case(&target_mac) {
                            dev.connected = false;
                            dev.active_playback = false;
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

/// Controlador thread-safe para inyectar desconexiones, disponibilidad y eventos en un [`MockTransport`].
#[derive(Clone)]
pub struct MockController {
    shared: Arc<Mutex<MockShared>>,
}

impl MockController {
    /// Simula una caída abrupta del enlace Bluetooth RFCOMM en la siguiente operación de E/S.
    pub fn force_disconnect(&self) {
        let mut g = self.shared.lock().unwrap();
        g.drop_pending = true;
        g.connected = false;
    }

    /// Controla si `connect()` tendrá éxito o devolverá `ConnectionFailed` (útil para probar backoff).
    pub fn set_reachable(&self, reachable: bool) {
        let mut g = self.shared.lock().unwrap();
        g.reachable = reachable;
    }

    /// Inyecta una notificación asíncrona (Tabla 1 o Tabla 2) originada en los auriculares virtuales.
    pub fn push_notification(&self, data_type: DataType, payload: Vec<u8>) {
        let mut g = self.shared.lock().unwrap();
        g.enqueue_data_frame(data_type, payload);
    }

    /// Devuelve cuántas veces se ha invocado `connect()` sobre el transporte simulado.
    pub fn connect_attempts(&self) -> u64 {
        self.shared.lock().unwrap().connect_attempts
    }

    /// Devuelve una copia instantánea del [`MockHeadsetState`] actual para aserciones en tests.
    pub fn snapshot_state(&self) -> MockHeadsetState {
        self.shared.lock().unwrap().state.clone()
    }
}

/// Simulador en memoria de Sony WH-1000XM6 que habla tramas reales MDR v2 de Tabla 1 y Tabla 2.
pub struct MockTransport {
    shared: Arc<Mutex<MockShared>>,
}

impl Default for MockTransport {
    fn default() -> Self {
        Self::new(MockHeadsetState::default())
    }
}

impl MockTransport {
    /// Crea un transporte simulado con el estado inicial proporcionado.
    pub fn new(state: MockHeadsetState) -> Self {
        Self {
            shared: Arc::new(Mutex::new(MockShared::new(state))),
        }
    }

    /// Crea un par `(MockTransport, MockController)` compartiendo el mismo estado virtual.
    pub fn with_controller(state: MockHeadsetState) -> (Self, MockController) {
        let shared = Arc::new(Mutex::new(MockShared::new(state)));
        (
            Self {
                shared: Arc::clone(&shared),
            },
            MockController { shared },
        )
    }

    /// Obtiene un [`MockController`] adicional conectado al mismo simulador.
    pub fn controller(&self) -> MockController {
        MockController {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Devuelve la ficha de dispositivo ficticia mostrada por `xm6 --mock scan`.
    pub fn simulated_device_info() -> BluetoothDeviceInfo {
        BluetoothDeviceInfo {
            name: "WH-1000XM6 (Simulated)".to_string(),
            address: "00:11:22:33:44:66".to_string(),
            connected: true,
            supports_mdr_v2: true,
            supports_mdr_v1: false,
            rfcomm_channel: Some(XM6_DEFAULT_RFCOMM_CHANNEL),
        }
    }

    /// Devuelve una copia del estado virtual actual del simulador.
    pub fn state(&self) -> MockHeadsetState {
        self.shared.lock().unwrap().state.clone()
    }

    /// Inyecta una notificación asíncrona de Tabla 1 (`DataMdr`, p. ej. botón físico o batería).
    pub fn push_notification(&mut self, payload: Vec<u8>) {
        self.shared
            .lock()
            .unwrap()
            .enqueue_data_frame(DataType::DataMdr, payload);
    }

    /// Inyecta una notificación asíncrona de Tabla 2 (`DataMdrNo2`, p. ej. cambio de host Multipoint).
    pub fn push_table2_notification(&mut self, payload: Vec<u8>) {
        self.shared
            .lock()
            .unwrap()
            .enqueue_data_frame(DataType::DataMdrNo2, payload);
    }
}

impl BluetoothTransport for MockTransport {
    fn connect(&mut self) -> Result<(), TransportError> {
        let mut g = self.shared.lock().unwrap();
        g.connect_attempts += 1;
        if !g.reachable {
            return Err(TransportError::ConnectionFailed(
                "simulated headset unreachable".into(),
            ));
        }
        g.connected = true;
        g.drop_pending = false;
        g.device_seq = 0;
        Ok(())
    }

    fn disconnect(&mut self) -> Result<(), TransportError> {
        let mut g = self.shared.lock().unwrap();
        g.connected = false;
        g.tx_to_host.clear();
        Ok(())
    }

    fn is_connected(&self) -> bool {
        let g = self.shared.lock().unwrap();
        g.connected && !g.drop_pending
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), TransportError> {
        let mut g = self.shared.lock().unwrap();
        g.ensure_connected()?;
        let frames: Vec<Frame> = g
            .rx_decoder
            .push(data)
            .into_iter()
            .flatten()
            .map(|(f, _)| f)
            .collect();
        for frame in frames {
            g.handle_host_frame(frame);
        }
        Ok(())
    }

    fn read_timeout(&mut self, buf: &mut [u8], _timeout: Duration) -> Result<usize, TransportError> {
        let mut g = self.shared.lock().unwrap();
        g.ensure_connected()?;
        if g.tx_to_host.is_empty() {
            return Err(TransportError::Timeout);
        }
        let n = buf.len().min(g.tx_to_host.len());
        for slot in buf.iter_mut().take(n) {
            *slot = g.tx_to_host.pop_front().unwrap();
        }
        Ok(n)
    }
}
