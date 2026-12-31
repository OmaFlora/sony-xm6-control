//! Tipos de error y códigos de salida diferenciados para la herramienta CLI `xm6`.
//!
//! Facilita la integración con scripts, Waybar, Polybar y automatizaciones asignando
//! códigos de salida estables según la categoría del fallo:
//! - `0`: éxito.
//! - `1`: error genérico de protocolo o E/S.
//! - `2`: uso incorrecto, parámetro fuera de rango o perfil inválido.
//! - `3`: auriculares no encontrados o desconectados.
//! - `4`: daemon `xm6d` no accesible en el endpoint IPC configurado.
//! - `5`: tiempo de espera agotado esperando respuesta del auricular o daemon.
//! - `6`: comando rechazado por el dispositivo o por la guardia de seguridad.

use std::process::ExitCode;
use thiserror::Error;
use xm6_core::{TransportError, Xm6Error};
use xm6_daemon::IpcClientError;

/// Alias de resultado estándar para todas las operaciones de `xm6-cli`.
pub type CliResult<T> = Result<T, CliError>;

/// Error tipado de la CLI `xm6` con mapeo determinista a [`ExitCode`].
#[derive(Debug, Error)]
pub enum CliError {
    /// Parámetro de CLI o contenido de perfil JSON inválido (código `2`).
    #[error("{0}")]
    InvalidInput(String),

    /// No se encontró un dispositivo compatible o el enlace Bluetooth está desconectado (código `3`).
    #[error("{0}")]
    NotConnected(String),

    /// No fue posible conectar con el daemon `xm6d` en el socket/pipe configurado (código `4`).
    #[error("{0}")]
    DaemonUnavailable(String),

    /// Expiró el tiempo máximo esperando respuesta del auricular o del daemon (código `5`).
    #[error("{0}")]
    Timeout(String),

    /// El dispositivo rechazó el comando o la guardia de seguridad lo bloqueó (código `6`).
    #[error("{0}")]
    DeviceRejected(String),

    /// Error general de protocolo, serialización JSON o E/S local (código `1`).
    #[error("{0}")]
    Protocol(String),
}

impl CliError {
    /// Devuelve el código de salida de proceso asociado a esta categoría de error.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Protocol(_) => ExitCode::from(1),
            Self::InvalidInput(_) => ExitCode::from(2),
            Self::NotConnected(_) => ExitCode::from(3),
            Self::DaemonUnavailable(_) => ExitCode::from(4),
            Self::Timeout(_) => ExitCode::from(5),
            Self::DeviceRejected(_) => ExitCode::from(6),
        }
    }
}

impl From<TransportError> for CliError {
    fn from(err: TransportError) -> Self {
        match err {
            TransportError::DeviceNotFound(_)
            | TransportError::NotConnected
            | TransportError::Disconnected
            | TransportError::ConnectionFailed(_) => Self::NotConnected(err.to_string()),
            TransportError::Timeout => Self::Timeout(err.to_string()),
            TransportError::Unsupported(_) | TransportError::Io(_) => {
                Self::Protocol(err.to_string())
            }
        }
    }
}

impl From<Xm6Error> for CliError {
    fn from(err: Xm6Error) -> Self {
        match err {
            Xm6Error::InvalidParameter(_) => Self::InvalidInput(err.to_string()),
            Xm6Error::Timeout(_) => Self::Timeout(err.to_string()),
            Xm6Error::DeviceRejected(_) => Self::DeviceRejected(err.to_string()),
            Xm6Error::Transport(t) => Self::from(t),
            Xm6Error::InvalidFrame(_)
            | Xm6Error::ChecksumMismatch { .. }
            | Xm6Error::UnexpectedResponse(_) => Self::Protocol(err.to_string()),
        }
    }
}

impl From<IpcClientError> for CliError {
    fn from(err: IpcClientError) -> Self {
        match err {
            IpcClientError::ConnectionFailed(msg) => Self::DaemonUnavailable(msg),
            IpcClientError::Io(msg) => Self::Protocol(msg),
            IpcClientError::DaemonError { code, message } => {
                let formatted = format!("[{code}] {message}");
                match code.as_str() {
                    "invalid_parameter" | "invalid_json" => Self::InvalidInput(formatted),
                    "not_connected" => Self::NotConnected(formatted),
                    "daemon_stopped" => Self::DaemonUnavailable(formatted),
                    "timeout" => Self::Timeout(formatted),
                    "device_rejected" => Self::DeviceRejected(formatted),
                    _ => Self::Protocol(formatted),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifica el mapeo de cada variante de `Xm6Error` e `IpcClientError` a su categoría y código de salida.
    #[test]
    fn maps_core_and_ipc_errors_to_distinct_exit_codes() {
        let invalid: CliError = Xm6Error::InvalidParameter("bad".into()).into();
        assert_eq!(invalid.exit_code(), ExitCode::from(2));

        let disconn: CliError = Xm6Error::Transport(TransportError::NotConnected).into();
        assert_eq!(disconn.exit_code(), ExitCode::from(3));

        let no_daemon: CliError = IpcClientError::ConnectionFailed("no sock".into()).into();
        assert_eq!(no_daemon.exit_code(), ExitCode::from(4));

        let timeout: CliError = IpcClientError::DaemonError {
            code: "timeout".into(),
            message: "ack".into(),
        }
        .into();
        assert_eq!(timeout.exit_code(), ExitCode::from(5));

        let rejected: CliError = Xm6Error::DeviceRejected("blocked".into()).into();
        assert_eq!(rejected.exit_code(), ExitCode::from(6));

        let proto: CliError = Xm6Error::InvalidFrame("corrupt".into()).into();
        assert_eq!(proto.exit_code(), ExitCode::from(1));
    }
}
