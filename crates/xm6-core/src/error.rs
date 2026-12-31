//! Tipos de error para la capa de protocolo MDR v2 y la abstracción de transporte RFCOMM.
//!
//! Separa los fallos de bajo nivel del enlace Bluetooth ([`TransportError`]) de los
//! errores lógicos de protocolo, validación o seguridad ([`Xm6Error`]).

use thiserror::Error;

/// Errores originados en la capa de protocolo Sony MDR v2 o propagados desde el transporte.
#[derive(Debug, Error)]
pub enum Xm6Error {
    /// Fallo del transporte Bluetooth RFCOMM subyacente.
    #[error("transport error: {0}")]
    Transport(#[from] TransportError),

    /// Trama MDR v2 malformada (marcadores ausentes, escape inválido, longitud inconsistente o exceso de tamaño).
    #[error("invalid frame: {0}")]
    InvalidFrame(String),

    /// Discrepancia en el checksum de suma de 8 bits al decodificar una trama.
    #[error("checksum mismatch: expected 0x{expected:02X}, got 0x{actual:02X}")]
    ChecksumMismatch {
        /// Checksum calculado localmente sobre la cabecera y el payload.
        expected: u8,
        /// Checksum recibido en el penúltimo byte de la trama.
        actual: u8,
    },

    /// Expiró el tiempo máximo esperando un ACK o una respuesta esperada del auricular.
    #[error("protocol timeout waiting for {0}")]
    Timeout(&'static str),

    /// El auricular devolvió un payload con opcode, subtype o longitud incompatibles con lo esperado.
    #[error("unexpected protocol response: {0}")]
    UnexpectedResponse(String),

    /// Parámetro de entrada inválido (rango de EQ, nivel ambiente, MAC malformada o esquema de perfil).
    #[error("invalid parameter: {0}")]
    InvalidParameter(String),

    /// Comando rechazado por el dispositivo o bloqueado preventivamente por la guardia de seguridad.
    #[error("device rejected command: {0}")]
    DeviceRejected(String),
}

/// Errores del transporte Bluetooth Classic RFCOMM independientes del sistema operativo.
#[derive(Debug, Error)]
pub enum TransportError {
    /// No se encontró ningún dispositivo Bluetooth compatible emparejado o con la dirección solicitada.
    #[error("device not found: {0}")]
    DeviceNotFound(String),

    /// Error al establecer el enlace RFCOMM o al consultar el servicio Bluetooth del sistema.
    #[error("connection failed: {0}")]
    ConnectionFailed(String),

    /// Se intentó leer o escribir sin una conexión RFCOMM activa.
    #[error("not connected")]
    NotConnected,

    /// La operación de lectura o escritura venció sin recibir datos del auricular.
    #[error("read/write timeout")]
    Timeout,

    /// El auricular o el sistema operativo cerraron abruptamente el enlace RFCOMM.
    #[error("peer disconnected")]
    Disconnected,

    /// El sistema operativo o backend actual aún no implementa transporte nativo.
    #[error("unsupported platform or backend: {0}")]
    Unsupported(String),

    /// Error de E/S del sistema operativo al operar sobre el descriptor de socket.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Alias de resultado estándar para todas las operaciones del crate `xm6-core`.
pub type Result<T> = std::result::Result<T, Xm6Error>;
