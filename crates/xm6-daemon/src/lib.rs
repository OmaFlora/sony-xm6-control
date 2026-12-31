//! Daemon local compartido (`xm6d`) y cliente/servidor IPC v1 para Sony WH-1000XM6.
//!
//! Resuelve la restricción de hardware del WH-1000XM6 (un único cliente RFCOMM activo por
//! host) manteniendo una sola conexión persistente con reconexión automática por backoff
//! exponencial, caché de estado en vivo y difusión (*fan-out*) de eventos hacia múltiples clientes.
//!
//! # Arquitectura
//!
//! - [`service`]: ejecuta el **worker del daemon** en un único hilo dueño exclusivo de
//!   `Xm6Client<T>` (y del enlace RFCOMM). Los demás hilos se comunican mediante un canal
//!   `mpsc` a través de [`DaemonHandle`], serializando comandos sin colisiones entre clientes.
//! - **Reconexión con backoff exponencial**: si el enlace cae o aún no existe, el worker
//!   reintenta cuando vence `next_connect_attempt`, duplicando el intervalo hasta `max_backoff`
//!   y reiniciándolo tras cada conexión exitosa.
//! - [`ipc`]: abstracción multiplataforma ([`IpcServer`], [`IpcClient`], [`default_ipc_endpoint`])
//!   respaldada por Unix Domain Sockets (`0600`) en [`ipc_unix`] (Linux/macOS) y Named Pipes
//!   (`\\.\pipe\xm6d`) en `ipc_windows` (Windows), compartiendo el mismo protocolo **NDJSON**.
//! - [`signals`]: captura `SIGINT`/`SIGTERM` (Unix) y `Ctrl+C` (Windows) para apagar el daemon
//!   limpiamente y eliminar sockets huérfanos.

#![warn(missing_docs)]

/// Abstracción multiplataforma de servidor/cliente IPC v1 sobre NDJSON.
pub mod ipc;
/// Hilo worker del daemon, caché de estado, reconexión automática y difusión de eventos.
pub mod service;
/// Manejo de señales de terminación del sistema operativo (`SIGINT`/`SIGTERM`/`Ctrl+C`).
pub mod signals;

#[cfg(unix)]
/// Servidor y cliente IPC v1 (NDJSON) sobre Unix Domain Sockets (Linux/macOS).
pub mod ipc_unix;

#[cfg(windows)]
/// Servidor y cliente IPC v1 (NDJSON) sobre Named Pipes de Windows (`\\.\pipe\xm6d`).
pub mod ipc_windows;

pub use ipc::{default_ipc_endpoint, IpcClient, IpcClientError, IpcServer};
pub use service::{DaemonConfig, DaemonHandle, DaemonService};
pub use signals::install_shutdown_signal_handler;

#[cfg(unix)]
pub use ipc_unix::{default_socket_path, UnixIpcClient, UnixIpcServer};

#[cfg(windows)]
pub use ipc_windows::{default_pipe_name, WindowsPipeClient, WindowsPipeServer};
