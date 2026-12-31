//! Servidor y cliente IPC v1 (NDJSON) sobre Unix Domain Sockets (Linux y macOS).
//!
//! Delega la lógica del protocolo NDJSON en [`crate::ipc`] y gestiona únicamente el enlace
//! de sockets Unix, el hilo `accept` y los permisos seguros `0600` sobre el archivo `.sock`.

use crate::ipc::{
    send_ndjson_request, serve_ndjson_connection, subscribe_ndjson_events, IpcClientError,
};
use crate::service::DaemonHandle;
use std::fs;
use std::io::{self, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use xm6_core::{IpcCommand, IpcPayload, ProtocolEvent};

/// Resuelve la ruta por defecto del socket Unix para `xm6d`.
///
/// Usa `$XDG_RUNTIME_DIR/xm6d.sock` si está definido, o `/tmp/xm6d-<euid>.sock` en caso contrario.
pub fn default_socket_path() -> PathBuf {
    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !runtime_dir.trim().is_empty() {
            return PathBuf::from(runtime_dir).join("xm6d.sock");
        }
    }
    let uid = unsafe { libc::geteuid() };
    PathBuf::from(format!("/tmp/xm6d-{uid}.sock"))
}

/// Servidor NDJSON sobre Unix Domain Socket que expone el contrato IPC v1 en Linux/macOS.
pub struct UnixIpcServer {
    socket_path: PathBuf,
    handle: DaemonHandle,
    accept_thread: Option<JoinHandle<()>>,
}

impl UnixIpcServer {
    /// Crea directorios padres si faltan, enlaza el socket Unix con permisos `0600` y lanza el hilo `accept`.
    ///
    /// Si existía un archivo `.sock` previo en la misma ruta, se elimina antes de enlazar.
    pub fn bind(socket_path: impl Into<PathBuf>, handle: DaemonHandle) -> io::Result<Self> {
        let socket_path = socket_path.into();
        if let Some(parent) = socket_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        if socket_path.exists() {
            if UnixStream::connect(&socket_path).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    format!(
                        "otra instancia de xm6d ya está escuchando en {}",
                        socket_path.display()
                    ),
                ));
            }
            let _ = fs::remove_file(&socket_path);
        }

        let listener = UnixListener::bind(&socket_path)?;
        let _ = fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600));
        listener.set_nonblocking(true)?;

        let accept_handle = handle.clone();
        let accept_thread = thread::spawn(move || {
            while !accept_handle.is_shutting_down() {
                match listener.accept() {
                    Ok((stream, _addr)) => {
                        let client_handle = accept_handle.clone();
                        thread::spawn(move || {
                            let _ = handle_unix_stream(stream, client_handle);
                        });
                    }
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(15));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });

        Ok(Self {
            socket_path,
            handle,
            accept_thread: Some(accept_thread),
        })
    }

    /// Devuelve la ruta en disco donde escucha este servidor IPC.
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Bloquea el hilo llamador hasta que el daemon reciba una solicitud de apagado.
    pub fn wait_until_shutdown(&self) {
        while !self.handle.is_shutting_down() {
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// Detiene el bucle de aceptación, espera al hilo `accept` y borra el archivo de socket.
    pub fn stop(mut self) {
        self.shutdown_inner();
    }

    /// Rutina compartida de apagado invocada por [`Self::stop`] y [`Drop::drop`].
    fn shutdown_inner(&mut self) {
        self.handle.request_shutdown();
        if let Some(t) = self.accept_thread.take() {
            let _ = t.join();
        }
        let _ = fs::remove_file(&self.socket_path);
    }
}

impl Drop for UnixIpcServer {
    fn drop(&mut self) {
        self.shutdown_inner();
    }
}

/// Configura un `UnixStream` entrante en modo bloqueante y lo delega a [`serve_ndjson_connection`].
fn handle_unix_stream(stream: UnixStream, handle: DaemonHandle) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    let reader_stream = stream.try_clone()?;
    serve_ndjson_connection(reader_stream, stream, handle)
}

/// Cliente síncrono IPC v1 (NDJSON) sobre Unix Domain Socket para conectarse a `xm6d`.
pub struct UnixIpcClient {
    stream: UnixStream,
    reader: BufReader<UnixStream>,
    next_id: AtomicU64,
}

impl UnixIpcClient {
    /// Abre una conexión cliente contra `socket_path` devolviendo un error de texto legible.
    pub fn connect(socket_path: &Path) -> Result<Self, String> {
        Self::connect_typed(socket_path).map_err(|e| e.to_string())
    }

    /// Abre una conexión cliente devolviendo un [`IpcClientError`] tipado (usado por [`crate::IpcClient`]).
    pub(crate) fn connect_typed(socket_path: &Path) -> Result<Self, IpcClientError> {
        let stream = UnixStream::connect(socket_path).map_err(|e| {
            IpcClientError::ConnectionFailed(format!(
                "no se pudo conectar al daemon xm6d en {}: {e}",
                socket_path.display()
            ))
        })?;
        let reader_stream = stream
            .try_clone()
            .map_err(|e| IpcClientError::Io(format!("failed to clone IPC stream: {e}")))?;
        Ok(Self {
            stream,
            reader: BufReader::new(reader_stream),
            next_id: AtomicU64::new(1),
        })
    }

    /// Envía un [`IpcCommand`] con un `id` correlativo único y espera la [`IpcPayload`] de respuesta.
    pub fn request(&mut self, command: IpcCommand) -> Result<IpcPayload, String> {
        self.request_typed(command).map_err(|e| e.to_string())
    }

    /// Versión tipada de [`Self::request`] para el adaptador multiplataforma [`crate::IpcClient`].
    pub(crate) fn request_typed(&mut self, command: IpcCommand) -> Result<IpcPayload, IpcClientError> {
        send_ndjson_request(&mut self.stream, &mut self.reader, &self.next_id, command)
    }

    /// Suscribe esta conexión a notificaciones en vivo de `xm6d` e invoca `on_event` por cada evento.
    pub fn subscribe_events<F>(self, on_event: F) -> Result<(), String>
    where
        F: FnMut(ProtocolEvent) -> bool,
    {
        self.subscribe_events_typed(on_event)
            .map_err(|e| e.to_string())
    }

    /// Versión tipada de [`Self::subscribe_events`] para [`crate::IpcClient`].
    pub(crate) fn subscribe_events_typed<F>(
        mut self,
        on_event: F,
    ) -> Result<(), IpcClientError>
    where
        F: FnMut(ProtocolEvent) -> bool,
    {
        subscribe_ndjson_events(&mut self.stream, &mut self.reader, &self.next_id, on_event)
    }
}
