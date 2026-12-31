//! Tipos de dominio y conversiones de protocolo para Sony WH-1000XM6.
//!
//! Modela el estado de batería, control de ruido (ANC / Sonido Ambiente / Auto Ambient),
//! ecualizador de 10 bandas (`31 Hz .. 16 kHz`, `-6..=+6 dB` sin Clear Bass separado),
//! DSEE Extreme, Speak-to-Chat, ajustes del sistema, Multipoint y [`ProtocolEvent`].
//!
//! > **Nota sobre hardware real**: varios identificadores de cable (por ejemplo los IDs
//! > de [`EqPreset`] en `0x10..=0x13` y `0xA0..=0xA2`, los bytes de [`SpeakToChatSensitivity`],
//! > [`SpeakToChatTimeout`] y [`AutoPowerOffTimeout`]) están marcados como
//! > `[No verificado en hardware real]` y deberán confirmarse con capturas `--debug-protocol`.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Frecuencias centrales oficiales del ecualizador de 10 bandas del WH-1000XM6 (en Hz).
pub const XM6_EQ_BAND_FREQUENCIES_HZ: [u32; 10] = [
    31, 63, 125, 250, 500, 1_000, 2_000, 4_000, 8_000, 16_000,
];

/// Ganancia mínima por banda del ecualizador del WH-1000XM6 (en dB).
pub const XM6_EQ_MIN_DB: i8 = -6;
/// Ganancia máxima por banda del ecualizador del WH-1000XM6 (en dB).
pub const XM6_EQ_MAX_DB: i8 = 6;
/// Desplazamiento aplicado para convertir dB con signo (`-6..=+6`) a byte crudo (`0..=12`).
pub const XM6_EQ_RAW_OFFSET: i8 = 6;

/// Porcentaje de batería e indicador de carga reportados por los auriculares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryState {
    /// Porcentaje de batería acotado a `0..=100`.
    pub level: u8,
    /// `true` cuando los auriculares están conectados a alimentación USB-C cargando.
    pub charging: bool,
}

/// Modo principal de control de ruido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseControlMode {
    /// Control de ruido desactivado (pasivo).
    Off,
    /// Cancelación Activa de Ruido (ANC).
    NoiseCancelling,
    /// Modo Sonido Ambiente (transparencia configurable de 1 a 20).
    Ambient,
}

impl fmt::Display for NoiseControlMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => write!(f, "Off"),
            Self::NoiseCancelling => write!(f, "ANC"),
            Self::Ambient => write!(f, "Ambient"),
        }
    }
}

/// Sensibilidad del ajuste automático de Sonido Ambiente (*Auto Ambient Sound*) en WH-1000XM6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdaptiveSensitivity {
    /// Sensibilidad estándar (`0x00`).
    Standard,
    /// Sensibilidad alta (`0x01`).
    High,
    /// Sensibilidad baja (`0x02`).
    Low,
}

impl AdaptiveSensitivity {
    /// Convierte la sensibilidad adaptativa a su byte en el payload `0x68 0x19`.
    pub fn to_wire(self) -> u8 {
        match self {
            Self::Standard => 0x00,
            Self::High => 0x01,
            Self::Low => 0x02,
        }
    }

    /// Decodifica el byte de sensibilidad adaptativa recibido en `0x67`/`0x69 0x19`.
    pub fn from_wire(value: u8) -> Self {
        match value {
            0x01 => Self::High,
            0x02 => Self::Low,
            _ => Self::Standard,
        }
    }
}

impl fmt::Display for AdaptiveSensitivity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Standard => write!(f, "Estándar"),
            Self::High => write!(f, "Alta"),
            Self::Low => write!(f, "Baja"),
        }
    }
}

/// Estado completo de Cancelación de Ruido / Sonido Ambiente para WH-1000XM6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoiseControlState {
    /// Modo activo (`Off`, `NoiseCancelling` o `Ambient`).
    pub mode: NoiseControlMode,
    /// Nivel de transparencia en Sonido Ambiente (`1..=20`, o `0` si no está en modo `Ambient`).
    pub ambient_level: u8,
    /// Prioridad a voces humanas (*Focus on Voice*).
    pub focus_on_voice: bool,
    /// Ajuste adaptativo automático de sonido ambiente (*Auto Ambient Sound*, propio de XM6).
    pub auto_ambient: bool,
    /// Sensibilidad del algoritmo adaptativo cuando `auto_ambient` está activo.
    pub adaptive_sensitivity: AdaptiveSensitivity,
}

impl Default for NoiseControlState {
    fn default() -> Self {
        Self {
            mode: NoiseControlMode::NoiseCancelling,
            ambient_level: 10,
            focus_on_voice: false,
            auto_ambient: false,
            adaptive_sensitivity: AdaptiveSensitivity::Standard,
        }
    }
}

/// Identificador de preset de ecualizador en Sony MDR v2.
///
/// > **\[No verificado en hardware real\]**: los IDs `0x10..=0x13` (`Heavy`, `Clear`, `Hard`, `Soft`)
/// > y `0xA0..=0xA2` (`Custom`, `Custom1`, `Custom2`) deben validarse frente a `EQ_RET_CAPABILITY`
/// > de un WH-1000XM6 físico mediante `--debug-protocol`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EqPreset {
    /// Ecualizador apagado (`0x00`).
    Off,
    /// Perfil brillante (`0x01`).
    Bright,
    /// Perfil enérgico (`0x02`).
    Excited,
    /// Perfil suave/cálido (`0x03`).
    Mellow,
    /// Perfil relajado (`0x04`).
    Relaxed,
    /// Realce vocal (`0x05`).
    Vocal,
    /// Realce de agudos (`0x06`).
    TrebleBoost,
    /// Realce de graves (`0x07`).
    BassBoost,
    /// Optimizado para voz hablada/podcasts (`0x08`).
    Speech,
    /// Perfil pesado (`0x10`) — `[No verificado en hardware real]`.
    Heavy,
    /// Perfil nítido (`0x11`) — `[No verificado en hardware real]`.
    Clear,
    /// Perfil contundente (`0x12`) — `[No verificado en hardware real]`.
    Hard,
    /// Perfil blando (`0x13`) — `[No verificado en hardware real]`.
    Soft,
    /// Banco personalizable principal (`0xA0`) — `[No verificado en hardware real]`.
    Custom,
    /// Banco personalizable 1 (`0xA1`) — `[No verificado en hardware real]`.
    Custom1,
    /// Banco personalizable 2 (`0xA2`) — `[No verificado en hardware real]`.
    Custom2,
    /// Cualquier identificador de firmware no catalogado, preservado sin pérdida.
    Unknown(u8),
}

impl EqPreset {
    /// Convierte el preset a su byte identificador en MDR v2 (`0x57`/`0x58`/`0x59`).
    pub fn to_wire(self) -> u8 {
        match self {
            Self::Off => 0x00,
            Self::Bright => 0x01,
            Self::Excited => 0x02,
            Self::Mellow => 0x03,
            Self::Relaxed => 0x04,
            Self::Vocal => 0x05,
            Self::TrebleBoost => 0x06,
            Self::BassBoost => 0x07,
            Self::Speech => 0x08,
            Self::Heavy => 0x10,
            Self::Clear => 0x11,
            Self::Hard => 0x12,
            Self::Soft => 0x13,
            Self::Custom => 0xA0,
            Self::Custom1 => 0xA1,
            Self::Custom2 => 0xA2,
            Self::Unknown(v) => v,
        }
    }

    /// Decodifica el byte identificador de preset recibido del auricular.
    pub fn from_wire(value: u8) -> Self {
        match value {
            0x00 => Self::Off,
            0x01 => Self::Bright,
            0x02 => Self::Excited,
            0x03 => Self::Mellow,
            0x04 => Self::Relaxed,
            0x05 => Self::Vocal,
            0x06 => Self::TrebleBoost,
            0x07 => Self::BassBoost,
            0x08 => Self::Speech,
            0x10 => Self::Heavy,
            0x11 => Self::Clear,
            0x12 => Self::Hard,
            0x13 => Self::Soft,
            0xA0 => Self::Custom,
            0xA1 => Self::Custom1,
            0xA2 => Self::Custom2,
            other => Self::Unknown(other),
        }
    }

    /// Devuelve `true` si el WH-1000XM6 permite editar directamente las 10 bandas en este preset.
    pub fn is_editable(self) -> bool {
        matches!(self, Self::Custom | Self::Custom1 | Self::Custom2)
    }

    /// Interpreta un nombre legible de CLI (insensible a mayúsculas, acepta guiones y guiones bajos).
    pub fn parse_name(input: &str) -> Option<Self> {
        let normalized = input.trim().to_ascii_lowercase().replace('-', "_");
        match normalized.as_str() {
            "off" => Some(Self::Off),
            "bright" => Some(Self::Bright),
            "excited" => Some(Self::Excited),
            "mellow" => Some(Self::Mellow),
            "relaxed" => Some(Self::Relaxed),
            "vocal" => Some(Self::Vocal),
            "treble" | "treble_boost" => Some(Self::TrebleBoost),
            "bass" | "bass_boost" => Some(Self::BassBoost),
            "speech" => Some(Self::Speech),
            "heavy" => Some(Self::Heavy),
            "clear" => Some(Self::Clear),
            "hard" => Some(Self::Hard),
            "soft" => Some(Self::Soft),
            "custom" => Some(Self::Custom),
            "custom1" | "custom_1" => Some(Self::Custom1),
            "custom2" | "custom_2" => Some(Self::Custom2),
            _ => None,
        }
    }
}

impl fmt::Display for EqPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => write!(f, "Off"),
            Self::Bright => write!(f, "Bright"),
            Self::Excited => write!(f, "Excited"),
            Self::Mellow => write!(f, "Mellow"),
            Self::Relaxed => write!(f, "Relaxed"),
            Self::Vocal => write!(f, "Vocal"),
            Self::TrebleBoost => write!(f, "Treble Boost"),
            Self::BassBoost => write!(f, "Bass Boost"),
            Self::Speech => write!(f, "Speech"),
            Self::Heavy => write!(f, "Heavy"),
            Self::Clear => write!(f, "Clear"),
            Self::Hard => write!(f, "Hard"),
            Self::Soft => write!(f, "Soft"),
            Self::Custom => write!(f, "Custom"),
            Self::Custom1 => write!(f, "Custom 1"),
            Self::Custom2 => write!(f, "Custom 2"),
            Self::Unknown(id) => write!(f, "Unknown(0x{id:02X})"),
        }
    }
}

/// Capacidades anunciadas por el subsistema de ecualización del auricular (`0x51`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EqCapabilities {
    /// Número de bandas configurables (10 en WH-1000XM6).
    pub band_count: u8,
    /// Número de pasos discretos de ganancia por banda (13 pasos: `-6..=+6` dB).
    pub step_count: u8,
    /// Presets soportados reportados por el firmware.
    pub presets: Vec<EqPreset>,
}

/// Configuración activa del ecualizador (preset y 10 bandas con signo `-6..=+6` dB en WH-1000XM6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EqState {
    /// Preset actualmente seleccionado.
    pub preset: EqPreset,
    /// Ganancias en dB por banda (31 Hz .. 16 kHz); puede ir vacío si el preset no reporta bandas.
    pub bands_db: Vec<i8>,
}

impl Default for EqState {
    fn default() -> Self {
        Self {
            preset: EqPreset::Off,
            bands_db: vec![0; 10],
        }
    }
}

/// Modo de escalado de audio por IA DSEE Extreme (`0xE6..0xE9 0x01`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DseeMode {
    /// DSEE Extreme desactivado (`0x00`).
    Off,
    /// DSEE Extreme automático/activado (`0x01`).
    Auto,
}

impl DseeMode {
    /// Convierte el modo DSEE a su byte en el protocolo MDR v2.
    pub fn to_wire(self) -> u8 {
        match self {
            Self::Off => 0x00,
            Self::Auto => 0x01,
        }
    }

    /// Decodifica el byte DSEE recibido del auricular (`0x00` = `Off`, distinto de cero = `Auto`).
    pub fn from_wire(value: u8) -> Self {
        if value == 0x00 {
            Self::Off
        } else {
            Self::Auto
        }
    }
}

impl fmt::Display for DseeMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => write!(f, "Off"),
            Self::Auto => write!(f, "Auto (On)"),
        }
    }
}

/// Sensibilidad de detección de voz para Speak-to-Chat.
///
/// > **\[No verificado en hardware real\]**: los valores `0x00/0x01/0x02` en `0xFC 0x0C`
/// > están validados contra el simulador y deben confirmarse con un WH-1000XM6 físico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakToChatSensitivity {
    /// Detección automática (`0x00`).
    Auto,
    /// Sensibilidad alta (`0x01`).
    High,
    /// Sensibilidad baja (`0x02`).
    Low,
}

impl SpeakToChatSensitivity {
    /// Convierte la sensibilidad a su byte en el payload extendido `0xFC 0x0C`.
    pub fn to_wire(self) -> u8 {
        match self {
            Self::Auto => 0x00,
            Self::High => 0x01,
            Self::Low => 0x02,
        }
    }

    /// Decodifica el byte de sensibilidad recibido en `0xFB`/`0xFD 0x0C`.
    pub fn from_wire(value: u8) -> Self {
        match value {
            0x01 => Self::High,
            0x02 => Self::Low,
            _ => Self::Auto,
        }
    }
}

impl fmt::Display for SpeakToChatSensitivity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Auto => write!(f, "Auto"),
            Self::High => write!(f, "Alta"),
            Self::Low => write!(f, "Baja"),
        }
    }
}

/// Tiempo de espera antes de cerrar automáticamente Speak-to-Chat tras dejar de hablar.
///
/// > **\[No verificado en hardware real\]**: los valores `0x00..=0x03` en `0xFC 0x0C`
/// > requieren confirmación con un WH-1000XM6 físico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeakToChatTimeout {
    /// Cierre corto (~5 segundos, `0x00`).
    Short,
    /// Cierre estándar (~15 segundos, `0x01`).
    Standard,
    /// Cierre largo (~30 segundos, `0x02`).
    Long,
    /// No cerrar automáticamente (`0x03`).
    Off,
}

impl SpeakToChatTimeout {
    /// Convierte el tiempo de cierre a su byte en el payload extendido `0xFC 0x0C`.
    pub fn to_wire(self) -> u8 {
        match self {
            Self::Short => 0x00,
            Self::Standard => 0x01,
            Self::Long => 0x02,
            Self::Off => 0x03,
        }
    }

    /// Decodifica el byte de tiempo de cierre recibido en `0xFB`/`0xFD 0x0C`.
    pub fn from_wire(value: u8) -> Self {
        match value {
            0x00 => Self::Short,
            0x01 => Self::Standard,
            0x02 => Self::Long,
            _ => Self::Off,
        }
    }
}

impl fmt::Display for SpeakToChatTimeout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Short => write!(f, "Corto (~5s)"),
            Self::Standard => write!(f, "Estándar (~15s)"),
            Self::Long => write!(f, "Largo (~30s)"),
            Self::Off => write!(f, "No cerrar automáticamente"),
        }
    }
}

/// Configuración completa de Speak-to-Chat en WH-1000XM6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeakToChatState {
    /// Indica si Speak-to-Chat está habilitado.
    pub enabled: bool,
    /// Sensibilidad del detector de voz.
    pub sensitivity: SpeakToChatSensitivity,
    /// Tiempo hasta reanudar reproducción tras dejar de hablar.
    pub timeout: SpeakToChatTimeout,
}

impl Default for SpeakToChatState {
    fn default() -> Self {
        Self {
            enabled: false,
            sensitivity: SpeakToChatSensitivity::Auto,
            timeout: SpeakToChatTimeout::Standard,
        }
    }
}

/// Temporizador de apagado automático (*Auto Power-Off*) en WH-1000XM6.
///
/// > **\[No verificado en hardware real\]**: los pares `(enabled, element_id)` usados en
/// > `0x28 0x05` (`0x10`, `0x11`, `0x00..=0x03`) deben verificarse con hardware físico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoPowerOffTimeout {
    /// Apagado automático desactivado.
    Off,
    /// Apagar automáticamente al quitarse los auriculares.
    WhenTakenOff,
    /// Apagar tras 5 minutos de inactividad.
    After5Min,
    /// Apagar tras 30 minutos de inactividad.
    After30Min,
    /// Apagar tras 1 hora de inactividad.
    After1Hour,
    /// Apagar tras 3 horas de inactividad.
    After3Hours,
}

impl AutoPowerOffTimeout {
    /// Devuelve el par `(enabled_byte, element_id_byte)` para Sony MDR v2 `0x28 0x05`.
    pub fn to_wire(self) -> (u8, u8) {
        match self {
            Self::Off => (0x00, 0x10),
            Self::After5Min => (0x01, 0x00),
            Self::After30Min => (0x01, 0x01),
            Self::After1Hour => (0x01, 0x02),
            Self::After3Hours => (0x01, 0x03),
            Self::WhenTakenOff => (0x01, 0x11),
        }
    }

    /// Decodifica el par `(enabled, element_id)` recibido en `0x27`/`0x29 0x05`.
    pub fn from_wire(enabled: u8, element_id: u8) -> Self {
        if enabled == 0x00 || element_id == 0x10 {
            return Self::Off;
        }
        match element_id {
            0x00 => Self::After5Min,
            0x01 => Self::After30Min,
            0x02 => Self::After1Hour,
            0x03 => Self::After3Hours,
            0x11 => Self::WhenTakenOff,
            _ => Self::WhenTakenOff,
        }
    }
}

impl fmt::Display for AutoPowerOffTimeout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => write!(f, "Desactivado"),
            Self::WhenTakenOff => write!(f, "Al quitarse los auriculares"),
            Self::After5Min => write!(f, "5 minutos"),
            Self::After30Min => write!(f, "30 minutos"),
            Self::After1Hour => write!(f, "1 hora"),
            Self::After3Hours => write!(f, "3 horas"),
        }
    }
}

/// Ajustes de sistema del WH-1000XM6 (cada campo es opcional por si el firmware omite una respuesta).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemSettings {
    /// Pausar reproducción automáticamente al quitarse los auriculares.
    pub pause_when_taken_off: Option<bool>,
    /// Temporizador de apagado automático.
    pub auto_power_off: Option<AutoPowerOffTimeout>,
    /// Estado del panel táctil del auricular derecho.
    pub touch_panel_enabled: Option<bool>,
    /// Escuchar la propia voz durante llamadas (*Sidetone* / *Voice Pickup*).
    pub sidetone_enabled: Option<bool>,
}

impl SystemSettings {
    /// Devuelve una instantánea con todos los campos desconocidos (`None`).
    ///
    /// Útil al fusionar actualizaciones parciales en caché sin inventar valores por defecto.
    pub const fn empty() -> Self {
        Self {
            pause_when_taken_off: None,
            auto_power_off: None,
            touch_panel_enabled: None,
            sidetone_enabled: None,
        }
    }
}

impl Default for SystemSettings {
    fn default() -> Self {
        Self {
            pause_when_taken_off: Some(true),
            auto_power_off: Some(AutoPowerOffTimeout::WhenTakenOff),
            touch_panel_enabled: Some(true),
            sidetone_enabled: Some(false),
        }
    }
}

/// Host emparejado o conectado en Sony Multipoint (Tabla 2 `0x0E`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultipointDevice {
    /// Dirección MAC Bluetooth del host (`AA:BB:CC:DD:EE:FF`).
    pub address: String,
    /// Nombre visible del host reportado por el auricular.
    pub name: String,
    /// `true` si el host mantiene actualmente enlace Bluetooth activo.
    pub connected: bool,
    /// `true` si el host es la fuente de reproducción de audio activa.
    pub active_playback: bool,
}

/// Configuración de Multipoint y lista de hosts emparejados/conectados.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultipointState {
    /// Indica si la conexión simultánea a 2 dispositivos está habilitada.
    pub enabled: Option<bool>,
    /// Lista de dispositivos reportados por Tabla 2 (`0x0E`).
    pub devices: Vec<MultipointDevice>,
}

/// Metadatos estáticos de identificación consultados tras el handshake inicial.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// Nombre del modelo (ej. `"WH-1000XM6"`).
    pub model_name: Option<String>,
    /// Versión de firmware instalada en los auriculares.
    pub firmware_version: Option<String>,
    /// Versión de protocolo MDR reportada en el handshake (ej. `"2.0"`).
    pub protocol_version: Option<String>,
}

/// Instantánea agregada del estado completo de los Sony WH-1000XM6.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceState {
    /// Identificación del modelo, firmware y versión de protocolo.
    pub info: DeviceInfo,
    /// Nivel de batería y estado de carga.
    pub battery: Option<BatteryState>,
    /// Estado actual de ANC / Sonido Ambiente.
    pub noise_control: Option<NoiseControlState>,
    /// Preset y bandas actuales del ecualizador.
    pub eq: Option<EqState>,
    /// Capacidades del ecualizador (bandas, pasos y presets soportados).
    pub eq_capabilities: Option<EqCapabilities>,
    /// Estado de DSEE Extreme.
    pub dsee: Option<DseeMode>,
    /// Configuración actual de Speak-to-Chat.
    pub speak_to_chat: Option<SpeakToChatState>,
    /// Ajustes de sistema (detección de uso, apagado automático, táctil, sidetone).
    pub system: Option<SystemSettings>,
    /// Estado de Multipoint y lista de dispositivos.
    pub multipoint: Option<MultipointState>,
}

/// Eventos asíncronos o consultados decodificados de tramas MDR v2 o del ciclo de vida del daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum ProtocolEvent {
    /// Actualización de batería (`0x23`/`0x25`).
    Battery(BatteryState),
    /// Cambio de control de ruido, p. ej. al pulsar el botón físico NC/AMB (`0x67`/`0x69`).
    NoiseControl(NoiseControlState),
    /// Cambio de preset o bandas de ecualizador (`0x57`/`0x59`).
    Eq(EqState),
    /// Cambio de modo DSEE Extreme (`0xE7`/`0xE9`).
    Dsee(DseeMode),
    /// Activación o desactivación de Speak-to-Chat (`0xF7`/`0xF9 0x0C`).
    SpeakToChatEnabled(bool),
    /// Cambio de sensibilidad y tiempo de cierre de Speak-to-Chat (`0xFB`/`0xFD 0x0C`).
    SpeakToChatConfig {
        /// Nueva sensibilidad de detección de voz.
        sensitivity: SpeakToChatSensitivity,
        /// Nuevo tiempo de cierre automático.
        timeout: SpeakToChatTimeout,
    },
    /// Cambio en la pausa automática al quitarse los auriculares (`0xF7`/`0xF9 0x01`).
    PauseWhenTakenOff(bool),
    /// Cambio en el temporizador de apagado automático (`0x27`/`0x29 0x05`).
    AutoPowerOff(AutoPowerOffTimeout),
    /// Cambio en el estado del panel táctil (`0xD7`/`0xD9 0x01`).
    TouchPanel(bool),
    /// Cambio en el estado de sidetone (`0xD7`/`0xD9 0x02`).
    Sidetone(bool),
    /// Activación o desactivación del modo Multipoint (`0xD7`/`0xD9 0x03`).
    MultipointEnabled(bool),
    /// Lista actualizada de hosts Multipoint desde Tabla 2 (`0x0E`, `0x37`/`0x39`).
    MultipointDevices(Vec<MultipointDevice>),
    /// Cambio en el estado de conexión RFCOMM emitido por el daemon `xm6d`.
    ConnectionStateChanged {
        /// `true` al establecer o recuperar el enlace; `false` al perderlo.
        connected: bool,
        /// Causa opcional en caso de desconexión.
        reason: Option<String>,
    },
    /// Trama no reconocida preservada para diagnóstico y evolución del protocolo.
    Unknown {
        /// Primer byte (opcode) del payload recibido, o `0` si estaba vacío.
        opcode: u8,
        /// Bytes crudos completos del payload.
        payload: Vec<u8>,
    },
}
