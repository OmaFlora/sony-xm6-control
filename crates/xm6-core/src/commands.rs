//! Catálogo de opcodes, constructores y parsers de payloads Sony MDR v2 para WH-1000XM6.
//!
//! Organiza las tramas en dos tablas lógicas:
//! - **Tabla 1 ([`DataType::DataMdr`], `0x0C`)**: handshake, batería, control de ruido (`0x19`),
//!   ecualizador de 10 bandas, DSEE Extreme, Speak-to-Chat y ajustes de sistema.
//! - **Tabla 2 ([`DataType::DataMdrNo2`], `0x0E`)**: gestión de hosts Multipoint.
//!
//! Además expone la guardia de seguridad en tiempo de ejecución [`crate::commands::assert_safe_payload`], que
//! bloquea cualquier intento de enviar comandos destructivos (restablecimiento de fábrica o reinicio).
//!
//! > **Advertencia sobre hardware real**: varios opcodes y layouts (Tabla 2 Multipoint `0x36..=0x39`,
//! > slots `0xD6..=0xD9`, sensibilidad/timeout de Speak-to-Chat y `element_id` de apagado automático)
//! > están marcados como `[No verificado en hardware real]` y requieren confirmación contra un
//! > WH-1000XM6 físico usando `--debug-protocol --log-file`.

use crate::error::{Result, Xm6Error};
use crate::frame::DataType;
use crate::types::{
    AdaptiveSensitivity, AutoPowerOffTimeout, BatteryState, DseeMode, EqCapabilities, EqPreset,
    EqState, MultipointDevice, NoiseControlMode, NoiseControlState, ProtocolEvent,
    SpeakToChatSensitivity, SpeakToChatTimeout, XM6_EQ_MAX_DB, XM6_EQ_MIN_DB, XM6_EQ_RAW_OFFSET,
};

/// Opcodes de Tabla 1 (`DataMdr`, `0x0C`) de Sony MDR v2 para WH-1000XM6.
pub mod opcode {
    // Handshake / Device Info
    /// Solicita la versión de protocolo MDR (`[0x00, 0x00]`).
    pub const CONNECT_GET_PROTOCOL_INFO: u8 = 0x00;
    /// Respuesta con la versión de protocolo MDR (`[0x01, 0x00, major, minor, ...]`).
    pub const CONNECT_RET_PROTOCOL_INFO: u8 = 0x01;
    /// Solicita cadenas de identificación del dispositivo (`[0x04, subtype]`).
    pub const CONNECT_GET_DEVICE_INFO: u8 = 0x04;
    /// Respuesta con cadena UTF-8 de modelo o firmware (`[0x05, subtype, len, bytes...]`).
    pub const CONNECT_RET_DEVICE_INFO: u8 = 0x05;
    /// Solicita la tabla de funciones soportadas (`[0x06, 0x00]`, paso 2 del handshake).
    pub const CONNECT_GET_SUPPORT_FUNCTION: u8 = 0x06;
    /// Respuesta con las funciones soportadas por el firmware (`0x07`).
    pub const CONNECT_RET_SUPPORT_FUNCTION: u8 = 0x07;

    // Battery & Auto Power-Off
    /// Consulta el estado de batería (`[0x22, 0x00]`).
    pub const BATTERY_GET_STATUS: u8 = 0x22;
    /// Respuesta de estado de batería (`[0x23, 0x00, level, charging]`).
    pub const BATTERY_RET_STATUS: u8 = 0x23;
    /// Notificación asíncrona de batería (`[0x25, 0x00, level, charging]`).
    pub const BATTERY_NTFY_STATUS: u8 = 0x25;
    /// Consulta parámetro de energía/apagado automático (`[0x26, 0x05]`).
    pub const POWER_GET_PARAM: u8 = 0x26;
    /// Respuesta de parámetro de energía (`[0x27, 0x05, enabled, element_id]`).
    pub const POWER_RET_PARAM: u8 = 0x27;
    /// Modifica parámetro de energía (`[0x28, 0x05, enabled, element_id]`).
    pub const POWER_SET_PARAM: u8 = 0x28;
    /// Notificación asíncrona de parámetro de energía (`0x29`).
    pub const POWER_NTFY_PARAM: u8 = 0x29;

    // Equalizer (10-band on WH-1000XM6)
    /// Consulta capacidades del ecualizador (`[0x50, 0x00]`).
    pub const EQ_GET_CAPABILITY: u8 = 0x50;
    /// Respuesta con número de bandas, pasos y presets soportados (`0x51`).
    pub const EQ_RET_CAPABILITY: u8 = 0x51;
    /// Consulta el preset y bandas activas del ecualizador (`[0x56, 0x00]`).
    pub const EQ_GET_PARAM: u8 = 0x56;
    /// Respuesta con preset y ganancias actuales del ecualizador (`0x57`).
    pub const EQ_RET_PARAM: u8 = 0x57;
    /// Cambia el preset o las 10 bandas del ecualizador (`0x58`).
    pub const EQ_SET_PARAM: u8 = 0x58;
    /// Notificación asíncrona de cambio en el ecualizador (`0x59`).
    pub const EQ_NTFY_PARAM: u8 = 0x59;

    // Noise Control (NC / Ambient / Auto Ambient)
    /// Consulta estado de control de ruido (`[0x66, 0x19]` en WH-1000XM6).
    pub const NCASM_GET_PARAM: u8 = 0x66;
    /// Respuesta de estado de control de ruido (`[0x67, 0x19, ...]`).
    pub const NCASM_RET_PARAM: u8 = 0x67;
    /// Modifica modo ANC / Sonido Ambiente / Auto Ambient (`[0x68, 0x19, ...]`).
    pub const NCASM_SET_PARAM: u8 = 0x68;
    /// Notificación asíncrona de cambio de control de ruido (`[0x69, 0x19, ...]`).
    pub const NCASM_NTFY_PARAM: u8 = 0x69;

    // System Extended Slots (Touch panel, Sidetone, Multipoint toggle)
    /// Consulta un slot extendido de sistema (`[0xD6, slot]`) — `[No verificado en hardware real]`.
    pub const SYSTEM_EXT_GET_PARAM: u8 = 0xD6;
    /// Respuesta de slot extendido de sistema (`[0xD7, slot, 0x00, bool]`) — `[No verificado en hardware real]`.
    pub const SYSTEM_EXT_RET_PARAM: u8 = 0xD7;
    /// Modifica un slot extendido de sistema (`[0xD8, slot, 0x00, bool]`) — `[No verificado en hardware real]`.
    pub const SYSTEM_EXT_SET_PARAM: u8 = 0xD8;
    /// Notificación asíncrona de slot extendido de sistema (`0xD9`) — `[No verificado en hardware real]`.
    pub const SYSTEM_EXT_NTFY_PARAM: u8 = 0xD9;

    // DSEE Extreme
    /// Consulta parámetro de audio/DSEE (`[0xE6, 0x01]`).
    pub const AUDIO_GET_PARAM: u8 = 0xE6;
    /// Respuesta de parámetro de audio/DSEE (`[0xE7, 0x01, mode]`).
    pub const AUDIO_RET_PARAM: u8 = 0xE7;
    /// Modifica parámetro de audio/DSEE (`[0xE8, 0x01, mode]`).
    pub const AUDIO_SET_PARAM: u8 = 0xE8;
    /// Notificación asíncrona de parámetro de audio/DSEE (`[0xE9, 0x01, mode]`).
    pub const AUDIO_NTFY_PARAM: u8 = 0xE9;

    // System Settings & Speak-to-Chat
    /// Consulta ajuste de sistema estándar (`[0xF6, subtype]`).
    pub const SYSTEM_GET_PARAM: u8 = 0xF6;
    /// Respuesta de ajuste de sistema estándar (`[0xF7, subtype, val]`).
    pub const SYSTEM_RET_PARAM: u8 = 0xF7;
    /// Modifica ajuste de sistema estándar (`[0xF8, subtype, val]`).
    pub const SYSTEM_SET_PARAM: u8 = 0xF8;
    /// Notificación asíncrona de ajuste de sistema estándar (`[0xF9, subtype, val]`).
    pub const SYSTEM_NTFY_PARAM: u8 = 0xF9;
    /// Consulta parámetro extendido de sistema (p. ej. config Speak-to-Chat, `[0xFA, 0x0C]`).
    pub const SYSTEM_GET_EXT_PARAM: u8 = 0xFA;
    /// Respuesta de parámetro extendido de sistema (`[0xFB, 0x0C, sens, timeout]`).
    pub const SYSTEM_RET_EXT_PARAM: u8 = 0xFB;
    /// Modifica parámetro extendido de sistema (`[0xFC, 0x0C, sens, timeout]`).
    pub const SYSTEM_SET_EXT_PARAM: u8 = 0xFC;
    /// Notificación asíncrona de parámetro extendido de sistema (`0xFD`).
    pub const SYSTEM_NTFY_EXT_PARAM: u8 = 0xFD;
}

/// Opcodes de Tabla 2 (`DataMdrNo2`, `0x0E`) para gestión Multipoint (`PERI_*` de Sony MDR v2).
pub mod table2_opcode {
    /// Solicita la lista de dispositivos Multipoint (`0x36`, `PERI_GET_PARAM`).
    pub const MULTIPOINT_GET_DEVICES: u8 = 0x36;
    /// Respuesta con la lista de dispositivos Multipoint (`0x37`, `PERI_RET_PARAM`).
    pub const MULTIPOINT_RET_DEVICES: u8 = 0x37;
    /// Ejecuta acción Multipoint extendida (`0x3C`, `PERI_SET_EXTENDED_PARAM`: switch / disconnect).
    pub const MULTIPOINT_SET_DEVICE: u8 = 0x3C;
    /// Notificación asíncrona de lista de dispositivos Multipoint (`0x39`, `PERI_NTFY_PARAM`).
    pub const MULTIPOINT_NTFY_DEVICES: u8 = 0x39;
}

/// Identificadores de subtipo usados como segundo byte (`payload[1]`) en tramas MDR v2.
pub mod subtype {
    /// Subtipo para nombre del modelo en `CONNECT_GET_DEVICE_INFO` (`0x01`).
    pub const DEVICE_INFO_MODEL_NAME: u8 = 0x01;
    /// Subtipo para versión de firmware en `CONNECT_GET_DEVICE_INFO` (`0x02`).
    pub const DEVICE_INFO_FW_VERSION: u8 = 0x02;
    /// Subtipo de batería única de diadema (`0x00`).
    pub const BATTERY_SINGLE: u8 = 0x00;
    /// Subtipo de apagado automático en la familia `POWER_*` (`0x05`).
    pub const POWER_AUTO_OFF: u8 = 0x05;
    /// Subtipo de preset y bandas de ecualizador (`0x00`).
    pub const EQ_PRESET_BANDS: u8 = 0x00;
    /// Subtipo extendido NC/ASM propio del WH-1000XM6 (con Auto Ambient y sensibilidad adaptativa).
    pub const NCASM_XM6: u8 = 0x19;
    /// Subtipo de DSEE Extreme en la familia `AUDIO_*` (`0x01`).
    pub const AUDIO_DSEE: u8 = 0x01;

    // System family (`0xF6..0xFD`)
    /// Subtipo de pausa automática al quitarse los auriculares (`0x01`).
    pub const SYSTEM_PAUSE_WHEN_TAKEN_OFF: u8 = 0x01;
    /// Subtipo prohibido de restablecimiento de fábrica (`0x09`), bloqueado por [`super::assert_safe_payload`].
    pub const SYSTEM_FACTORY_RESET_FORBIDDEN: u8 = 0x09;
    /// Subtipo de Speak-to-Chat (`0x0C`).
    pub const SYSTEM_SPEAK_TO_CHAT: u8 = 0x0C;

    // General Setting slots (`0xD6..0xD9`) verificados en WH-1000XM6 (firmware 3.1.5)
    /// Slot de sidetone en llamadas en WH-1000XM6 (`0xD1`, `SIDETONE_SETTING`).
    pub const SLOT_SIDETONE: u8 = 0xD1;
    /// Slot de activación de Multipoint en WH-1000XM6 (`0xD2`, `MULTIPOINT_SETTING`).
    pub const SLOT_MULTIPOINT_MODE: u8 = 0xD2;
    /// Slot del panel táctil derecho en WH-1000XM6 (`0xD3`, `TOUCH_PANEL_SETTING`).
    pub const SLOT_TOUCH_PANEL: u8 = 0xD3;

    // Table 2 Peripheral / Multipoint (`DataMdrNo2`, `0x0E`)
    /// Subtipo Classic BT sin Class-of-Device (`0x00`, `PAIRING_DEVICE_MANAGEMENT_CLASSIC_BT`).
    pub const MULTIPOINT_DEVICE_LIST_CLASSIC: u8 = 0x00;
    /// Subtipo de cambio de fuente activa (`0x01`, `SOURCE_SWITCH_CONTROL`).
    pub const MULTIPOINT_ACTION_SWITCH: u8 = 0x01;
    /// Subtipo de listado/desconexión con Class-of-Device (`0x02`, `PAIRING_DEVICE_MANAGEMENT_WITH_BLUETOOTH_CLASS_OF_DEVICE`).
    pub const MULTIPOINT_DEVICE_LIST: u8 = 0x02;
    /// Código lógico de desconexión usado por [`super::build_set_multipoint_device_action`] (traducido a `0x3C 0x02 0x00 <mac>`).
    pub const MULTIPOINT_ACTION_DISCONNECT: u8 = 0x02;
    /// `ConnectivityActionType::DISCONNECT` (`0x00`) en `PERI_SET_EXTENDED_PARAM`.
    pub const MULTIPOINT_CONNECTIVITY_DISCONNECT: u8 = 0x00;
}

/// Valida en un único punto la longitud mínima, el opcode permitido y el subtipo opcional de un payload.
///
/// Devuelve [`Xm6Error::UnexpectedResponse`] con el volcado hexadecimal si alguna condición falla.
fn validate_header(
    payload: &[u8],
    min_len: usize,
    valid_opcodes: &[u8],
    expected_subtype: Option<u8>,
    label: &str,
) -> Result<()> {
    let opcode_ok = payload
        .first()
        .is_some_and(|op| valid_opcodes.contains(op));
    let subtype_ok = expected_subtype.is_none_or(|st| payload.get(1) == Some(&st));

    if payload.len() < min_len || !opcode_ok || !subtype_ok {
        return Err(Xm6Error::UnexpectedResponse(format!(
            "invalid {label} payload: {:02X?}",
            payload
        )));
    }
    Ok(())
}

/// Guardia de seguridad en tiempo de ejecución que impide enviar comandos destructivos al auricular.
///
/// Bloquea en Tabla 1 ([`DataType::DataMdr`]):
/// - `0xF8 0x09` (restablecimiento de fábrica).
/// - Familias `0x96`, `0x98`, `0xB8` (reinicio, arranque/DFU y operaciones de firmware).
///
/// Se ejecuta automáticamente dentro de [`crate::Xm6Client`] antes de transmitir cualquier trama.
pub fn assert_safe_payload(data_type: DataType, payload: &[u8]) -> Result<()> {
    if payload.is_empty() || data_type != DataType::DataMdr {
        return Ok(());
    }
    let op = payload[0];
    if matches!(op, 0x96 | 0x98 | 0xB8) {
        return Err(Xm6Error::DeviceRejected(format!(
            "refusing potentially destructive system/reboot opcode 0x{op:02X}"
        )));
    }
    if op == opcode::SYSTEM_SET_PARAM
        && payload.get(1) == Some(&subtype::SYSTEM_FACTORY_RESET_FORBIDDEN)
    {
        return Err(Xm6Error::DeviceRejected(
            "refusing factory reset command (0xF8 0x09)".into(),
        ));
    }
    Ok(())
}

// --- Handshake & Device Info ---

/// Construye el primer comando obligatorio del handshake MDR v2 (`[0x00, 0x00]`).
pub fn build_get_protocol_info() -> Vec<u8> {
    vec![opcode::CONNECT_GET_PROTOCOL_INFO, 0x00]
}

/// Construye el segundo comando obligatorio del handshake MDR v2 (`[0x06, 0x00]`).
pub fn build_get_support_function() -> Vec<u8> {
    vec![opcode::CONNECT_GET_SUPPORT_FUNCTION, 0x00]
}

/// Construye una consulta de cadena de identificación (`[0x04, info_subtype]`, modelo o firmware).
pub fn build_get_device_info(info_subtype: u8) -> Vec<u8> {
    vec![opcode::CONNECT_GET_DEVICE_INFO, info_subtype]
}

/// Decodifica una respuesta de texto de dispositivo (`[0x05, subtype, len, utf8...]`).
///
/// Acota la lectura a la longitud disponible en el payload y elimina bytes nulos finales.
pub fn parse_device_info_string(payload: &[u8], expected_subtype: u8) -> Result<String> {
    validate_header(
        payload,
        3,
        &[opcode::CONNECT_RET_DEVICE_INFO],
        Some(expected_subtype),
        "device info",
    )?;
    let str_len = payload[2] as usize;
    let end = (3 + str_len).min(payload.len());
    Ok(String::from_utf8_lossy(&payload[3..end])
        .trim_end_matches('\0')
        .to_string())
}

/// Decodifica la versión del protocolo MDR (`[0x01, 0x00, major, minor, ...]`) como `"major.minor"`.
pub fn parse_protocol_info(payload: &[u8]) -> Result<String> {
    validate_header(
        payload,
        4,
        &[opcode::CONNECT_RET_PROTOCOL_INFO],
        None,
        "protocol info",
    )?;
    Ok(format!("{}.{}", payload[2], payload[3]))
}

// --- Battery ---

/// Construye la consulta de estado de batería (`[0x22, 0x00]`).
pub fn build_get_battery() -> Vec<u8> {
    vec![opcode::BATTERY_GET_STATUS, subtype::BATTERY_SINGLE]
}

/// Decodifica respuesta (`0x23`) o notificación (`0x25`) de batería: `[op, 0x00, level, charging]`.
///
/// El porcentaje se satura a `100` como defensa frente a lecturas anómalas.
pub fn parse_battery(payload: &[u8]) -> Result<BatteryState> {
    validate_header(
        payload,
        4,
        &[opcode::BATTERY_RET_STATUS, opcode::BATTERY_NTFY_STATUS],
        None,
        "battery",
    )?;
    Ok(BatteryState {
        level: payload[2].min(100),
        charging: payload[3] != 0x00,
    })
}

// --- Noise Control (ANC / Ambient / Auto Ambient) ---

/// Construye la consulta de control de ruido específica de WH-1000XM6 (`[0x66, 0x19]`).
pub fn build_get_noise_control() -> Vec<u8> {
    vec![opcode::NCASM_GET_PARAM, subtype::NCASM_XM6]
}

/// Construye el payload SET de control de ruido para WH-1000XM6 (9 bytes).
///
/// # Layout de bytes
/// - `[0]`: `0x68` (`NCASM_SET_PARAM`)
/// - `[1]`: `0x19` (`NCASM_XM6`)
/// - `[2]`: `0x01` (bandera de cambio activo)
/// - `[3]`: `nc_asm_on` (`0x00` = Off, `0x01` = Activo)
/// - `[4]`: `ambient_mode` (`0x00` = ANC, `0x01` = Sonido Ambiente)
/// - `[5]`: `focus_on_voice` (`0x00` / `0x01`)
/// - `[6]`: `ambient_level` (`1..=20` en modo Ambiente, `0` en ANC u Off)
/// - `[7]`: `auto_ambient` (`0x00` / `0x01`)
/// - `[8]`: `adaptive_sensitivity` (`0x00` Standard / `0x01` High / `0x02` Low)
///
/// # Errores
/// Devuelve [`Xm6Error::InvalidParameter`] si `mode == Ambient` y `ambient_level` está fuera de `1..=20`.
pub fn build_set_noise_control(state: NoiseControlState) -> Result<Vec<u8>> {
    if state.mode == NoiseControlMode::Ambient && !(1..=20).contains(&state.ambient_level) {
        return Err(Xm6Error::InvalidParameter(format!(
            "ambient_level must be between 1 and 20, got {}",
            state.ambient_level
        )));
    }

    let (nc_asm_on, ambient_mode, focus_on_voice, level, auto_ambient, sens) = match state.mode {
        NoiseControlMode::Off => (0x00, 0x00, 0x00, 0x00, 0x00, 0x00),
        NoiseControlMode::NoiseCancelling => (0x01, 0x00, 0x00, 0x00, 0x00, 0x00),
        NoiseControlMode::Ambient => (
            0x01,
            0x01,
            u8::from(state.focus_on_voice),
            state.ambient_level,
            u8::from(state.auto_ambient),
            state.adaptive_sensitivity.to_wire(),
        ),
    };

    Ok(vec![
        opcode::NCASM_SET_PARAM,
        subtype::NCASM_XM6,
        0x01,
        nc_asm_on,
        ambient_mode,
        focus_on_voice,
        level,
        auto_ambient,
        sens,
    ])
}

/// Decodifica una respuesta (`0x67 0x19 ...`) o notificación (`0x69 0x19 ...`) de control de ruido.
///
/// Tolera payloads de 7 bytes (sin bytes de Auto Ambient) usando valores por defecto seguros
/// para `auto_ambient` (`false`) y `adaptive_sensitivity` (`Standard`).
pub fn parse_noise_control(payload: &[u8]) -> Result<NoiseControlState> {
    validate_header(
        payload,
        7,
        &[opcode::NCASM_RET_PARAM, opcode::NCASM_NTFY_PARAM],
        Some(subtype::NCASM_XM6),
        "noise control",
    )?;

    let nc_asm_on = payload[3] != 0x00;
    let ambient_mode = payload[4] != 0x00;
    let mode = if !nc_asm_on {
        NoiseControlMode::Off
    } else if ambient_mode {
        NoiseControlMode::Ambient
    } else {
        NoiseControlMode::NoiseCancelling
    };

    Ok(NoiseControlState {
        mode,
        ambient_level: payload[6].min(20),
        focus_on_voice: payload[5] != 0x00,
        auto_ambient: payload.get(7).copied().unwrap_or(0x00) != 0x00,
        adaptive_sensitivity: AdaptiveSensitivity::from_wire(
            payload.get(8).copied().unwrap_or(0x00),
        ),
    })
}

// --- 10-Band Equalizer (XM6 specific, no separate Clear Bass) ---

/// Construye la consulta de capacidades del ecualizador (`[0x50, 0x00]`).
pub fn build_get_eq_capability() -> Vec<u8> {
    vec![opcode::EQ_GET_CAPABILITY, subtype::EQ_PRESET_BANDS]
}

/// Decodifica la respuesta de capacidades de EQ (`[0x51, _, band_count, step_count, preset_count, ...]`).
///
/// Cada preset en la lista ocupa `2 + name_len` bytes (`[preset_id, name_len, name_bytes...]`).
pub fn parse_eq_capability(payload: &[u8]) -> Result<EqCapabilities> {
    validate_header(
        payload,
        5,
        &[opcode::EQ_RET_CAPABILITY],
        None,
        "EQ capability",
    )?;

    let preset_count = payload[4] as usize;
    let mut presets = Vec::with_capacity(preset_count);
    let mut idx = 5;
    for _ in 0..preset_count {
        if idx >= payload.len() {
            break;
        }
        presets.push(EqPreset::from_wire(payload[idx]));
        let name_len = payload.get(idx + 1).copied().unwrap_or(0) as usize;
        idx += 2 + name_len;
    }

    Ok(EqCapabilities {
        band_count: payload[2],
        step_count: payload[3],
        presets,
    })
}

/// Construye la consulta del estado actual del ecualizador (`[0x56, 0x00]`).
pub fn build_get_eq() -> Vec<u8> {
    vec![opcode::EQ_GET_PARAM, subtype::EQ_PRESET_BANDS]
}

/// Construye el comando para cambiar el preset activo sin alterar bandas (`[0x58, 0x00, preset, 0x00]`).
pub fn build_set_eq_preset(preset: EqPreset) -> Vec<u8> {
    vec![
        opcode::EQ_SET_PARAM,
        subtype::EQ_PRESET_BANDS,
        preset.to_wire(),
        0x00,
    ]
}

/// Construye el comando SET de 10 bandas para WH-1000XM6 (`[0x58, 0x00, preset, 0x0A, b0+6..b9+6]`).
///
/// # Errores
/// Devuelve [`Xm6Error::InvalidParameter`] si el preset no es editable (`Custom`/`Custom1`/`Custom2`)
/// o si alguna banda queda fuera de `-6..=+6` dB.
pub fn build_set_eq_bands(preset: EqPreset, bands_db: &[i8; 10]) -> Result<Vec<u8>> {
    if !preset.is_editable() {
        return Err(Xm6Error::InvalidParameter(format!(
            "WH-1000XM6 only accepts 10-band edits on Custom/Custom1/Custom2 presets, got {preset}"
        )));
    }
    let mut payload = Vec::with_capacity(14);
    payload.extend_from_slice(&[
        opcode::EQ_SET_PARAM,
        subtype::EQ_PRESET_BANDS,
        preset.to_wire(),
        10u8,
    ]);

    for (idx, &db) in bands_db.iter().enumerate() {
        if !(XM6_EQ_MIN_DB..=XM6_EQ_MAX_DB).contains(&db) {
            return Err(Xm6Error::InvalidParameter(format!(
                "EQ band {} out of range ({}..={} dB): got {} dB",
                idx + 1,
                XM6_EQ_MIN_DB,
                XM6_EQ_MAX_DB,
                db
            )));
        }
        payload.push((db + XM6_EQ_RAW_OFFSET) as u8);
    }

    Ok(payload)
}

/// Decodifica una respuesta (`0x57`) o notificación (`0x59`) de ecualizador:
/// `[op, 0x00, preset_id, band_count, raw_bands...]`.
///
/// Cada byte crudo se satura primero en `u8` a `0..=12` antes de restar [`XM6_EQ_RAW_OFFSET`] (`6`),
/// evitando desbordamiento de signo si llegase un byte `>= 128`.
pub fn parse_eq(payload: &[u8]) -> Result<EqState> {
    validate_header(
        payload,
        4,
        &[opcode::EQ_RET_PARAM, opcode::EQ_NTFY_PARAM],
        None,
        "EQ",
    )?;
    let preset = EqPreset::from_wire(payload[2]);
    let count = payload[3] as usize;
    let available = payload.len().saturating_sub(4).min(count);
    let bands_db = payload[4..4 + available]
        .iter()
        .map(|&raw| raw.min(12) as i8 - XM6_EQ_RAW_OFFSET)
        .collect();
    Ok(EqState { preset, bands_db })
}

// --- DSEE Extreme ---

/// Construye la consulta de estado de DSEE Extreme (`[0xE6, 0x01]`).
pub fn build_get_dsee() -> Vec<u8> {
    vec![opcode::AUDIO_GET_PARAM, subtype::AUDIO_DSEE]
}

/// Construye el comando para activar o desactivar DSEE Extreme (`[0xE8, 0x01, mode]`).
pub fn build_set_dsee(mode: DseeMode) -> Vec<u8> {
    vec![opcode::AUDIO_SET_PARAM, subtype::AUDIO_DSEE, mode.to_wire()]
}

/// Decodifica una respuesta (`0xE7 0x01 mode`) o notificación (`0xE9 0x01 mode`) de DSEE Extreme.
pub fn parse_dsee(payload: &[u8]) -> Result<DseeMode> {
    validate_header(
        payload,
        3,
        &[opcode::AUDIO_RET_PARAM, opcode::AUDIO_NTFY_PARAM],
        Some(subtype::AUDIO_DSEE),
        "DSEE",
    )?;
    Ok(DseeMode::from_wire(payload[2]))
}

/// Convierte un booleano de ajuste Sony MDR v2 (`OnOffSettingValue`: `0x00 = ON`, `0x01 = OFF`).
#[inline]
fn on_off_to_wire(enabled: bool) -> u8 {
    if enabled {
        0x00
    } else {
        0x01
    }
}

/// Decodifica un byte `OnOffSettingValue` de Sony MDR v2 (`0x00 = ON`, `0x01 = OFF`).
#[inline]
fn on_off_from_wire(value: u8) -> bool {
    value == 0x00
}

// --- Speak-to-Chat (`0xF6..0xFD 0x0C`) ---

/// Construye la consulta del interruptor Speak-to-Chat (`[0xF6, 0x0C]`).
pub fn build_get_speak_to_chat_enabled() -> Vec<u8> {
    vec![opcode::SYSTEM_GET_PARAM, subtype::SYSTEM_SPEAK_TO_CHAT]
}

/// Construye el comando de activación/desactivación de Speak-to-Chat (`[0xF8, 0x0C, 0x00=ON|0x01=OFF, 0x01]`).
pub fn build_set_speak_to_chat_enabled(enabled: bool) -> Vec<u8> {
    vec![
        opcode::SYSTEM_SET_PARAM,
        subtype::SYSTEM_SPEAK_TO_CHAT,
        on_off_to_wire(enabled),
        0x01,
    ]
}

/// Decodifica respuesta (`0xF7 0x0C val ...`) o notificación (`0xF9 0x0C val ...`) de Speak-to-Chat.
pub fn parse_speak_to_chat_enabled(payload: &[u8]) -> Result<bool> {
    validate_header(
        payload,
        3,
        &[opcode::SYSTEM_RET_PARAM, opcode::SYSTEM_NTFY_PARAM],
        Some(subtype::SYSTEM_SPEAK_TO_CHAT),
        "Speak-to-Chat enabled",
    )?;
    Ok(on_off_from_wire(payload[2]))
}

/// Construye la consulta de configuración extendida de Speak-to-Chat (`[0xFA, 0x0C]`).
pub fn build_get_speak_to_chat_config() -> Vec<u8> {
    vec![opcode::SYSTEM_GET_EXT_PARAM, subtype::SYSTEM_SPEAK_TO_CHAT]
}

/// Construye el comando de sensibilidad y tiempo de cierre de Speak-to-Chat (`[0xFC, 0x0C, sens, timeout]`).
pub fn build_set_speak_to_chat_config(
    sensitivity: SpeakToChatSensitivity,
    timeout: SpeakToChatTimeout,
) -> Vec<u8> {
    vec![
        opcode::SYSTEM_SET_EXT_PARAM,
        subtype::SYSTEM_SPEAK_TO_CHAT,
        sensitivity.to_wire(),
        timeout.to_wire(),
    ]
}

/// Decodifica respuesta (`0xFB 0x0C sens timeout`) o notificación (`0xFD 0x0C sens timeout`) de Speak-to-Chat.
pub fn parse_speak_to_chat_config(
    payload: &[u8],
) -> Result<(SpeakToChatSensitivity, SpeakToChatTimeout)> {
    validate_header(
        payload,
        4,
        &[opcode::SYSTEM_RET_EXT_PARAM, opcode::SYSTEM_NTFY_EXT_PARAM],
        Some(subtype::SYSTEM_SPEAK_TO_CHAT),
        "Speak-to-Chat config",
    )?;
    Ok((
        SpeakToChatSensitivity::from_wire(payload[2]),
        SpeakToChatTimeout::from_wire(payload[3]),
    ))
}

// --- System Settings (Wear detection, Auto Power-Off, Touch Panel, Sidetone) ---

/// Construye la consulta de pausa automática al quitarse los auriculares (`[0xF6, 0x01]`).
pub fn build_get_pause_when_taken_off() -> Vec<u8> {
    vec![opcode::SYSTEM_GET_PARAM, subtype::SYSTEM_PAUSE_WHEN_TAKEN_OFF]
}

/// Construye el comando de pausa automática al quitarse los auriculares (`[0xF8, 0x01, 0x00=ON|0x01=OFF]`).
pub fn build_set_pause_when_taken_off(enabled: bool) -> Vec<u8> {
    vec![
        opcode::SYSTEM_SET_PARAM,
        subtype::SYSTEM_PAUSE_WHEN_TAKEN_OFF,
        on_off_to_wire(enabled),
    ]
}

/// Decodifica respuesta (`0xF7 0x01 val`) o notificación (`0xF9 0x01 val`) de detección de uso.
pub fn parse_pause_when_taken_off(payload: &[u8]) -> Result<bool> {
    validate_header(
        payload,
        3,
        &[opcode::SYSTEM_RET_PARAM, opcode::SYSTEM_NTFY_PARAM],
        Some(subtype::SYSTEM_PAUSE_WHEN_TAKEN_OFF),
        "wear-pause",
    )?;
    Ok(on_off_from_wire(payload[2]))
}

/// Construye la consulta de apagado automático (`[0x26, 0x05]`).
pub fn build_get_auto_power_off() -> Vec<u8> {
    vec![opcode::POWER_GET_PARAM, subtype::POWER_AUTO_OFF]
}

/// Construye el comando de apagado automático (`[0x28, 0x05, primary, secondary]`).
pub fn build_set_auto_power_off(timeout: AutoPowerOffTimeout) -> Vec<u8> {
    let (primary, secondary) = timeout.to_wire();
    vec![
        opcode::POWER_SET_PARAM,
        subtype::POWER_AUTO_OFF,
        primary,
        secondary,
    ]
}

/// Decodifica respuesta (`0x27 0x05 a b`) o notificación (`0x29 0x05 a b`) de apagado automático.
pub fn parse_auto_power_off(payload: &[u8]) -> Result<AutoPowerOffTimeout> {
    validate_header(
        payload,
        4,
        &[opcode::POWER_RET_PARAM, opcode::POWER_NTFY_PARAM],
        Some(subtype::POWER_AUTO_OFF),
        "auto power-off",
    )?;
    Ok(AutoPowerOffTimeout::from_wire(payload[2], payload[3]))
}

/// Construye la consulta de un slot general de sistema (`[0xD6, slot]`: `0xD1` sidetone, `0xD2` Multipoint, `0xD3` táctil).
pub fn build_get_system_ext_slot(slot: u8) -> Vec<u8> {
    vec![opcode::SYSTEM_EXT_GET_PARAM, slot]
}

/// Construye el comando SET de un slot general de sistema (`[0xD8, slot, 0x00, 0x00=ON|0x01=OFF]`).
pub fn build_set_system_ext_slot(slot: u8, enabled: bool) -> Vec<u8> {
    vec![
        opcode::SYSTEM_EXT_SET_PARAM,
        slot,
        0x00,
        on_off_to_wire(enabled),
    ]
}

/// Decodifica respuesta (`0xD7`) o notificación (`0xD9`) de un slot general (`[op, slot, 0x00, 0x00=ON|0x01=OFF]`).
pub fn parse_system_ext_slot(payload: &[u8], expected_slot: u8) -> Result<bool> {
    validate_header(
        payload,
        4,
        &[opcode::SYSTEM_EXT_RET_PARAM, opcode::SYSTEM_EXT_NTFY_PARAM],
        Some(expected_slot),
        "system ext slot",
    )?;
    Ok(on_off_from_wire(payload[3]))
}

// --- Multipoint Device Management (Table 2 `DataMdrNo2`, `0x0E`) ---

/// Construye la consulta de lista de dispositivos Multipoint en Tabla 2 (`[0x36, 0x02]`).
pub fn build_get_multipoint_devices() -> Vec<u8> {
    vec![
        table2_opcode::MULTIPOINT_GET_DEVICES,
        subtype::MULTIPOINT_DEVICE_LIST,
    ]
}

/// Construye una acción Multipoint (`switch` o `disconnect`) en Tabla 2 (`0x3C`, `PERI_SET_EXTENDED_PARAM`):
/// - `switch`: `[0x3C, 0x01, MAC_ASCII(17)]` (`SOURCE_SWITCH_CONTROL`)
/// - `disconnect`: `[0x3C, 0x02, 0x00, MAC_ASCII(17)]` (`PAIRING_DEVICE_MANAGEMENT_WITH_BLUETOOTH_CLASS_OF_DEVICE` + `DISCONNECT`)
pub fn build_set_multipoint_device_action(action: u8, address: &str) -> Result<Vec<u8>> {
    let normalized = normalize_mac_ascii(address)?;
    let mut payload = Vec::with_capacity(3 + normalized.len());
    payload.push(table2_opcode::MULTIPOINT_SET_DEVICE);
    match action {
        subtype::MULTIPOINT_ACTION_SWITCH => {
            payload.push(subtype::MULTIPOINT_ACTION_SWITCH);
        }
        subtype::MULTIPOINT_ACTION_DISCONNECT => {
            payload.push(subtype::MULTIPOINT_DEVICE_LIST);
            payload.push(subtype::MULTIPOINT_CONNECTIVITY_DISCONNECT);
        }
        other => {
            return Err(Xm6Error::InvalidParameter(format!(
                "unsupported Multipoint action code 0x{other:02X}"
            )));
        }
    }
    payload.extend_from_slice(normalized.as_bytes());
    Ok(payload)
}

/// Serializa una lista de hosts Multipoint al formato oficial de Tabla 2 (`0x37 0x02` / `0x39 0x02`).
///
/// Layout Sony MDR v2 `PeripheralRetParamPairingDeviceManagementWithBluetoothClassOfDevice`:
/// `[reply_opcode, 0x02, count, (mac_ascii[17], connected_status(u8), cod[3], name_len(u8), name_utf8)*, playback_right_device(u8)]`.
pub fn encode_multipoint_devices_payload(
    reply_opcode: u8,
    devices: &[MultipointDevice],
) -> Vec<u8> {
    let capped = &devices[..devices.len().min(u8::MAX as usize)];
    let mut payload = vec![
        reply_opcode,
        subtype::MULTIPOINT_DEVICE_LIST,
        capped.len() as u8,
    ];
    let mut next_conn_id: u8 = 1;
    let mut playback_right_id: u8 = 0;

    for dev in capped {
        let mac_norm = normalize_mac_ascii(&dev.address)
            .unwrap_or_else(|_| "00:00:00:00:00:00".to_string());
        let conn_status = if dev.connected {
            let id = next_conn_id;
            next_conn_id = next_conn_id.saturating_add(1);
            if dev.active_playback {
                playback_right_id = id;
            }
            id
        } else {
            0x00
        };
        let name = dev.name.as_bytes();
        let name_len = name.len().min(u8::MAX as usize);

        payload.extend_from_slice(mac_norm.as_bytes());
        payload.push(conn_status);
        payload.extend_from_slice(&[0x00, 0x00, 0x00]); // Bluetooth Class of Device (3 bytes BE)
        payload.push(name_len as u8);
        payload.extend_from_slice(&name[..name_len]);
    }
    payload.push(playback_right_id);
    payload
}

/// Decodifica una respuesta (`0x37`) o notificación (`0x39`) de lista de dispositivos Multipoint (Tabla 2).
///
/// Soporta tanto `0x02` (con 3 bytes de `BluetoothClassOfDevice`, usado por WH-1000XM6) como `0x00`
/// (Classic BT sin Class-of-Device).
pub fn parse_multipoint_devices(payload: &[u8]) -> Result<Vec<MultipointDevice>> {
    validate_header(
        payload,
        3,
        &[
            table2_opcode::MULTIPOINT_RET_DEVICES,
            table2_opcode::MULTIPOINT_NTFY_DEVICES,
        ],
        None,
        "Table 2 Multipoint devices",
    )?;

    let subtype_byte = payload[1];
    let has_cod = match subtype_byte {
        subtype::MULTIPOINT_DEVICE_LIST => true,
        subtype::MULTIPOINT_DEVICE_LIST_CLASSIC => false,
        other => {
            return Err(Xm6Error::UnexpectedResponse(format!(
                "unexpected Table 2 Multipoint subtype 0x{other:02X}"
            )));
        }
    };

    let count = payload[2] as usize;
    let mut raw_entries: Vec<(String, u8, String)> = Vec::with_capacity(count);
    let mut idx = 3;
    let cod_len = if has_cod { 3 } else { 0 };

    for _ in 0..count {
        // Cada entrada: 17 bytes MAC ASCII + 1 byte connectedStatus + cod_len + 1 byte name_len.
        if idx + 17 + 1 + cod_len + 1 > payload.len() {
            return Err(Xm6Error::UnexpectedResponse(
                "truncated Multipoint device entry".into(),
            ));
        }
        let address = String::from_utf8_lossy(&payload[idx..idx + 17])
            .trim()
            .to_ascii_uppercase();
        idx += 17;
        let connected_status = payload[idx];
        idx += 1 + cod_len;
        let name_len = payload[idx] as usize;
        idx += 1;
        if idx + name_len > payload.len() {
            return Err(Xm6Error::UnexpectedResponse(
                "truncated Multipoint device name".into(),
            ));
        }
        let name = String::from_utf8_lossy(&payload[idx..idx + name_len]).to_string();
        idx += name_len;
        raw_entries.push((address, connected_status, name));
    }

    let playback_right_id = payload.get(idx).copied().unwrap_or(0);
    let devices = raw_entries
        .into_iter()
        .map(|(address, status, name)| MultipointDevice {
            address,
            name,
            connected: status != 0x00,
            active_playback: status != 0x00 && status == playback_right_id,
        })
        .collect();

    Ok(devices)
}

/// Valida y normaliza una dirección MAC Bluetooth al formato ASCII en mayúsculas `AA:BB:CC:DD:EE:FF`.
///
/// # Errores
/// Devuelve [`Xm6Error::InvalidParameter`] si no contiene exactamente 6 octetos hexadecimales de 2 dígitos.
pub fn normalize_mac_ascii(address: &str) -> Result<String> {
    let trimmed = address.trim().to_ascii_uppercase();
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() != 6
        || parts
            .iter()
            .any(|p| p.len() != 2 || u8::from_str_radix(p, 16).is_err())
    {
        return Err(Xm6Error::InvalidParameter(format!(
            "invalid Bluetooth MAC address '{address}' (expected AA:BB:CC:DD:EE:FF)"
        )));
    }
    Ok(trimmed)
}

/// Decodifica cualquier payload entrante de Tabla 1 (`DataMdr`) o Tabla 2 (`DataMdrNo2`) en un [`ProtocolEvent`].
///
/// Si el payload está vacío o no corresponde a un parser conocido, devuelve [`ProtocolEvent::Unknown`]
/// preservando los bytes crudos para diagnóstico.
pub fn decode_event(data_type: DataType, payload: &[u8]) -> ProtocolEvent {
    let Some(&op) = payload.first() else {
        return ProtocolEvent::Unknown {
            opcode: 0,
            payload: Vec::new(),
        };
    };

    if data_type == DataType::DataMdrNo2 {
        return parse_multipoint_devices(payload)
            .map(ProtocolEvent::MultipointDevices)
            .unwrap_or_else(|_| ProtocolEvent::Unknown {
                opcode: op,
                payload: payload.to_vec(),
            });
    }

    let sub = payload.get(1).copied();
    let decoded = match (op, sub) {
        (opcode::BATTERY_RET_STATUS | opcode::BATTERY_NTFY_STATUS, _) => {
            parse_battery(payload).ok().map(ProtocolEvent::Battery)
        }
        (opcode::POWER_RET_PARAM | opcode::POWER_NTFY_PARAM, _) => {
            parse_auto_power_off(payload).ok().map(ProtocolEvent::AutoPowerOff)
        }
        (opcode::NCASM_RET_PARAM | opcode::NCASM_NTFY_PARAM, _) => {
            parse_noise_control(payload).ok().map(ProtocolEvent::NoiseControl)
        }
        (opcode::EQ_RET_PARAM | opcode::EQ_NTFY_PARAM, _) => {
            parse_eq(payload).ok().map(ProtocolEvent::Eq)
        }
        (opcode::AUDIO_RET_PARAM | opcode::AUDIO_NTFY_PARAM, _) => {
            parse_dsee(payload).ok().map(ProtocolEvent::Dsee)
        }
        (
            opcode::SYSTEM_RET_PARAM | opcode::SYSTEM_NTFY_PARAM,
            Some(subtype::SYSTEM_SPEAK_TO_CHAT),
        ) => parse_speak_to_chat_enabled(payload)
            .ok()
            .map(ProtocolEvent::SpeakToChatEnabled),
        (
            opcode::SYSTEM_RET_PARAM | opcode::SYSTEM_NTFY_PARAM,
            Some(subtype::SYSTEM_PAUSE_WHEN_TAKEN_OFF),
        ) => parse_pause_when_taken_off(payload)
            .ok()
            .map(ProtocolEvent::PauseWhenTakenOff),
        (opcode::SYSTEM_RET_EXT_PARAM | opcode::SYSTEM_NTFY_EXT_PARAM, _) => {
            parse_speak_to_chat_config(payload)
                .ok()
                .map(|(sensitivity, timeout)| ProtocolEvent::SpeakToChatConfig {
                    sensitivity,
                    timeout,
                })
        }
        (
            opcode::SYSTEM_EXT_RET_PARAM | opcode::SYSTEM_EXT_NTFY_PARAM,
            Some(subtype::SLOT_TOUCH_PANEL),
        ) => parse_system_ext_slot(payload, subtype::SLOT_TOUCH_PANEL)
            .ok()
            .map(ProtocolEvent::TouchPanel),
        (
            opcode::SYSTEM_EXT_RET_PARAM | opcode::SYSTEM_EXT_NTFY_PARAM,
            Some(subtype::SLOT_SIDETONE),
        ) => parse_system_ext_slot(payload, subtype::SLOT_SIDETONE)
            .ok()
            .map(ProtocolEvent::Sidetone),
        (
            opcode::SYSTEM_EXT_RET_PARAM | opcode::SYSTEM_EXT_NTFY_PARAM,
            Some(subtype::SLOT_MULTIPOINT_MODE),
        ) => parse_system_ext_slot(payload, subtype::SLOT_MULTIPOINT_MODE)
            .ok()
            .map(ProtocolEvent::MultipointEnabled),
        _ => None,
    };

    decoded.unwrap_or_else(|| ProtocolEvent::Unknown {
        opcode: op,
        payload: payload.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifica el ida y vuelta de control de ruido en modo Sonido Ambiente con Auto Ambient.
    #[test]
    fn encode_and_decode_noise_control_ambient() {
        let desired = NoiseControlState {
            mode: NoiseControlMode::Ambient,
            ambient_level: 15,
            focus_on_voice: true,
            auto_ambient: true,
            adaptive_sensitivity: AdaptiveSensitivity::High,
        };
        let mut payload = build_set_noise_control(desired).unwrap();
        assert_eq!(
            payload,
            vec![0x68, 0x19, 0x01, 0x01, 0x01, 0x01, 15, 0x01, 0x01]
        );
        payload[0] = opcode::NCASM_RET_PARAM;
        let parsed = parse_noise_control(&payload).unwrap();
        assert_eq!(parsed, desired);
    }

    /// Comprueba el rechazo de niveles de sonido ambiente fuera de `1..=20`.
    #[test]
    fn reject_invalid_ambient_level() {
        let invalid = NoiseControlState {
            mode: NoiseControlMode::Ambient,
            ambient_level: 25,
            ..Default::default()
        };
        assert!(build_set_noise_control(invalid).is_err());
    }

    /// Verifica codificación y decodificación de las 10 bandas del ecualizador XM6.
    #[test]
    fn encode_and_decode_10_band_eq() {
        let bands = [-6, -4, -2, 0, 1, 2, 3, 4, 5, 6];
        let mut payload = build_set_eq_bands(EqPreset::Custom1, &bands).unwrap();
        assert_eq!(
            payload,
            vec![0x58, 0x00, 0xA1, 0x0A, 0, 2, 4, 6, 7, 8, 9, 10, 11, 12]
        );
        payload[0] = opcode::EQ_RET_PARAM;
        let parsed = parse_eq(&payload).unwrap();
        assert_eq!(parsed.preset, EqPreset::Custom1);
        assert_eq!(parsed.bands_db, bands.to_vec());
    }

    /// Comprueba que `parse_eq` satura correctamente bytes crudos `> 12` (incluyendo `0xFF`) a `+6 dB`.
    #[test]
    fn parse_eq_saturates_high_raw_bytes_without_sign_wrap() {
        let payload = [opcode::EQ_RET_PARAM, 0x00, 0xA0, 0x03, 0x00, 0x0C, 0xFF];
        let parsed = parse_eq(&payload).unwrap();
        assert_eq!(parsed.bands_db, vec![-6, 6, 6]);
    }

    /// Comprueba el rechazo de edición de bandas sobre presets no personalizables.
    #[test]
    fn reject_band_edit_on_non_custom_preset() {
        let bands = [0; 10];
        assert!(build_set_eq_bands(EqPreset::Off, &bands).is_err());
        assert!(build_set_eq_bands(EqPreset::Bright, &bands).is_err());
    }

    /// Verifica el parseo de capacidades de EQ del WH-1000XM6 (10 bandas, 13 pasos).
    #[test]
    fn parse_eq_capability_xm6_layout() {
        let payload = vec![
            0x51, 0x04, 0x0A, 0x0D, 0x03, // 10 bands, 13 steps, 3 presets
            0x00, 0x00, // Off
            0xA0, 0x00, // Custom
            0xA1, 0x00, // Custom 1
        ];
        let cap = parse_eq_capability(&payload).unwrap();
        assert_eq!(cap.band_count, 10);
        assert_eq!(cap.step_count, 13);
        assert_eq!(
            cap.presets,
            vec![EqPreset::Off, EqPreset::Custom, EqPreset::Custom1]
        );
    }

    /// Verifica el parseo de batería y estado de carga.
    #[test]
    fn parse_battery_reply() {
        let state = parse_battery(&[0x23, 0x00, 87, 0x01]).unwrap();
        assert_eq!(
            state,
            BatteryState {
                level: 87,
                charging: true
            }
        );
    }

    /// Verifica el parseo de respuestas y notificaciones DSEE Extreme.
    #[test]
    fn parse_dsee_reply() {
        assert_eq!(parse_dsee(&[0xE7, 0x01, 0x01]).unwrap(), DseeMode::Auto);
        assert_eq!(parse_dsee(&[0xE9, 0x01, 0x00]).unwrap(), DseeMode::Off);
    }

    /// Verifica codificación y decodificación de Speak-to-Chat (interruptor 4B invertido y configuración).
    #[test]
    fn encode_and_decode_speak_to_chat() {
        let mut en_payload = build_set_speak_to_chat_enabled(true);
        assert_eq!(en_payload, vec![0xF8, 0x0C, 0x00, 0x01]);
        en_payload[0] = opcode::SYSTEM_RET_PARAM;
        assert!(parse_speak_to_chat_enabled(&en_payload).unwrap());

        let mut cfg_payload =
            build_set_speak_to_chat_config(SpeakToChatSensitivity::High, SpeakToChatTimeout::Long);
        assert_eq!(cfg_payload, vec![0xFC, 0x0C, 0x01, 0x02]);
        cfg_payload[0] = opcode::SYSTEM_RET_EXT_PARAM;
        let (sens, timeout) = parse_speak_to_chat_config(&cfg_payload).unwrap();
        assert_eq!(sens, SpeakToChatSensitivity::High);
        assert_eq!(timeout, SpeakToChatTimeout::Long);
    }

    /// Verifica codificación y decodificación de ajustes de sistema (wear-pause, auto-off y slots XM6).
    #[test]
    fn encode_and_decode_system_settings() {
        let mut wear = build_set_pause_when_taken_off(false);
        assert_eq!(wear, vec![0xF8, 0x01, 0x01]);
        wear[0] = opcode::SYSTEM_RET_PARAM;
        assert!(!parse_pause_when_taken_off(&wear).unwrap());

        let mut apo = build_set_auto_power_off(AutoPowerOffTimeout::WhenTakenOff);
        assert_eq!(apo, vec![0x28, 0x05, 0x10, 0x00]);
        apo[0] = opcode::POWER_RET_PARAM;
        assert_eq!(
            parse_auto_power_off(&apo).unwrap(),
            AutoPowerOffTimeout::WhenTakenOff
        );

        let mut touch = build_set_system_ext_slot(subtype::SLOT_TOUCH_PANEL, true);
        assert_eq!(touch, vec![0xD8, 0xD3, 0x00, 0x00]);
        touch[0] = opcode::SYSTEM_EXT_RET_PARAM;
        assert!(parse_system_ext_slot(&touch, subtype::SLOT_TOUCH_PANEL).unwrap());
    }

    /// Verifica serialización/parseo de lista Multipoint y normalización de MAC en acciones Tabla 2 (`0x3C`).
    #[test]
    fn encode_and_decode_table2_multipoint_devices() {
        let devices = vec![
            MultipointDevice {
                address: "11:22:33:44:55:66".into(),
                name: "ThinkPad Linux".into(),
                connected: true,
                active_playback: true,
            },
            MultipointDevice {
                address: "AA:BB:CC:DD:EE:FF".into(),
                name: "Pixel 9".into(),
                connected: true,
                active_playback: false,
            },
        ];
        let wire =
            encode_multipoint_devices_payload(table2_opcode::MULTIPOINT_RET_DEVICES, &devices);
        let parsed = parse_multipoint_devices(&wire).unwrap();
        assert_eq!(parsed, devices);

        let switch = build_set_multipoint_device_action(
            subtype::MULTIPOINT_ACTION_SWITCH,
            "aa:bb:cc:dd:ee:ff",
        )
        .unwrap();
        assert_eq!(&switch[..2], &[0x3C, 0x01]);
        assert_eq!(&switch[2..], b"AA:BB:CC:DD:EE:FF");

        let disconnect = build_set_multipoint_device_action(
            subtype::MULTIPOINT_ACTION_DISCONNECT,
            "aa:bb:cc:dd:ee:ff",
        )
        .unwrap();
        assert_eq!(&disconnect[..3], &[0x3C, 0x02, 0x00]);
        assert_eq!(&disconnect[3..], b"AA:BB:CC:DD:EE:FF");
    }

    /// Comprueba el despacho de eventos en `decode_event` y validación de direcciones MAC.
    #[test]
    fn decodes_events_and_validates_macs() {
        assert_eq!(
            normalize_mac_ascii(" aa:bb:cc:11:22:33 ").unwrap(),
            "AA:BB:CC:11:22:33"
        );
        assert!(normalize_mac_ascii("AA:BB:CC").is_err());
        assert!(normalize_mac_ascii("GG:BB:CC:11:22:33").is_err());

        assert_eq!(
            decode_event(DataType::DataMdr, &[opcode::SYSTEM_EXT_NTFY_PARAM, subtype::SLOT_SIDETONE, 0x00, 0x00]),
            ProtocolEvent::Sidetone(true)
        );
        assert_eq!(
            decode_event(DataType::DataMdr, &[]),
            ProtocolEvent::Unknown {
                opcode: 0,
                payload: Vec::new()
            }
        );
        assert!(matches!(
            decode_event(DataType::DataMdrNo2, &[0xFF, 0x00]),
            ProtocolEvent::Unknown { opcode: 0xFF, .. }
        ));
    }

    /// Verifica que la guardia de seguridad bloquea factory reset y opcodes de reinicio/firmware.
    #[test]
    fn safety_guard_blocks_dangerous_opcodes() {
        assert!(assert_safe_payload(DataType::DataMdr, &[0xF8, 0x09, 0x01]).is_err());
        assert!(assert_safe_payload(DataType::DataMdr, &[0x98, 0x00]).is_err());
        assert!(assert_safe_payload(DataType::DataMdr, &[0x96, 0x00]).is_err());
        assert!(assert_safe_payload(DataType::DataMdr, &[0xB8, 0x00]).is_err());
        assert!(assert_safe_payload(DataType::DataMdr, &[0xF8, 0x0C, 0x01]).is_ok());
        assert!(assert_safe_payload(DataType::DataMdrNo2, &[0x36, 0x01]).is_ok());
    }
}
