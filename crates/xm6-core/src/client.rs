//! Cliente de alto nivel Sony MDR v2 sobre cualquier [`BluetoothTransport`].
//!
//! [`Xm6Client`] encapsula el ciclo completo de comunicación con unos Sony WH-1000XM6:
//! - Handshake obligatorio (`[0x00, 0x00]` seguido de `[0x06, 0x00]`) y lectura de metadatos.
//! - Motor unificado Stop-and-Wait ARQ (`seq 0 <-> 1`) en `send_frame_internal` con
//!   acuses de recibo (`ACK` con `1 - seq`) automáticos hacia el auricular.
//! - Filtrado de respuestas por `(opcode, subtype)` para evitar falsos positivos en opcodes
//!   compartidos (`0xF7`, `0xD7`) y encolado de notificaciones asíncronas intercaladas.
//! - Guardia de seguridad [`commands::assert_safe_payload`] antes de cada transmisión.

use crate::commands::{self, opcode, subtype, table2_opcode};
use crate::error::{Result, TransportError, Xm6Error};
use crate::frame::{DataType, Frame, FrameStreamDecoder};
use crate::logger::{FrameDirection, NoopLogger, ProtocolLogger};
use crate::profile::Profile;
use crate::transport::BluetoothTransport;
use crate::types::{
    AutoPowerOffTimeout, BatteryState, DeviceInfo, DeviceState, DseeMode, EqCapabilities, EqPreset,
    EqState, MultipointDevice, MultipointState, NoiseControlState, ProtocolEvent,
    SpeakToChatSensitivity, SpeakToChatState, SpeakToChatTimeout, SystemSettings,
};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Tiempo máximo de espera por defecto para recibir un ACK o una respuesta de comando (1.5 s).
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_millis(1500);

/// Filtro de respuesta esperada en intercambios solicitud/respuesta Stop-and-Wait.
#[derive(Clone, Copy)]
struct ExpectedReply {
    /// Primer byte (`payload[0]`) esperado en la trama de retorno.
    opcode: u8,
    /// Segundo byte opcional (`payload[1]`) para desambiguar opcodes compartidos.
    subtype: Option<u8>,
}

/// Cliente de alto nivel para el protocolo Sony WH-1000XM6 MDR v2.
///
/// Implementa Stop-and-Wait ARQ bidireccional (`seq 0 <-> 1`), respuesta automática con
/// tramas `ACK` a cada trama de datos del auricular, guardias de seguridad en ejecución y
/// comandos tipados de Tabla 1 (`0x0C`) y Tabla 2 (`0x0E`).
pub struct Xm6Client<T: BluetoothTransport> {
    transport: T,
    decoder: FrameStreamDecoder,
    pending_frames: VecDeque<Frame>,
    pending_events: VecDeque<ProtocolEvent>,
    tx_seq: u8,
    timeout: Duration,
    logger: Arc<dyn ProtocolLogger>,
    initialized: bool,
}

impl<T: BluetoothTransport> Xm6Client<T> {
    /// Crea un nuevo cliente sobre el transporte `transport` con timeout por defecto y logger nulo.
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            decoder: FrameStreamDecoder::new(),
            pending_frames: VecDeque::new(),
            pending_events: VecDeque::new(),
            tx_seq: 0,
            timeout: DEFAULT_COMMAND_TIMEOUT,
            logger: Arc::new(NoopLogger),
            initialized: false,
        }
    }

    /// Asocia un [`ProtocolLogger`] para registrar todas las tramas TX/RX en hexadecimal.
    pub fn with_logger(mut self, logger: Arc<dyn ProtocolLogger>) -> Self {
        self.logger = logger;
        self
    }

    /// Configura el tiempo máximo de espera para cada comando Stop-and-Wait.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Devuelve una referencia inmutable al transporte RFCOMM subyacente.
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Devuelve una referencia mutable al transporte RFCOMM subyacente (útil en tests con mock).
    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Indica si el handshake MDR v2 finalizó correctamente y el transporte sigue abierto.
    pub fn is_connected(&self) -> bool {
        self.initialized && self.transport.is_connected()
    }

    /// Conecta el transporte RFCOMM (si aún no lo está) y ejecuta el handshake obligatorio MDR v2.
    ///
    /// Reinicia el número de secuencia (`tx_seq = 0`), limpia colas pendientes, envía
    /// `CONNECT_GET_PROTOCOL_INFO` (`[0x00, 0x00]`) y `CONNECT_GET_SUPPORT_FUNCTION` (`[0x06, 0x00]`),
    /// y consulta de forma opcional el nombre de modelo y la versión de firmware.
    pub fn connect_and_init(&mut self) -> Result<DeviceInfo> {
        if !self.transport.is_connected() {
            self.logger.log_note("Connecting RFCOMM transport...");
            self.transport.connect()?;
        }
        self.tx_seq = 0;
        self.decoder = FrameStreamDecoder::new();
        self.pending_frames.clear();
        self.pending_events.clear();

        // Mandatory WH-1000XM6 handshake: [0x00, 0x00] then [0x06, 0x00].
        self.logger.log_note("Running MDR v2 init handshake...");
        let proto_reply = self.send_and_expect(
            DataType::DataMdr,
            commands::build_get_protocol_info(),
            opcode::CONNECT_RET_PROTOCOL_INFO,
        )?;
        let protocol_version = commands::parse_protocol_info(&proto_reply).ok();

        let _ = self.send_and_expect(
            DataType::DataMdr,
            commands::build_get_support_function(),
            opcode::CONNECT_RET_SUPPORT_FUNCTION,
        )?;

        self.initialized = true;

        let model_name = self.query_device_info_string(subtype::DEVICE_INFO_MODEL_NAME);
        let firmware_version = self.query_device_info_string(subtype::DEVICE_INFO_FW_VERSION);

        Ok(DeviceInfo {
            model_name,
            firmware_version,
            protocol_version,
        })
    }

    /// Consulta una cadena de identificación (`DEVICE_INFO_MODEL_NAME` o `DEVICE_INFO_FW_VERSION`).
    fn query_device_info_string(&mut self, info_subtype: u8) -> Option<String> {
        self.send_and_expect_subtype(
            DataType::DataMdr,
            commands::build_get_device_info(info_subtype),
            opcode::CONNECT_RET_DEVICE_INFO,
            info_subtype,
        )
        .ok()
        .and_then(|p| commands::parse_device_info_string(&p, info_subtype).ok())
    }

    /// Marca el cliente como no inicializado y cierra limpiamente la conexión RFCOMM.
    pub fn disconnect(&mut self) -> Result<()> {
        self.initialized = false;
        self.transport.disconnect()?;
        Ok(())
    }

    /// Consulta el nivel de batería (`0..=100%`) y si está cargando.
    pub fn get_battery(&mut self) -> Result<BatteryState> {
        let reply = self.send_and_expect(
            DataType::DataMdr,
            commands::build_get_battery(),
            opcode::BATTERY_RET_STATUS,
        )?;
        commands::parse_battery(&reply)
    }

    /// Consulta la configuración activa de control de ruido (ANC / Sonido Ambiente / Off).
    pub fn get_noise_control(&mut self) -> Result<NoiseControlState> {
        let reply = self.send_and_expect_subtype(
            DataType::DataMdr,
            commands::build_get_noise_control(),
            opcode::NCASM_RET_PARAM,
            subtype::NCASM_XM6,
        )?;
        commands::parse_noise_control(&reply)
    }

    /// Aplica una nueva configuración de control de ruido y devuelve el estado confirmado por el auricular.
    ///
    /// El WH-1000XM6 emite normalmente una notificación `0x69 0x19` (`NCASM_NTFY_PARAM`) justo tras
    /// confirmar el `0x68 0x19`. Esperar brevemente esa notificación evita leer un estado obsoleto
    /// antes de que el DSP complete la transición ANC ↔ Sonido Ambiente; si no llega, relee con `0x66 0x19`.
    pub fn set_noise_control(&mut self, state: NoiseControlState) -> Result<NoiseControlState> {
        let payload = commands::build_set_noise_control(state)?;
        self.send_command_ack_only(DataType::DataMdr, payload)?;
        if let Some(confirmed) = self.wait_for_noise_control_notify(Duration::from_millis(200))? {
            return Ok(confirmed);
        }
        self.get_noise_control()
    }

    /// Espera brevemente una notificación `0x69 0x19` (`NCASM_NTFY_PARAM`) ya encolada o entrante.
    fn wait_for_noise_control_notify(
        &mut self,
        wait_window: Duration,
    ) -> Result<Option<NoiseControlState>> {
        // Primero revisa si llegó una notificación intercalada junto al ACK del comando SET.
        let mut latest_queued = None;
        let mut remaining_events = VecDeque::with_capacity(self.pending_events.len());
        while let Some(ev) = self.pending_events.pop_front() {
            if let ProtocolEvent::NoiseControl(nc) = ev {
                latest_queued = Some(nc);
            } else {
                remaining_events.push_back(ev);
            }
        }
        self.pending_events = remaining_events;
        if let Some(nc) = latest_queued {
            return Ok(Some(nc));
        }

        let deadline = Instant::now() + wait_window;
        let mut partial_state = None;

        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.read_next_frame(remaining) {
                Ok(frame) => {
                    if frame.data_type == DataType::Ack {
                        self.tx_seq = frame.seq & 0x01;
                        continue;
                    }
                    self.send_ack_for(&frame)?;
                    let is_ncasm_ntfy = frame.data_type == DataType::DataMdr
                        && frame.payload.first() == Some(&opcode::NCASM_NTFY_PARAM)
                        && frame.payload.get(1) == Some(&subtype::NCASM_XM6);
                    if is_ncasm_ntfy {
                        if let Ok(nc) = commands::parse_noise_control(&frame.payload) {
                            // `payload[2] == 0x00` indica `UNDER_CHANGING`; `0x01` indica `CHANGED`.
                            if frame.payload.get(2).copied().unwrap_or(0x01) != 0x00 {
                                return Ok(Some(nc));
                            }
                            partial_state = Some(nc);
                            continue;
                        }
                    }
                    self.pending_events
                        .push_back(commands::decode_event(frame.data_type, &frame.payload));
                }
                Err(Xm6Error::Transport(TransportError::Timeout)) => break,
                Err(err) => return Err(err),
            }
        }

        Ok(partial_state)
    }

    /// Consulta las capacidades del ecualizador (10 bandas, 13 pasos y presets soportados en XM6).
    pub fn get_eq_capability(&mut self) -> Result<EqCapabilities> {
        let reply = self.send_and_expect(
            DataType::DataMdr,
            commands::build_get_eq_capability(),
            opcode::EQ_RET_CAPABILITY,
        )?;
        commands::parse_eq_capability(&reply)
    }

    /// Consulta el preset activo y las ganancias de las 10 bandas del ecualizador.
    pub fn get_eq(&mut self) -> Result<EqState> {
        let reply = self.send_and_expect(
            DataType::DataMdr,
            commands::build_get_eq(),
            opcode::EQ_RET_PARAM,
        )?;
        commands::parse_eq(&reply)
    }

    /// Cambia el preset de ecualizador activo sin modificar bandas personalizadas y devuelve el estado leído.
    pub fn set_eq_preset(&mut self, preset: EqPreset) -> Result<EqState> {
        self.send_command_ack_only(DataType::DataMdr, commands::build_set_eq_preset(preset))?;
        if let Some(confirmed) = self.wait_for_eq_notify(Duration::from_millis(160))? {
            return Ok(confirmed);
        }
        self.get_eq()
    }

    /// Ajusta las 10 bandas de EQ (`-6..=+6` dB) en un preset editable (`Custom`, `Custom1` o `Custom2`).
    pub fn set_eq_bands(&mut self, preset: EqPreset, bands_db: &[i8; 10]) -> Result<EqState> {
        let payload = commands::build_set_eq_bands(preset, bands_db)?;
        self.send_command_ack_only(DataType::DataMdr, payload)?;
        if let Some(confirmed) = self.wait_for_eq_notify(Duration::from_millis(160))? {
            return Ok(confirmed);
        }
        self.get_eq()
    }

    /// Espera brevemente una notificación `0x59 0x00` (`EQ_NTFY_PARAM`) ya encolada o entrante.
    fn wait_for_eq_notify(&mut self, wait_window: Duration) -> Result<Option<EqState>> {
        let mut latest_queued = None;
        let mut remaining_events = VecDeque::with_capacity(self.pending_events.len());
        while let Some(ev) = self.pending_events.pop_front() {
            if let ProtocolEvent::Eq(eq) = ev {
                latest_queued = Some(eq);
            } else {
                remaining_events.push_back(ev);
            }
        }
        self.pending_events = remaining_events;
        if let Some(eq) = latest_queued {
            return Ok(Some(eq));
        }

        let deadline = Instant::now() + wait_window;
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.read_next_frame(remaining) {
                Ok(frame) => {
                    if frame.data_type == DataType::Ack {
                        self.tx_seq = frame.seq & 0x01;
                        continue;
                    }
                    self.send_ack_for(&frame)?;
                    if frame.data_type == DataType::DataMdr
                        && frame.payload.first() == Some(&opcode::EQ_NTFY_PARAM)
                    {
                        if let Ok(eq) = commands::parse_eq(&frame.payload) {
                            return Ok(Some(eq));
                        }
                    }
                    self.pending_events
                        .push_back(commands::decode_event(frame.data_type, &frame.payload));
                }
                Err(Xm6Error::Transport(TransportError::Timeout)) => break,
                Err(err) => return Err(err),
            }
        }
        Ok(None)
    }

    /// Consulta el modo actual de DSEE Extreme (`Off` o `Auto`).
    pub fn get_dsee(&mut self) -> Result<DseeMode> {
        let reply = self.send_and_expect_subtype(
            DataType::DataMdr,
            commands::build_get_dsee(),
            opcode::AUDIO_RET_PARAM,
            subtype::AUDIO_DSEE,
        )?;
        commands::parse_dsee(&reply)
    }

    /// Cambia el modo de DSEE Extreme y relee el estado confirmado por el auricular.
    pub fn set_dsee(&mut self, mode: DseeMode) -> Result<DseeMode> {
        self.send_command_ack_only(DataType::DataMdr, commands::build_set_dsee(mode))?;
        self.get_dsee()
    }

    // --- Speak-to-Chat ---

    /// Consulta el estado completo de Speak-to-Chat (interruptor + sensibilidad y tiempo de cierre).
    ///
    /// Si el firmware no responde al comando extendido (`0xFA 0x0C`), conserva `Auto`/`Standard`
    /// como respaldo sin fallar la consulta principal.
    pub fn get_speak_to_chat(&mut self) -> Result<SpeakToChatState> {
        let enabled_reply = self.send_and_expect_subtype(
            DataType::DataMdr,
            commands::build_get_speak_to_chat_enabled(),
            opcode::SYSTEM_RET_PARAM,
            subtype::SYSTEM_SPEAK_TO_CHAT,
        )?;
        let enabled = commands::parse_speak_to_chat_enabled(&enabled_reply)?;

        let (sensitivity, timeout) = self
            .send_and_expect_subtype(
                DataType::DataMdr,
                commands::build_get_speak_to_chat_config(),
                opcode::SYSTEM_RET_EXT_PARAM,
                subtype::SYSTEM_SPEAK_TO_CHAT,
            )
            .ok()
            .and_then(|p| commands::parse_speak_to_chat_config(&p).ok())
            .unwrap_or((SpeakToChatSensitivity::Auto, SpeakToChatTimeout::Standard));

        Ok(SpeakToChatState {
            enabled,
            sensitivity,
            timeout,
        })
    }

    /// Configura activación, sensibilidad y cierre automático de Speak-to-Chat, y relee el resultado.
    pub fn set_speak_to_chat(&mut self, state: SpeakToChatState) -> Result<SpeakToChatState> {
        self.send_command_ack_only(
            DataType::DataMdr,
            commands::build_set_speak_to_chat_enabled(state.enabled),
        )?;
        let _ = self.send_command_ack_only(
            DataType::DataMdr,
            commands::build_set_speak_to_chat_config(state.sensitivity, state.timeout),
        );
        self.get_speak_to_chat()
    }

    // --- System Settings ---

    /// Consulta si la reproducción se pausa automáticamente al quitarse los auriculares.
    pub fn get_pause_when_taken_off(&mut self) -> Result<bool> {
        let reply = self.send_and_expect_subtype(
            DataType::DataMdr,
            commands::build_get_pause_when_taken_off(),
            opcode::SYSTEM_RET_PARAM,
            subtype::SYSTEM_PAUSE_WHEN_TAKEN_OFF,
        )?;
        commands::parse_pause_when_taken_off(&reply)
    }

    /// Activa o desactiva la pausa automática al quitarse los auriculares y confirma el valor.
    pub fn set_pause_when_taken_off(&mut self, enabled: bool) -> Result<bool> {
        self.send_command_ack_only(
            DataType::DataMdr,
            commands::build_set_pause_when_taken_off(enabled),
        )?;
        self.get_pause_when_taken_off()
    }

    /// Consulta el temporizador actual de apagado automático (`0x26 0x05`).
    pub fn get_auto_power_off(&mut self) -> Result<AutoPowerOffTimeout> {
        let reply = self.send_and_expect_subtype(
            DataType::DataMdr,
            commands::build_get_auto_power_off(),
            opcode::POWER_RET_PARAM,
            subtype::POWER_AUTO_OFF,
        )?;
        commands::parse_auto_power_off(&reply)
    }

    /// Configura el temporizador de apagado automático (`0x28 0x05`) y confirma el valor.
    pub fn set_auto_power_off(
        &mut self,
        timeout: AutoPowerOffTimeout,
    ) -> Result<AutoPowerOffTimeout> {
        self.send_command_ack_only(
            DataType::DataMdr,
            commands::build_set_auto_power_off(timeout),
        )?;
        self.get_auto_power_off()
    }

    /// Consulta si el panel táctil derecho está habilitado (`0xD6 0x01`).
    pub fn get_touch_panel(&mut self) -> Result<bool> {
        self.get_ext_slot(subtype::SLOT_TOUCH_PANEL)
    }

    /// Activa o desactiva el panel táctil derecho (`0xD8 0x01`) y confirma el estado.
    pub fn set_touch_panel(&mut self, enabled: bool) -> Result<bool> {
        self.set_ext_slot(subtype::SLOT_TOUCH_PANEL, enabled)
    }

    /// Consulta si el sidetone en llamadas está habilitado (`0xD6 0x02`).
    pub fn get_sidetone(&mut self) -> Result<bool> {
        self.get_ext_slot(subtype::SLOT_SIDETONE)
    }

    /// Activa o desactiva el sidetone en llamadas (`0xD8 0x02`) y confirma el estado.
    pub fn set_sidetone(&mut self, enabled: bool) -> Result<bool> {
        self.set_ext_slot(subtype::SLOT_SIDETONE, enabled)
    }

    /// Consulta de forma tolerante a fallos los 4 ajustes de sistema (cada fallo se mapea a `None`).
    pub fn get_system_settings(&mut self) -> SystemSettings {
        SystemSettings {
            pause_when_taken_off: self.get_pause_when_taken_off().ok(),
            auto_power_off: self.get_auto_power_off().ok(),
            touch_panel_enabled: self.get_touch_panel().ok(),
            sidetone_enabled: self.get_sidetone().ok(),
        }
    }

    /// Lee el valor booleano de un slot extendido de sistema (`0xD6` / `0xD7`).
    fn get_ext_slot(&mut self, slot: u8) -> Result<bool> {
        let reply = self.send_and_expect_subtype(
            DataType::DataMdr,
            commands::build_get_system_ext_slot(slot),
            opcode::SYSTEM_EXT_RET_PARAM,
            slot,
        )?;
        commands::parse_system_ext_slot(&reply, slot)
    }

    /// Escribe un valor booleano en un slot extendido (`0xD8`) y lo relee para confirmar.
    fn set_ext_slot(&mut self, slot: u8, enabled: bool) -> Result<bool> {
        self.send_command_ack_only(
            DataType::DataMdr,
            commands::build_set_system_ext_slot(slot, enabled),
        )?;
        self.get_ext_slot(slot)
    }

    // --- Multipoint (Table 1 toggle + Table 2 `0x0E` devices) ---

    /// Consulta si el modo Multipoint (2 dispositivos simultáneos) está activado (`0xD6 0x03`).
    pub fn get_multipoint_enabled(&mut self) -> Result<bool> {
        self.get_ext_slot(subtype::SLOT_MULTIPOINT_MODE)
    }

    /// Activa o desactiva el modo Multipoint (`0xD8 0x03`) y confirma el estado.
    pub fn set_multipoint_enabled(&mut self, enabled: bool) -> Result<bool> {
        self.set_ext_slot(subtype::SLOT_MULTIPOINT_MODE, enabled)
    }

    /// Consulta la lista de dispositivos Multipoint vía Tabla 2 (`DataMdrNo2`, `0x36` / `0x37`).
    pub fn get_multipoint_devices(&mut self) -> Result<Vec<MultipointDevice>> {
        let reply = self.send_and_expect_subtype(
            DataType::DataMdrNo2,
            commands::build_get_multipoint_devices(),
            table2_opcode::MULTIPOINT_RET_DEVICES,
            subtype::MULTIPOINT_DEVICE_LIST,
        )?;
        commands::parse_multipoint_devices(&reply)
    }

    /// Cambia la fuente de reproducción activa Multipoint a `address` y devuelve la lista actualizada.
    pub fn switch_multipoint_device(&mut self, address: &str) -> Result<Vec<MultipointDevice>> {
        let payload = commands::build_set_multipoint_device_action(
            subtype::MULTIPOINT_ACTION_SWITCH,
            address,
        )?;
        self.send_command_ack_only(DataType::DataMdrNo2, payload)?;
        self.get_multipoint_devices()
    }

    /// Desconecta el dispositivo Multipoint indicado por `address` y devuelve la lista actualizada.
    pub fn disconnect_multipoint_device(&mut self, address: &str) -> Result<Vec<MultipointDevice>> {
        let payload = commands::build_set_multipoint_device_action(
            subtype::MULTIPOINT_ACTION_DISCONNECT,
            address,
        )?;
        self.send_command_ack_only(DataType::DataMdrNo2, payload)?;
        self.get_multipoint_devices()
    }

    /// Obtiene una instantánea agregada de Multipoint (interruptor + lista de dispositivos).
    pub fn get_multipoint_state(&mut self) -> MultipointState {
        MultipointState {
            enabled: self.get_multipoint_enabled().ok(),
            devices: self.get_multipoint_devices().unwrap_or_default(),
        }
    }

    /// Valida y aplica todas las secciones presentes en un [`Profile`] JSON, devolviendo el estado final.
    pub fn apply_profile(&mut self, profile: &Profile, info: DeviceInfo) -> Result<DeviceState> {
        profile.validate()?;
        if let Some(nc) = profile.noise_control {
            self.set_noise_control(nc)?;
        }
        if let Some(ref eq) = profile.eq {
            if eq.preset.is_editable() && eq.bands_db.len() == 10 {
                let arr: [i8; 10] = eq.bands_db.clone().try_into().map_err(|_| {
                    Xm6Error::InvalidParameter("EQ bands must have length 10".into())
                })?;
                self.set_eq_bands(eq.preset, &arr)?;
            } else {
                self.set_eq_preset(eq.preset)?;
            }
        }
        if let Some(dsee) = profile.dsee {
            self.set_dsee(dsee)?;
        }
        if let Some(stc) = profile.speak_to_chat {
            self.set_speak_to_chat(stc)?;
        }
        if let Some(sys) = profile.system {
            if let Some(wear) = sys.pause_when_taken_off {
                self.set_pause_when_taken_off(wear)?;
            }
            if let Some(apo) = sys.auto_power_off {
                self.set_auto_power_off(apo)?;
            }
            if let Some(touch) = sys.touch_panel_enabled {
                self.set_touch_panel(touch)?;
            }
            if let Some(side) = sys.sidetone_enabled {
                self.set_sidetone(side)?;
            }
        }
        if let Some(mp) = profile.multipoint_enabled {
            self.set_multipoint_enabled(mp)?;
        }
        Ok(self.fetch_full_state(info))
    }

    /// Consulta una instantánea completa de todos los subsistemas del WH-1000XM6.
    ///
    /// Usa un timeout de sondeo acotado (`650 ms`) para que ninguna característica opcional sin
    /// respuesta en un firmware concreto congele la interfaz, y consulta primero Tabla 1 (`0x0C`)
    /// antes de Tabla 2 (`0x0E`).
    pub fn fetch_full_state(&mut self, info: DeviceInfo) -> DeviceState {
        let prev_timeout = self.timeout;
        self.timeout = prev_timeout.min(Duration::from_millis(650));

        let battery = self.get_battery().ok();
        let noise_control = self.get_noise_control().ok();
        let eq_capabilities = self.get_eq_capability().ok();
        let eq = self.get_eq().ok();
        let dsee = self.get_dsee().ok();
        let speak_to_chat = self.get_speak_to_chat().ok();
        let system = self.get_system_settings();
        let multipoint = self.get_multipoint_state();

        self.timeout = prev_timeout;

        DeviceState {
            info,
            battery,
            noise_control,
            eq,
            eq_capabilities,
            dsee,
            speak_to_chat,
            system: Some(system),
            multipoint: Some(multipoint),
        }
    }

    /// Espera la siguiente notificación asíncrona del auricular (p. ej. botón físico NC/AMB o batería).
    ///
    /// Devuelve primero cualquier evento previamente encolado durante comandos síncronos.
    /// Devuelve `Ok(None)` si vence `wait_timeout` sin eventos nuevos.
    pub fn poll_event(&mut self, wait_timeout: Duration) -> Result<Option<ProtocolEvent>> {
        if let Some(ev) = self.pending_events.pop_front() {
            return Ok(Some(ev));
        }

        let deadline = Instant::now() + wait_timeout;
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.read_next_frame(remaining) {
                Ok(frame) => {
                    if frame.data_type == DataType::Ack {
                        continue;
                    }
                    self.send_ack_for(&frame)?;
                    return Ok(Some(commands::decode_event(frame.data_type, &frame.payload)));
                }
                Err(Xm6Error::Transport(TransportError::Timeout)) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Vacía y devuelve todos los eventos asíncronos que llegaron intercalados durante comandos síncronos.
    pub fn take_queued_events(&mut self) -> Vec<ProtocolEvent> {
        self.pending_events.drain(..).collect()
    }

    /// Envía una trama de comando y espera únicamente el `ACK` del auricular (Stop-and-Wait).
    pub fn send_command_ack_only(&mut self, data_type: DataType, payload: Vec<u8>) -> Result<()> {
        let _ = self.send_frame_internal(data_type, payload, None)?;
        Ok(())
    }

    /// Envía un comando, espera el `ACK` y devuelve el payload de la primera respuesta con `expected_opcode`.
    pub fn send_and_expect(
        &mut self,
        data_type: DataType,
        payload: Vec<u8>,
        expected_opcode: u8,
    ) -> Result<Vec<u8>> {
        self.send_frame_internal(
            data_type,
            payload,
            Some(ExpectedReply {
                opcode: expected_opcode,
                subtype: None,
            }),
        )
    }

    /// Envía un comando y espera una respuesta que coincida tanto en `expected_opcode` como en `expected_subtype`.
    ///
    /// Evita falsos emparejamientos en opcodes compartidos como `0xF7` (`SYSTEM_RET_PARAM`) o
    /// `0xD7` (`SYSTEM_EXT_RET_PARAM`); las tramas con otro subtipo se encolan como eventos.
    pub fn send_and_expect_subtype(
        &mut self,
        data_type: DataType,
        payload: Vec<u8>,
        expected_opcode: u8,
        expected_subtype: u8,
    ) -> Result<Vec<u8>> {
        self.send_frame_internal(
            data_type,
            payload,
            Some(ExpectedReply {
                opcode: expected_opcode,
                subtype: Some(expected_subtype),
            }),
        )
    }

    /// Motor unificado Stop-and-Wait ARQ para comandos solo-ACK y consultas solicitud/respuesta.
    ///
    /// # Invariantes
    /// - Verifica [`commands::assert_safe_payload`] antes de enviar bytes al transporte.
    /// - Alterna `self.tx_seq` a `1 - seq` al recibir el ACK correspondiente (o si la respuesta
    ///   esperada llega antes que el ACK separado en ciertos firmwares).
    /// - Responde con `ACK(1 - incoming.seq)` a toda trama de datos recibida del auricular.
    /// - Encola en `pending_events` cualquier trama de datos que no coincida con `expect`.
    fn send_frame_internal(
        &mut self,
        data_type: DataType,
        payload: Vec<u8>,
        expect: Option<ExpectedReply>,
    ) -> Result<Vec<u8>> {
        commands::assert_safe_payload(data_type, &payload)?;
        let seq = self.tx_seq;
        let frame = Frame::new(data_type, seq, payload);
        self.write_frame(&frame)?;

        let expected_ack_seq = 1 - seq;
        let mut ack_received = false;
        let mut mismatched_ack_seq = None;
        let deadline = Instant::now() + self.timeout;

        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let incoming = match self.read_next_frame(remaining) {
                Ok(frame) => frame,
                Err(Xm6Error::Transport(TransportError::Timeout)) => break,
                Err(err) => return Err(err),
            };

            if incoming.data_type == DataType::Ack {
                if incoming.seq == expected_ack_seq {
                    self.tx_seq = expected_ack_seq;
                    ack_received = true;
                    if expect.is_none() {
                        return Ok(Vec::new());
                    }
                } else {
                    mismatched_ack_seq = Some(incoming.seq & 0x01);
                }
                continue;
            }

            // Every headset data frame requires a host ACK with `1 - incoming.seq`.
            self.send_ack_for(&incoming)?;

            if let Some(target) = expect {
                let opcode_matches = incoming.data_type == data_type
                    && incoming.payload.first() == Some(&target.opcode);
                let subtype_matches = target
                    .subtype
                    .is_none_or(|st| incoming.payload.get(1) == Some(&st));

                if opcode_matches && subtype_matches {
                    if !ack_received {
                        // Some firmware builds deliver RET before separate ACK; keep sequence synced.
                        self.tx_seq = expected_ack_seq;
                    }
                    return Ok(incoming.payload);
                }
            }

            // Any non-matching data frame is an interleaved asynchronous notification.
            self.pending_events
                .push_back(commands::decode_event(incoming.data_type, &incoming.payload));
        }

        if !ack_received {
            if let Some(resync_seq) = mismatched_ack_seq {
                self.tx_seq = resync_seq;
            }
        }

        Err(Xm6Error::Timeout(if expect.is_some() {
            "response frame from headset"
        } else {
            "ACK from headset"
        }))
    }

    /// Envía el `ACK` correspondiente (`1 - (incoming.seq & 1)`) para una trama recibida del auricular.
    fn send_ack_for(&mut self, incoming: &Frame) -> Result<()> {
        let ack = Frame::ack(1 - (incoming.seq & 0x01));
        self.write_frame(&ack)
    }

    /// Codifica, registra en el logger hexadecimal y transmite una trama por el transporte RFCOMM.
    fn write_frame(&mut self, frame: &Frame) -> Result<()> {
        let wire = frame.encode();
        self.logger.log_frame(FrameDirection::Tx, &wire, frame);
        self.transport.write_all(&wire)?;
        Ok(())
    }

    /// Devuelve la siguiente trama decodificada (de `pending_frames` o leyendo del transporte hasta `timeout`).
    fn read_next_frame(&mut self, timeout: Duration) -> Result<Frame> {
        if let Some(frame) = self.pending_frames.pop_front() {
            return Ok(frame);
        }

        let deadline = Instant::now() + timeout;
        let mut chunk = [0u8; 512];

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Xm6Error::Transport(TransportError::Timeout));
            }
            let n = self.transport.read_timeout(&mut chunk, remaining)?;
            if n == 0 {
                return Err(Xm6Error::Transport(TransportError::Disconnected));
            }

            for decoded in self.decoder.push(&chunk[..n]) {
                let (frame, wire) = decoded?;
                self.logger.log_frame(FrameDirection::Rx, &wire, &frame);
                self.pending_frames.push_back(frame);
            }

            if let Some(frame) = self.pending_frames.pop_front() {
                return Ok(frame);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{AdaptiveSensitivity, NoiseControlMode};

    /// Transporte silencioso de prueba que acepta escrituras y siempre agota el tiempo en lecturas.
    struct SilentTransport {
        connected: bool,
    }

    impl BluetoothTransport for SilentTransport {
        fn connect(&mut self) -> std::result::Result<(), TransportError> {
            self.connected = true;
            Ok(())
        }

        fn disconnect(&mut self) -> std::result::Result<(), TransportError> {
            self.connected = false;
            Ok(())
        }

        fn is_connected(&self) -> bool {
            self.connected
        }

        fn write_all(&mut self, _data: &[u8]) -> std::result::Result<(), TransportError> {
            Ok(())
        }

        fn read_timeout(
            &mut self,
            _buf: &mut [u8],
            _timeout: Duration,
        ) -> std::result::Result<usize, TransportError> {
            Err(TransportError::Timeout)
        }
    }

    /// Transporte en memoria con cola de tramas pregrabadas para probar transiciones NCASM reales.
    struct ScriptedTransport {
        connected: bool,
        tx_frames: Vec<Frame>,
        rx_bytes: VecDeque<u8>,
        decoder: FrameStreamDecoder,
    }

    impl ScriptedTransport {
        fn with_rx_frames(frames: Vec<Frame>) -> Self {
            let mut rx_bytes = VecDeque::new();
            for frame in frames {
                rx_bytes.extend(frame.encode());
            }
            Self {
                connected: true,
                tx_frames: Vec::new(),
                rx_bytes,
                decoder: FrameStreamDecoder::new(),
            }
        }
    }

    impl BluetoothTransport for ScriptedTransport {
        fn connect(&mut self) -> std::result::Result<(), TransportError> {
            self.connected = true;
            Ok(())
        }

        fn disconnect(&mut self) -> std::result::Result<(), TransportError> {
            self.connected = false;
            Ok(())
        }

        fn is_connected(&self) -> bool {
            self.connected
        }

        fn write_all(&mut self, data: &[u8]) -> std::result::Result<(), TransportError> {
            for (frame, _) in self.decoder.push(data).into_iter().flatten() {
                self.tx_frames.push(frame);
            }
            Ok(())
        }

        fn read_timeout(
            &mut self,
            buf: &mut [u8],
            _timeout: Duration,
        ) -> std::result::Result<usize, TransportError> {
            if self.rx_bytes.is_empty() {
                return Err(TransportError::Timeout);
            }
            let n = buf.len().min(self.rx_bytes.len());
            for slot in buf.iter_mut().take(n) {
                *slot = self.rx_bytes.pop_front().unwrap();
            }
            Ok(n)
        }
    }

    /// Verifica que un timeout en lectura RFCOMM produce `Xm6Error::Timeout` contextual (código de salida 5).
    #[test]
    fn maps_transport_read_timeout_to_contextual_xm6_timeout() {
        let mut client = Xm6Client::new(SilentTransport { connected: true })
            .with_timeout(Duration::from_millis(20));

        let ack_err = client
            .send_command_ack_only(DataType::DataMdr, commands::build_get_battery())
            .unwrap_err();
        assert!(matches!(ack_err, Xm6Error::Timeout("ACK from headset")));

        let ret_err = client.get_battery().unwrap_err();
        assert!(matches!(
            ret_err,
            Xm6Error::Timeout("response frame from headset")
        ));
    }

    /// Verifica que `set_noise_control` espera la confirmación final `0x69 0x19` (`CHANGED`) sin
    /// disparar un `0x66 0x19` prematuro mientras el DSP está en transición (`UNDER_CHANGING`).
    #[test]
    fn set_noise_control_accepts_ntfy_transition_without_stale_get() {
        let ambient = NoiseControlState {
            mode: NoiseControlMode::Ambient,
            ambient_level: 14,
            focus_on_voice: true,
            auto_ambient: false,
            adaptive_sensitivity: AdaptiveSensitivity::Standard,
        };
        let under_changing = vec![0x69, 0x19, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00];
        let changed = vec![0x69, 0x19, 0x01, 0x01, 0x01, 0x01, 14, 0x00, 0x00];

        let transport = ScriptedTransport::with_rx_frames(vec![
            Frame::ack(1),
            Frame::data_mdr(0, under_changing),
            Frame::data_mdr(1, changed),
        ]);
        let mut client = Xm6Client::new(transport).with_timeout(Duration::from_millis(100));

        let confirmed = client.set_noise_control(ambient).unwrap();
        assert_eq!(confirmed, ambient);
        // Debe haber enviado el 0x68 0x19 y dos ACK para los dos 0x69 0x19, sin enviar 0x66 0x19.
        assert!(!client.transport().tx_frames.iter().any(|f| {
            f.data_type == DataType::DataMdr && f.payload.first() == Some(&opcode::NCASM_GET_PARAM)
        }));
    }
}
