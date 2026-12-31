//! Definición declarativa de la interfaz CLI (`clap`) y utilidades de conversión a `xm6-core`.
//!
//! Mantiene todos los subcomandos, flags globales, enumeraciones `ValueEnum` y funciones puras
//! de transformación ([`crate::cli::AncArgs::to_state`], [`crate::cli::parse_preset_or_err`],
//! [`crate::cli::merge_stc`], [`crate::cli::profile_from_state`]) separadas de la capa de
//! transporte y de la salida por consola.

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use xm6_core::{
    AdaptiveSensitivity, AutoPowerOffTimeout, DeviceState, EqPreset, NoiseControlMode,
    NoiseControlState, Profile, SpeakToChatSensitivity, SpeakToChatState, SpeakToChatTimeout,
};

/// Estructura raíz de argumentos globales y subcomando seleccionado para `xm6`.
#[derive(Parser, Debug)]
#[command(
    name = "xm6",
    version,
    about = "Controlador multiplataforma (Linux-first) para Sony WH-1000XM6 vía Bluetooth RFCOMM (MDR v2) o daemon xm6d"
)]
pub struct Cli {
    /// Dirección MAC Bluetooth de los auriculares (ej. AA:BB:CC:DD:EE:FF). Si se omite, se detecta automáticamente.
    #[arg(short, long, global = true)]
    pub address: Option<String>,

    /// Canal RFCOMM explícito (por defecto se intenta SDP o canal 9).
    #[arg(short, long, global = true)]
    pub channel: Option<u8>,

    /// Usar el simulador virtual WH-1000XM6 en memoria (sin hardware Bluetooth).
    #[arg(long, global = true)]
    pub mock: bool,

    /// Comunicarse a través del daemon local compartido `xm6d` (evita colisión de cliente único RFCOMM).
    #[arg(long, global = true)]
    pub daemon: bool,

    /// Endpoint IPC del daemon `xm6d` (socket Unix o Named Pipe Windows; activa modo daemon).
    #[arg(long, global = true)]
    pub socket: Option<String>,

    /// Directorio personalizado para almacenar perfiles JSON locales.
    #[arg(long, global = true)]
    pub profiles_dir: Option<PathBuf>,

    /// Imprimir salida estructurada en JSON (ideal para scripts, Waybar o Polybar).
    #[arg(long, global = true)]
    pub json: bool,

    /// Activar registro hexadecimal de tramas MDR v2 en stderr (solo modo directo).
    #[arg(long, global = true)]
    pub debug_protocol: bool,

    /// Guardar adicionalmente el registro hexadecimal de tramas en un archivo (solo modo directo).
    #[arg(long, global = true)]
    pub log_file: Option<PathBuf>,

    /// Tiempo máximo de espera por comando en milisegundos.
    #[arg(long, global = true, default_value_t = 3000)]
    pub timeout_ms: u64,

    /// Subcomando principal a ejecutar.
    #[command(subcommand)]
    pub command: Commands,
}

/// Subcomandos de primer nivel ofrecidos por `xm6`.
#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Listar dispositivos Bluetooth emparejados y detectar compatibilidad Sony MDR v2.
    Scan,

    /// Consultar estado completo (modelo, firmware, batería, ANC, EQ 10 bandas, DSEE, Speak-to-Chat, sistema y Multipoint).
    Status {
        /// Forzar lectura fresca desde RFCOMM cuando se usa el daemon `xm6d`.
        #[arg(long)]
        refresh: bool,
    },

    /// Controlar Cancelación Activa de Ruido (ANC), Sonido Ambiente o Apagado.
    Anc(AncArgs),

    /// Consultar o configurar el ecualizador de 10 bandas del WH-1000XM6.
    Eq {
        /// Acción del ecualizador a ejecutar.
        #[command(subcommand)]
        action: EqAction,
    },

    /// Consultar o cambiar DSEE Extreme (escalado de audio IA).
    Dsee {
        /// Acción sobre DSEE Extreme.
        #[command(subcommand)]
        action: DseeAction,
    },

    /// Configurar Speak-to-Chat (encendido, sensibilidad y tiempo de cierre).
    SpeakToChat {
        /// Acción sobre Speak-to-Chat.
        #[command(subcommand)]
        action: SpeakToChatAction,
    },

    /// Ajustes del sistema (detección de uso, apagado automático, panel táctil y sidetone).
    System {
        /// Acción sobre ajustes de sistema.
        #[command(subcommand)]
        action: SystemAction,
    },

    /// Gestión Multipoint (Tabla 2 0x0E: dispositivos conectados y cambio de fuente activa).
    Multipoint {
        /// Acción sobre la gestión Multipoint.
        #[command(subcommand)]
        action: MultipointAction,
    },

    /// Guardar, aplicar, exportar e importar perfiles JSON de configuración completa.
    Profile {
        /// Operación sobre el almacén de perfiles.
        #[command(subcommand)]
        action: ProfileAction,
    },

    /// Operaciones de control sobre el daemon local compartido `xm6d`.
    Daemon {
        /// Acción administrativa sobre `xm6d`.
        #[command(subcommand)]
        action: DaemonAction,
    },

    /// Escuchar eventos en tiempo real desde los auriculares (o vía suscripción al daemon `xm6d`).
    Monitor {
        /// Número máximo de eventos a leer antes de salir (0 = infinito).
        #[arg(long, default_value_t = 0)]
        max_events: usize,
    },
}

/// Argumentos del subcomando `xm6 anc`.
#[derive(Args, Debug)]
pub struct AncArgs {
    /// Modo de control de ruido: on (ANC), ambient (Sonido Ambiente) o off.
    pub mode: AncCliMode,

    /// Nivel de sonido ambiente (1–20). Solo aplica cuando mode=ambient.
    #[arg(short, long, default_value_t = 12)]
    pub level: u8,

    /// Activar Enfoque en Voz (Focus on Voice) en modo ambiente.
    #[arg(long)]
    pub voice_focus: bool,

    /// Activar Auto Ambient Sound (ajuste automático del WH-1000XM6).
    #[arg(long)]
    pub auto: bool,

    /// Sensibilidad del modo Auto Ambient: standard, high o low.
    #[arg(long, default_value = "standard")]
    pub sensitivity: SensitivityCli,
}

impl AncArgs {
    /// Traduce los flags de `xm6 anc` a un [`NoiseControlState`] listo para enviar al protocolo.
    ///
    /// En los modos `On` (ANC) y `Off`, reinicia a valores neutros los campos exclusivos de Ambiente.
    pub fn to_state(&self) -> NoiseControlState {
        match self.mode {
            AncCliMode::On => NoiseControlState {
                mode: NoiseControlMode::NoiseCancelling,
                ambient_level: 0,
                focus_on_voice: false,
                auto_ambient: false,
                adaptive_sensitivity: AdaptiveSensitivity::Standard,
            },
            AncCliMode::Off => NoiseControlState {
                mode: NoiseControlMode::Off,
                ambient_level: 0,
                focus_on_voice: false,
                auto_ambient: false,
                adaptive_sensitivity: AdaptiveSensitivity::Standard,
            },
            AncCliMode::Ambient => NoiseControlState {
                mode: NoiseControlMode::Ambient,
                ambient_level: self.level,
                focus_on_voice: self.voice_focus,
                auto_ambient: self.auto,
                adaptive_sensitivity: self.sensitivity.into(),
            },
        }
    }
}

/// Valores aceptados en línea de comandos para el modo de control de ruido.
#[derive(ValueEnum, Debug, Clone, Copy)]
pub enum AncCliMode {
    /// Cancelación Activa de Ruido (ANC).
    On,
    /// Modo Sonido Ambiente (transparencia).
    Ambient,
    /// Control de ruido desactivado.
    Off,
}

/// Valores CLI para la sensibilidad de *Auto Ambient Sound*.
#[derive(ValueEnum, Debug, Clone, Copy)]
pub enum SensitivityCli {
    /// Sensibilidad estándar.
    Standard,
    /// Sensibilidad alta.
    High,
    /// Sensibilidad baja.
    Low,
}

impl From<SensitivityCli> for AdaptiveSensitivity {
    fn from(value: SensitivityCli) -> Self {
        match value {
            SensitivityCli::Standard => Self::Standard,
            SensitivityCli::High => Self::High,
            SensitivityCli::Low => Self::Low,
        }
    }
}

/// Interruptor genérico `on` / `off` usado en subcomandos booleanos del sistema.
#[derive(ValueEnum, Debug, Clone, Copy)]
pub enum ToggleCli {
    /// Activar la opción.
    On,
    /// Desactivar la opción.
    Off,
}

impl ToggleCli {
    /// Convierte el valor CLI `on`/`off` en booleano (`true`/`false`).
    pub fn as_bool(self) -> bool {
        matches!(self, Self::On)
    }
}

/// Acciones disponibles bajo `xm6 eq`.
#[derive(Subcommand, Debug)]
pub enum EqAction {
    /// Leer preset actual, bandas (10 bandas) y capacidades.
    Get,
    /// Cambiar al preset indicado (off, bright, excited, mellow, relaxed, vocal, custom, custom1, custom2...).
    Preset {
        /// Nombre del preset a activar.
        name: String,
    },
    /// Ajustar las 10 bandas en dB (-6 a +6) sobre un preset editable (custom, custom1 o custom2).
    Set {
        /// Preset editable destino (custom, custom1 o custom2).
        #[arg(long, default_value = "custom")]
        preset: String,
        /// Exactamente 10 valores enteros en dB (-6..=+6) para 31Hz..16kHz.
        #[arg(required = true, num_args = 10, allow_hyphen_values = true)]
        bands: Vec<i8>,
    },
}

/// Acciones disponibles bajo `xm6 dsee`.
#[derive(Subcommand, Debug)]
pub enum DseeAction {
    /// Consultar estado actual de DSEE Extreme.
    Get,
    /// Activar DSEE Extreme (Auto).
    On,
    /// Desactivar DSEE Extreme.
    Off,
}

/// Acciones disponibles bajo `xm6 speak-to-chat`.
#[derive(Subcommand, Debug)]
pub enum SpeakToChatAction {
    /// Consultar estado actual de Speak-to-Chat.
    Get,
    /// Configurar Speak-to-Chat.
    Set {
        /// Activar Speak-to-Chat.
        #[arg(long)]
        enable: bool,
        /// Desactivar Speak-to-Chat.
        #[arg(long)]
        disable: bool,
        /// Ajustar sensibilidad de detección de voz (auto, high, low).
        #[arg(long)]
        sensitivity: Option<StcSensitivityCli>,
        /// Ajustar tiempo de cierre automático (short, standard, long, off).
        #[arg(long)]
        timeout: Option<StcTimeoutCli>,
    },
}

/// Valores CLI para la sensibilidad de Speak-to-Chat.
#[derive(ValueEnum, Debug, Clone, Copy)]
pub enum StcSensitivityCli {
    /// Sensibilidad automática.
    Auto,
    /// Sensibilidad alta.
    High,
    /// Sensibilidad baja.
    Low,
}

impl From<StcSensitivityCli> for SpeakToChatSensitivity {
    fn from(v: StcSensitivityCli) -> Self {
        match v {
            StcSensitivityCli::Auto => Self::Auto,
            StcSensitivityCli::High => Self::High,
            StcSensitivityCli::Low => Self::Low,
        }
    }
}

/// Valores CLI para el tiempo de cierre automático de Speak-to-Chat.
#[derive(ValueEnum, Debug, Clone, Copy)]
pub enum StcTimeoutCli {
    /// Cierre corto (~5 s).
    Short,
    /// Cierre estándar (~15 s).
    Standard,
    /// Cierre largo (~30 s).
    Long,
    /// No cerrar automáticamente.
    Off,
}

impl From<StcTimeoutCli> for SpeakToChatTimeout {
    fn from(v: StcTimeoutCli) -> Self {
        match v {
            StcTimeoutCli::Short => Self::Short,
            StcTimeoutCli::Standard => Self::Standard,
            StcTimeoutCli::Long => Self::Long,
            StcTimeoutCli::Off => Self::Off,
        }
    }
}

/// Acciones disponibles bajo `xm6 system`.
#[derive(Subcommand, Debug)]
pub enum SystemAction {
    /// Consultar ajustes del sistema (detección de uso, auto-apagado, panel táctil, sidetone).
    Get,
    /// Activar o desactivar pausa automática al quitarse los auriculares.
    WearPause {
        /// Estado deseado (`on` o `off`).
        state: ToggleCli,
    },
    /// Configurar temporizador de apagado automático.
    AutoOff {
        /// Temporizador de apagado automático (`off`, `taken-off`, `5m`, `30m`, `1h`, `3h`).
        timeout: AutoOffCli,
    },
    /// Activar o desactivar panel táctil derecho.
    Touch {
        /// Estado deseado (`on` o `off`).
        state: ToggleCli,
    },
    /// Activar o desactivar sidetone (escuchar propia voz en llamadas).
    Sidetone {
        /// Estado deseado (`on` o `off`).
        state: ToggleCli,
    },
}

/// Valores CLI para el temporizador de apagado automático.
#[derive(ValueEnum, Debug, Clone, Copy)]
pub enum AutoOffCli {
    /// Apagado automático desactivado.
    Off,
    /// Apagar al quitarse los auriculares.
    TakenOff,
    /// Apagar tras 5 minutos.
    #[value(name = "5m")]
    M5,
    /// Apagar tras 30 minutos.
    #[value(name = "30m")]
    M30,
    /// Apagar tras 1 hora.
    #[value(name = "1h")]
    H1,
    /// Apagar tras 3 horas.
    #[value(name = "3h")]
    H3,
}

impl From<AutoOffCli> for AutoPowerOffTimeout {
    fn from(v: AutoOffCli) -> Self {
        match v {
            AutoOffCli::Off => Self::Off,
            AutoOffCli::TakenOff => Self::WhenTakenOff,
            AutoOffCli::M5 => Self::After5Min,
            AutoOffCli::M30 => Self::After30Min,
            AutoOffCli::H1 => Self::After1Hour,
            AutoOffCli::H3 => Self::After3Hours,
        }
    }
}

/// Acciones disponibles bajo `xm6 multipoint`.
#[derive(Subcommand, Debug)]
pub enum MultipointAction {
    /// Mostrar estado de Multipoint y dispositivos emparejados/conectados.
    Status,
    /// Activar conexión simultánea a 2 dispositivos.
    Enable,
    /// Desactivar conexión simultánea a 2 dispositivos.
    Disable,
    /// Cambiar reproducción activa al dispositivo indicado por dirección MAC.
    Switch {
        /// Dirección MAC Bluetooth (`AA:BB:CC:DD:EE:FF`) del host destino.
        address: String,
    },
    /// Desconectar un dispositivo Multipoint por dirección MAC.
    Disconnect {
        /// Dirección MAC Bluetooth (`AA:BB:CC:DD:EE:FF`) del host a desconectar.
        address: String,
    },
}

/// Acciones disponibles bajo `xm6 profile`.
#[derive(Subcommand, Debug)]
pub enum ProfileAction {
    /// Listar perfiles JSON guardados localmente.
    List,
    /// Capturar la configuración actual de los auriculares y guardarla como perfil.
    Save {
        /// Nombre único del perfil (letras ASCII, dígitos, `-` y `_`).
        name: String,
        /// Descripción opcional del perfil.
        #[arg(short, long)]
        description: Option<String>,
    },
    /// Aplicar un perfil guardado a los auriculares.
    Apply {
        /// Nombre del perfil guardado a aplicar.
        name: String,
    },
    /// Eliminar un perfil guardado.
    Delete {
        /// Nombre del perfil a eliminar.
        name: String,
    },
    /// Exportar un perfil guardado a un archivo JSON externo.
    Export {
        /// Nombre del perfil almacenado.
        name: String,
        /// Ruta del archivo `.json` destino.
        file: PathBuf,
    },
    /// Validar e importar un archivo JSON de perfil al almacén local.
    Import {
        /// Ruta del archivo `.json` a importar.
        file: PathBuf,
    },
}

/// Acciones administrativas disponibles bajo `xm6 daemon`.
#[derive(Subcommand, Debug)]
pub enum DaemonAction {
    /// Verificar que `xm6d` responde por IPC.
    Ping,
    /// Mostrar metadatos del daemon (`ipc_version`, estado de conexión, reconexiones).
    Info,
    /// Detener `xm6d` limpiamente.
    Shutdown,
}

/// Convierte un nombre de preset de EQ desde CLI en [`EqPreset`], o devuelve un error con la lista válida.
pub fn parse_preset_or_err(name: &str) -> crate::error::CliResult<EqPreset> {
    EqPreset::parse_name(name).ok_or_else(|| {
        crate::error::CliError::InvalidInput(format!(
            "preset desconocido '{name}'. Usa: off, bright, excited, mellow, relaxed, vocal, treble_boost, bass_boost, speech, heavy, clear, hard, soft, custom, custom1, custom2"
        ))
    })
}

/// Fusiona cambios parciales de CLI sobre el estado actual de Speak-to-Chat.
///
/// Devuelve error si se pasan `--enable` y `--disable` simultáneamente.
pub fn merge_stc(
    mut current: SpeakToChatState,
    enable: bool,
    disable: bool,
    sensitivity: Option<StcSensitivityCli>,
    timeout: Option<StcTimeoutCli>,
) -> crate::error::CliResult<SpeakToChatState> {
    if enable && disable {
        return Err(crate::error::CliError::InvalidInput(
            "no puedes usar --enable y --disable al mismo tiempo".into(),
        ));
    }
    if enable {
        current.enabled = true;
    } else if disable {
        current.enabled = false;
    }
    if let Some(s) = sensitivity {
        current.sensitivity = s.into();
    }
    if let Some(t) = timeout {
        current.timeout = t.into();
    }
    Ok(current)
}

/// Construye un [`Profile`] capturando las secciones relevantes de un [`DeviceState`] actual.
pub fn profile_from_state(name: &str, description: Option<String>, state: &DeviceState) -> Profile {
    let mut profile = Profile::new(name);
    profile.description = description;
    profile.noise_control = state.noise_control;
    profile.eq = state.eq.clone();
    profile.dsee = state.dsee;
    profile.speak_to_chat = state.speak_to_chat;
    profile.system = state.system;
    profile.multipoint_enabled = state.multipoint.as_ref().and_then(|m| m.enabled);
    profile
}

#[cfg(test)]
mod tests {
    use super::*;
    use xm6_core::{DseeMode, MultipointState};

    /// Verifica que `AncArgs::to_state` limpia campos de ambiente en ANC/Off y los conserva en Ambient.
    #[test]
    fn anc_args_converts_modes_cleanly() {
        let on = AncArgs {
            mode: AncCliMode::On,
            level: 18,
            voice_focus: true,
            auto: true,
            sensitivity: SensitivityCli::High,
        }
        .to_state();
        assert_eq!(on.mode, NoiseControlMode::NoiseCancelling);
        assert_eq!(on.ambient_level, 0);
        assert!(!on.focus_on_voice);
        assert!(!on.auto_ambient);

        let amb = AncArgs {
            mode: AncCliMode::Ambient,
            level: 14,
            voice_focus: true,
            auto: true,
            sensitivity: SensitivityCli::Low,
        }
        .to_state();
        assert_eq!(amb.mode, NoiseControlMode::Ambient);
        assert_eq!(amb.ambient_level, 14);
        assert!(amb.focus_on_voice);
        assert!(amb.auto_ambient);
        assert_eq!(amb.adaptive_sensitivity, AdaptiveSensitivity::Low);
    }

    /// Comprueba la fusión parcial de Speak-to-Chat y el rechazo de `--enable` + `--disable`.
    #[test]
    fn merge_stc_updates_selected_fields_and_rejects_conflict() {
        let base = SpeakToChatState {
            enabled: false,
            sensitivity: SpeakToChatSensitivity::Auto,
            timeout: SpeakToChatTimeout::Standard,
        };
        assert!(merge_stc(base, true, true, None, None).is_err());

        let updated =
            merge_stc(base, true, false, Some(StcSensitivityCli::High), None).unwrap();
        assert!(updated.enabled);
        assert_eq!(updated.sensitivity, SpeakToChatSensitivity::High);
        assert_eq!(updated.timeout, SpeakToChatTimeout::Standard);
    }

    /// Comprueba `parse_preset_or_err` y `profile_from_state`.
    #[test]
    fn parses_presets_and_builds_profile_from_state() {
        assert_eq!(parse_preset_or_err("custom-1").unwrap(), EqPreset::Custom1);
        assert_eq!(parse_preset_or_err("heavy").unwrap(), EqPreset::Heavy);
        assert!(parse_preset_or_err("inexistente").is_err());

        let state = DeviceState {
            dsee: Some(DseeMode::Auto),
            multipoint: Some(MultipointState {
                enabled: Some(true),
                devices: Vec::new(),
            }),
            ..Default::default()
        };
        let profile = profile_from_state("oficina", Some("test".into()), &state);
        assert_eq!(profile.name, "oficina");
        assert_eq!(profile.dsee, Some(DseeMode::Auto));
        assert_eq!(profile.multipoint_enabled, Some(true));
        assert!(profile.validate().is_ok());
    }
}
