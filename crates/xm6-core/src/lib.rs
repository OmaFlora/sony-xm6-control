//! Biblioteca multiplataforma del protocolo Sony MDR v2 para WH-1000XM6.
//!
//! Este crate no depende de APIs del sistema operativo (cero dependencias nativas)
//! para compilar de forma idéntica en **Linux, Windows, macOS y Android**.
//!
//! # Mapa de módulos
//!
//! - [`frame`]: encapsulado binario MDR v2 (`0x3E .. 0x3C`), secuencias de escape,
//!   checksum de suma de 8 bits y decodificador incremental [`FrameStreamDecoder`].
//! - [`types`]: tipos de dominio (batería, control de ruido, EQ de 10 bandas, DSEE,
//!   Speak-to-Chat, ajustes de sistema, Multipoint y [`ProtocolEvent`]).
//! - [`commands`]: catálogo de opcodes/subtypes (Tabla 1 `0x0C` y Tabla 2 `0x0E`),
//!   constructores/parsers de payloads y guardia de seguridad [`commands::assert_safe_payload`].
//! - [`client`]: cliente de alto nivel [`Xm6Client`] con motor Stop-and-Wait ARQ
//!   (`seq 0 <-> 1`), ACK automático y captura de notificaciones asíncronas.
//! - [`transport`]: trait [`BluetoothTransport`] y metadatos [`BluetoothDeviceInfo`]
//!   que abstraen el enlace Bluetooth Classic RFCOMM por plataforma.
//! - [`logger`]: registro hexadecimal de tramas (`--debug-protocol` / `--log-file`).
//! - [`profile`]: esquema JSON versionado ([`Profile`]) y almacén local ([`ProfileStore`]).
//! - [`ipc`]: contrato IPC v1 (NDJSON) compartido entre `xm6d`, `xm6-cli` y futuras GUIs.
//! - [`error`]: jerarquía tipada de errores [`Xm6Error`] y [`TransportError`].

#![warn(missing_docs)]

/// Cliente de alto nivel MDR v2 con motor Stop-and-Wait y gestión de estado.
pub mod client;
/// Opcodes, constructores y parsers de payloads MDR v2 (Tabla 1 y Tabla 2).
pub mod commands;
/// Tipos de error de protocolo y transporte Bluetooth RFCOMM.
pub mod error;
/// Encapsulado, escape y decodificación incremental de tramas MDR v2.
pub mod frame;
/// Contrato IPC v1 (NDJSON) compartido entre daemon, CLI y futuras GUIs.
pub mod ipc;
/// Trazas hexadecimales de tramas enviadas y recibidas (`--debug-protocol`).
pub mod logger;
/// Perfiles JSON versionados, validación estricta y almacén en disco.
pub mod profile;
/// Abstracción independiente del SO para transporte Bluetooth RFCOMM.
pub mod transport;
/// Tipos de dominio para estado, configuración y eventos de los WH-1000XM6.
pub mod types;

pub use client::{Xm6Client, DEFAULT_COMMAND_TIMEOUT};
pub use error::{Result, TransportError, Xm6Error};
pub use frame::{
    DataType, Frame, FrameStreamDecoder, MAX_FRAME_WIRE_LEN, SONY_MDR_V1_UUID, SONY_MDR_V2_UUID,
    XM6_DEFAULT_RFCOMM_CHANNEL,
};
pub use ipc::{
    DaemonInfo, IpcCommand, IpcErrorBody, IpcEventEnvelope, IpcPayload, IpcRequest, IpcResponse,
    IpcResult, IPC_PROTOCOL_VERSION,
};
pub use logger::{FrameDirection, HexLogger, NoopLogger, ProtocolLogger};
pub use profile::{Profile, ProfileStore, PROFILE_SCHEMA_VERSION};
pub use transport::{BluetoothDeviceInfo, BluetoothTransport};
pub use types::{
    AdaptiveSensitivity, AutoPowerOffTimeout, BatteryState, DeviceInfo, DeviceState, DseeMode,
    EqCapabilities, EqPreset, EqState, MultipointDevice, MultipointState, NoiseControlMode,
    NoiseControlState, ProtocolEvent, SpeakToChatSensitivity, SpeakToChatState, SpeakToChatTimeout,
    SystemSettings, XM6_EQ_BAND_FREQUENCIES_HZ, XM6_EQ_MAX_DB, XM6_EQ_MIN_DB,
};
