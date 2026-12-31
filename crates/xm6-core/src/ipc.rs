//! Contrato IPC v1 (NDJSON) compartido entre `xm6d`, `xm6-cli` y futuras GUIs (Desktop/Android).
//!
//! El protocolo usa un objeto JSON por línea terminada en `\n`:
//! - El cliente envía un [`IpcRequest`] con `version`, `id` y `command`.
//! - El daemon responde con un [`IpcResponse`] con el mismo `id` y un [`IpcResult`].
//! - Si el comando es [`IpcCommand::SubscribeEvents`], tras el acuse [`IpcPayload::Subscribed`]
//!   el servidor emite una línea [`IpcEventEnvelope`] por cada [`ProtocolEvent`].

use crate::profile::Profile;
use crate::types::{
    AutoPowerOffTimeout, DeviceState, DseeMode, EqPreset, EqState, MultipointState,
    NoiseControlState, ProtocolEvent, SpeakToChatState, SystemSettings,
};
use serde::{Deserialize, Serialize};

/// Versión congelada del contrato IPC v1 compartido entre `xm6d`, `xm6-cli` y futuras GUIs.
pub const IPC_PROTOCOL_VERSION: u32 = 1;

/// Sobre de petición enviado por un cliente IPC (un objeto JSON por línea, NDJSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcRequest {
    /// Versión de protocolo esperada por el cliente (debe coincidir con [`IPC_PROTOCOL_VERSION`]).
    pub version: u32,
    /// Identificador correlativo elegido por el cliente para emparejar petición y respuesta.
    pub id: u64,
    /// Comando a ejecutar en el daemon.
    pub command: IpcCommand,
}

impl IpcRequest {
    /// Construye una petición IPC etiquetada automáticamente con [`IPC_PROTOCOL_VERSION`].
    pub fn new(id: u64, command: IpcCommand) -> Self {
        Self {
            version: IPC_PROTOCOL_VERSION,
            id,
            command,
        }
    }
}

/// Comandos soportados por el daemon `xm6d` en el contrato IPC v1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum IpcCommand {
    /// Comprobación ligera de vida; responde con [`IpcPayload::Pong`].
    Ping,
    /// Consulta versión, objetivo y contador de reconexiones del daemon.
    DaemonInfo,
    /// Devuelve la instantánea cacheada en memoria sin tráfico RFCOMM adicional.
    GetState,
    /// Fuerza una lectura completa fresca desde los auriculares vía RFCOMM.
    RefreshState,
    /// Aplica configuración de control de ruido (ANC / Sonido Ambiente / Off).
    SetNoiseControl(NoiseControlState),
    /// Cambia el preset de ecualizador activo sin modificar bandas personalizadas.
    SetEqPreset(EqPreset),
    /// Ajusta las 10 bandas de EQ (`-6..=+6` dB) sobre un preset editable (`Custom`/`Custom1`/`Custom2`).
    SetEqBands {
        /// Preset editable destino.
        preset: EqPreset,
        /// Ganancias en dB para las 10 bandas oficiales (31 Hz .. 16 kHz).
        bands_db: [i8; 10],
    },
    /// Activa o desactiva DSEE Extreme.
    SetDsee(DseeMode),
    /// Actualiza estado, sensibilidad y tiempo de cierre de Speak-to-Chat.
    SetSpeakToChat(SpeakToChatState),
    /// Activa o desactiva la pausa automática al quitarse los auriculares.
    SetPauseWhenTakenOff(bool),
    /// Configura el temporizador de apagado automático.
    SetAutoPowerOff(AutoPowerOffTimeout),
    /// Activa o desactiva el panel táctil del auricular derecho.
    SetTouchPanel(bool),
    /// Activa o desactiva el sidetone durante llamadas.
    SetSidetone(bool),
    /// Activa o desactiva la conexión simultánea a 2 dispositivos (Multipoint).
    SetMultipointEnabled(bool),
    /// Cambia la fuente de reproducción activa Multipoint a la dirección MAC indicada.
    SwitchMultipointDevice {
        /// Dirección MAC Bluetooth (`AA:BB:CC:DD:EE:FF`) del host destino.
        address: String,
    },
    /// Desconecta el host Multipoint identificado por dirección MAC.
    DisconnectMultipointDevice {
        /// Dirección MAC Bluetooth (`AA:BB:CC:DD:EE:FF`) del host a desconectar.
        address: String,
    },
    /// Aplica secuencialmente todas las secciones definidas en un [`Profile`] validado.
    ApplyProfile(Profile),
    /// Pasa la conexión IPC a modo streaming de eventos en tiempo real.
    SubscribeEvents,
    /// Solicita el apagado limpio del servidor IPC y del worker RFCOMM.
    Shutdown,
}

/// Metadatos operativos del daemon `xm6d` en ejecución.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonInfo {
    /// Versión del contrato IPC atendida por el servidor.
    pub ipc_version: u32,
    /// Versión semántica del binario `xm6d`.
    pub daemon_version: String,
    /// `true` si el enlace RFCOMM con los auriculares está activo e inicializado.
    pub connected: bool,
    /// Etiqueta del dispositivo objetivo (MAC Bluetooth o nombre simulado).
    pub target_label: String,
    /// Número de reconexiones exitosas tras caídas del enlace desde el arranque.
    pub reconnect_count: u64,
}

/// Sobre de respuesta devuelto por `xm6d` por cada [`IpcRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcResponse {
    /// Versión del contrato IPC del servidor.
    pub version: u32,
    /// Identificador correlativo copiado de la petición original (o `0` si el JSON era inválido).
    pub id: u64,
    /// Resultado tipado de éxito o error serializado en el mismo nivel JSON.
    #[serde(flatten)]
    pub result: IpcResult,
}

impl IpcResponse {
    /// Crea una respuesta exitosa con [`IpcResult::Ok`] y versión actual de protocolo.
    pub fn ok(id: u64, payload: IpcPayload) -> Self {
        Self {
            version: IPC_PROTOCOL_VERSION,
            id,
            result: IpcResult::Ok { data: payload },
        }
    }

    /// Crea una respuesta de error estructurado con código estable y mensaje legible.
    pub fn err(id: u64, code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            version: IPC_PROTOCOL_VERSION,
            id,
            result: IpcResult::Err {
                error: IpcErrorBody {
                    code: code.into(),
                    message: message.into(),
                },
            },
        }
    }
}

/// Resultado etiquetado (`"status": "ok" | "err"`) de una respuesta IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum IpcResult {
    /// El comando se ejecutó correctamente y devuelve `data`.
    Ok {
        /// Carga útil tipada devuelta por el comando.
        data: IpcPayload,
    },
    /// El comando falló y devuelve un detalle estructurado en `error`.
    Err {
        /// Código de error legible por máquina y descripción para el usuario.
        error: IpcErrorBody,
    },
}

/// Cuerpo de error estructurado en respuestas IPC fallidas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcErrorBody {
    /// Código estable en `snake_case` (ej. `not_connected`, `invalid_parameter`, `timeout`).
    pub code: String,
    /// Mensaje descriptivo del fallo ocurrido.
    pub message: String,
}

/// Cargas útiles tipadas devueltas dentro de [`IpcResult::Ok`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum IpcPayload {
    /// Respuesta a [`IpcCommand::Ping`].
    Pong,
    /// Respuesta a [`IpcCommand::DaemonInfo`].
    DaemonInfo(DaemonInfo),
    /// Instantánea completa de estado ([`IpcCommand::GetState`], `RefreshState`, `ApplyProfile`).
    State(DeviceState),
    /// Estado actualizado de control de ruido.
    NoiseControl(NoiseControlState),
    /// Estado actualizado del ecualizador de 10 bandas.
    Eq(EqState),
    /// Estado actualizado de DSEE Extreme.
    Dsee(DseeMode),
    /// Estado actualizado de Speak-to-Chat.
    SpeakToChat(SpeakToChatState),
    /// Ajustes del sistema actualizados tras cambiar una opción de sistema.
    System(SystemSettings),
    /// Estado Multipoint actualizado tras activar/desactivar o gestionar hosts.
    Multipoint(MultipointState),
    /// Confirmación de inicio del modo suscripción a eventos.
    Subscribed,
    /// Confirmación de apagado en curso del daemon.
    ShuttingDown,
}

/// Línea NDJSON empujada por el servidor a cada cliente suscrito con [`IpcCommand::SubscribeEvents`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcEventEnvelope {
    /// Versión del contrato IPC.
    pub version: u32,
    /// Evento decodificado del protocolo MDR v2 o cambio de conexión del daemon.
    pub event: ProtocolEvent,
}

impl IpcEventEnvelope {
    /// Envuelve un [`ProtocolEvent`] con la versión actual del protocolo IPC.
    pub fn new(event: ProtocolEvent) -> Self {
        Self {
            version: IPC_PROTOCOL_VERSION,
            event,
        }
    }
}
