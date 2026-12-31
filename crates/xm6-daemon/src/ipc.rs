//! Abstracción multiplataforma de transporte IPC v1 (NDJSON) para `xm6d` y clientes.
//!
//! Unifica el protocolo de línea JSON ([`xm6_core::IpcRequest`], [`xm6_core::IpcResponse`],
//! [`xm6_core::IpcEventEnvelope`]) sobre dos transportes nativos:
//! - **Unix (Linux / macOS)**: Unix Domain Sockets en `ipc_unix` (`$XDG_RUNTIME_DIR/xm6d.sock`).
//! - **Windows**: Named Pipes en `ipc_windows` (`\\.\pipe\xm6d`).
//!
//! Las funciones genéricas `serve_ndjson_connection`, `write_json_line`,
//! `send_ndjson_request` y `subscribe_ndjson_events` comparten toda la lógica de
//! serialización y validación de versión entre ambas plataformas sin duplicar código.

use crate::service::DaemonHandle;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use xm6_core::{
    IpcCommand, IpcEventEnvelope, IpcPayload, IpcRequest, IpcResponse, IpcResult, ProtocolEvent,
    IPC_PROTOCOL_VERSION,
};

/// Error estructurado devuelto por los clientes IPC ([`IpcClient`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcClientError {
    /// No fue posible conectar con el endpoint IPC del daemon (`xm6d` no está en ejecución o ruta inválida).
    ConnectionFailed(String),
    /// Error de lectura/escritura o protocolo NDJSON sobre una conexión ya abierta.
    Io(String),
    /// El daemon `xm6d` devolvió un error estructurado del contrato IPC v1 (`code` + `message`).
    DaemonError {
        /// Código estable en `snake_case` (p. ej. `not_connected`, `invalid_parameter`, `timeout`).
        code: String,
        /// Mensaje descriptivo devuelto por el daemon.
        message: String,
    },
}

impl std::fmt::Display for IpcClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ConnectionFailed(msg) | Self::Io(msg) => write!(f, "{msg}"),
            Self::DaemonError { code, message } => write!(f, "[{code}] {message}"),
        }
    }
}

impl std::error::Error for IpcClientError {}

/// Resuelve el endpoint IPC por defecto según el sistema operativo actual.
///
/// - En **Unix (Linux/macOS)**: `$XDG_RUNTIME_DIR/xm6d.sock` (o `/tmp/xm6d-<uid>.sock`).
/// - En **Windows**: `\\.\pipe\xm6d`.
pub fn default_ipc_endpoint() -> String {
    #[cfg(unix)]
    {
        crate::ipc_unix::default_socket_path()
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(windows)]
    {
        crate::ipc_windows::default_pipe_name().to_string()
    }
}

/// Servidor IPC v1 multiplataforma (Unix Domain Socket en Linux/macOS, Named Pipe en Windows).
pub struct IpcServer {
    #[cfg(unix)]
    inner: crate::ipc_unix::UnixIpcServer,
    #[cfg(windows)]
    inner: crate::ipc_windows::WindowsPipeServer,
    endpoint_label: String,
}

impl IpcServer {
    /// Enlaza un servidor IPC en `endpoint` (ruta de socket Unix o nombre de Named Pipe Windows).
    pub fn bind(endpoint: impl Into<String>, handle: DaemonHandle) -> io::Result<Self> {
        let endpoint = endpoint.into();
        #[cfg(unix)]
        let inner = crate::ipc_unix::UnixIpcServer::bind(&endpoint, handle)?;
        #[cfg(windows)]
        let inner = crate::ipc_windows::WindowsPipeServer::bind(&endpoint, handle)?;

        Ok(Self {
            inner,
            endpoint_label: endpoint,
        })
    }

    /// Devuelve el endpoint configurado (ruta de socket Unix o nombre de pipe Windows).
    pub fn endpoint(&self) -> &str {
        &self.endpoint_label
    }

    /// Bloquea el hilo llamador hasta que el daemon reciba una solicitud de apagado (IPC o señal).
    pub fn wait_until_shutdown(&self) {
        self.inner.wait_until_shutdown();
    }

    /// Detiene el servidor limpiamente y libera el endpoint (borrando el `.sock` en Unix).
    pub fn stop(self) {
        self.inner.stop();
    }
}

/// Cliente IPC v1 síncrono multiplataforma que se conecta al daemon local `xm6d`.
pub struct IpcClient {
    #[cfg(unix)]
    inner: crate::ipc_unix::UnixIpcClient,
    #[cfg(windows)]
    inner: crate::ipc_windows::WindowsPipeClient,
}

impl IpcClient {
    /// Abre una conexión cliente contra `endpoint` (socket Unix o Named Pipe Windows).
    pub fn connect(endpoint: &str) -> Result<Self, IpcClientError> {
        #[cfg(unix)]
        let inner = crate::ipc_unix::UnixIpcClient::connect_typed(std::path::Path::new(endpoint))?;
        #[cfg(windows)]
        let inner = crate::ipc_windows::WindowsPipeClient::connect(endpoint)?;

        Ok(Self { inner })
    }

    /// Envía un [`IpcCommand`] y devuelve la [`IpcPayload`] de respuesta o un [`IpcClientError`].
    pub fn request(&mut self, command: IpcCommand) -> Result<IpcPayload, IpcClientError> {
        self.inner.request_typed(command)
    }

    /// Suscribe la conexión a notificaciones en vivo (`ProtocolEvent`) hasta que `on_event` devuelva `false`.
    pub fn subscribe_events<F>(self, on_event: F) -> Result<(), IpcClientError>
    where
        F: FnMut(ProtocolEvent) -> bool,
    {
        self.inner.subscribe_events_typed(on_event)
    }
}

/// Serializa un objeto como una línea JSON terminada en `\n` y vacía el búfer de escritura.
pub(crate) fn write_json_line<W: Write, T: serde::Serialize>(
    writer: &mut W,
    value: &T,
) -> io::Result<()> {
    let json = serde_json::to_string(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    writer.write_all(json.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
}

/// Atiende una conexión IPC NDJSON genérica (compartida entre Unix Domain Sockets y Named Pipes).
///
/// Valida JSON y `IPC_PROTOCOL_VERSION`, ejecuta comandos contra `handle` y, ante
/// [`IpcCommand::SubscribeEvents`], conmuta la conexión a modo push de [`IpcEventEnvelope`].
pub(crate) fn serve_ndjson_connection<R: Read, W: Write>(
    reader_stream: R,
    mut writer: W,
    handle: DaemonHandle,
) -> io::Result<()> {
    let mut reader = BufReader::new(reader_stream);
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = reader.read_line(&mut line)?;
        if bytes == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: IpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(e) => {
                let resp = IpcResponse::err(0, "invalid_json", format!("malformed request: {e}"));
                write_json_line(&mut writer, &resp)?;
                continue;
            }
        };

        if req.version != IPC_PROTOCOL_VERSION {
            let resp = IpcResponse::err(
                req.id,
                "unsupported_version",
                format!(
                    "unsupported IPC version {} (server supports {})",
                    req.version, IPC_PROTOCOL_VERSION
                ),
            );
            write_json_line(&mut writer, &resp)?;
            continue;
        }

        if matches!(req.command, IpcCommand::SubscribeEvents) {
            let rx = handle.subscribe();
            let ack = IpcResponse::ok(req.id, IpcPayload::Subscribed);
            write_json_line(&mut writer, &ack)?;

            while !handle.is_shutting_down() {
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(ev) => {
                        let env = IpcEventEnvelope::new(ev);
                        if write_json_line(&mut writer, &env).is_err() {
                            break;
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            break;
        }

        let result = handle.execute(req.command);
        let resp = IpcResponse {
            version: IPC_PROTOCOL_VERSION,
            id: req.id,
            result,
        };
        write_json_line(&mut writer, &resp)?;
    }

    Ok(())
}

/// Envía una petición NDJSON sobre cualquier par `(writer, reader)` y decodifica [`IpcResponse`].
pub(crate) fn send_ndjson_request<W: Write, R: BufRead>(
    writer: &mut W,
    reader: &mut R,
    next_id: &AtomicU64,
    command: IpcCommand,
) -> Result<IpcPayload, IpcClientError> {
    let id = next_id.fetch_add(1, Ordering::Relaxed);
    let req = IpcRequest::new(id, command);
    write_json_line(writer, &req)
        .map_err(|e| IpcClientError::Io(format!("error enviando petición IPC: {e}")))?;

    let mut line = String::new();
    let n = reader
        .read_line(&mut line)
        .map_err(|e| IpcClientError::Io(format!("error leyendo respuesta IPC: {e}")))?;
    if n == 0 {
        return Err(IpcClientError::Io(
            "el daemon xm6d cerró la conexión inesperadamente".into(),
        ));
    }

    let resp: IpcResponse = serde_json::from_str(line.trim())
        .map_err(|e| IpcClientError::Io(format!("respuesta IPC inválida: {e}")))?;
    match resp.result {
        IpcResult::Ok { data } => Ok(data),
        IpcResult::Err { error } => Err(IpcClientError::DaemonError {
            code: error.code,
            message: error.message,
        }),
    }
}

/// Suscribe una conexión NDJSON al flujo de eventos e invoca `on_event` por cada [`ProtocolEvent`].
pub(crate) fn subscribe_ndjson_events<W: Write, R: BufRead, F>(
    writer: &mut W,
    reader: &mut R,
    next_id: &AtomicU64,
    mut on_event: F,
) -> Result<(), IpcClientError>
where
    F: FnMut(ProtocolEvent) -> bool,
{
    match send_ndjson_request(writer, reader, next_id, IpcCommand::SubscribeEvents)? {
        IpcPayload::Subscribed => {}
        other => {
            return Err(IpcClientError::Io(format!(
                "respuesta inesperada al suscribirse: {other:?}"
            )));
        }
    }

    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| IpcClientError::Io(format!("error leyendo stream de eventos IPC: {e}")))?;
        if n == 0 {
            break;
        }
        let env: IpcEventEnvelope = serde_json::from_str(line.trim())
            .map_err(|e| IpcClientError::Io(format!("evento IPC inválido: {e}")))?;
        if !on_event(env.event) {
            break;
        }
    }
    Ok(())
}
