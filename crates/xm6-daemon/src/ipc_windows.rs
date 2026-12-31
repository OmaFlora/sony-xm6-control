//! Servidor y cliente IPC v1 (NDJSON) sobre Named Pipes nativos de Windows (`\\.\pipe\xm6d`).
//!
//! Implementa el mismo contrato NDJSON congelado que [`crate::ipc_unix`] utilizando la API
//! Win32 (`CreateNamedPipeW`, `ConnectNamedPipe`, `CreateFileW`) mediante `windows-sys`,
//! compartiendo [`crate::ipc::serve_ndjson_connection`] y [`crate::ipc::send_ndjson_request`].

use crate::ipc::{
    send_ndjson_request, serve_ndjson_connection, subscribe_ndjson_events, IpcClientError,
};
use crate::service::DaemonHandle;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, BufReader};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::ptr;
use std::sync::atomic::AtomicU64;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, WaitNamedPipeW, PIPE_READMODE_BYTE,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use xm6_core::{IpcCommand, IpcPayload, ProtocolEvent};

/// Nombre de Named Pipe por defecto para `xm6d` en Windows.
pub const DEFAULT_WINDOWS_PIPE: &str = r"\\.\pipe\xm6d";

/// Devuelve el nombre de Named Pipe por defecto (`\\.\pipe\xm6d`).
pub fn default_pipe_name() -> &'static str {
    DEFAULT_WINDOWS_PIPE
}

/// Convierte una cadena Rust a UTF-16 terminada en `0` para llamadas Win32 `*W`.
fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Servidor NDJSON sobre Named Pipe de Windows (`\\.\pipe\xm6d`).
pub struct WindowsPipeServer {
    pipe_name: String,
    handle: DaemonHandle,
    accept_thread: Option<JoinHandle<()>>,
}

impl WindowsPipeServer {
    /// Inicia un bucle de aceptación creando instancias `CreateNamedPipeW` para cada cliente.
    pub fn bind(pipe_name: impl Into<String>, handle: DaemonHandle) -> io::Result<Self> {
        let pipe_name = pipe_name.into();
        let wide_name = to_wide_null(&pipe_name);
        let first_pipe_addr = create_pipe_instance(&wide_name)? as usize;

        let accept_handle = handle.clone();
        let pipe_for_thread = pipe_name.clone();
        let accept_thread = thread::spawn(move || {
            let mut next_pipe = Some(first_pipe_addr as windows_sys::Win32::Foundation::HANDLE);
            let wide = to_wide_null(&pipe_for_thread);

            while !accept_handle.is_shutting_down() {
                let raw_pipe = match next_pipe.take() {
                    Some(h) => h,
                    None => match create_pipe_instance(&wide) {
                        Ok(h) => h,
                        Err(_) => {
                            thread::sleep(Duration::from_millis(50));
                            continue;
                        }
                    },
                };

                let connected = unsafe { ConnectNamedPipe(raw_pipe, ptr::null_mut()) };
                let ok = connected != 0
                    || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;

                if !ok {
                    unsafe {
                        CloseHandle(raw_pipe);
                    }
                    continue;
                }

                if accept_handle.is_shutting_down() {
                    unsafe {
                        DisconnectNamedPipe(raw_pipe);
                        CloseHandle(raw_pipe);
                    }
                    break;
                }

                // Crea inmediatamente la siguiente instancia del pipe para minimizar
                // respuestas `ERROR_PIPE_BUSY` ante ráfagas concurrentes de clientes.
                if let Ok(fresh) = create_pipe_instance(&wide) {
                    next_pipe = Some(fresh);
                }

                let file = unsafe { File::from_raw_handle(raw_pipe as RawHandle) };
                let client_handle = accept_handle.clone();
                thread::spawn(move || {
                    if let Ok(writer) = file.try_clone() {
                        let _ = serve_ndjson_connection(file, writer, client_handle);
                    }
                });
            }

            if let Some(h) = next_pipe {
                unsafe {
                    CloseHandle(h);
                }
            }
        });

        Ok(Self {
            pipe_name,
            handle,
            accept_thread: Some(accept_thread),
        })
    }

    /// Devuelve el nombre de Named Pipe donde escucha el servidor.
    pub fn pipe_name(&self) -> &str {
        &self.pipe_name
    }

    /// Bloquea el hilo llamador hasta que el daemon entre en apagado.
    pub fn wait_until_shutdown(&self) {
        while !self.handle.is_shutting_down() {
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// Solicita el apagado y desbloquea un `ConnectNamedPipe` pendiente abriendo una conexión dummy.
    pub fn stop(mut self) {
        self.shutdown_inner();
    }

    /// Lógica común de parada invocada por [`Self::stop`] y [`Drop::drop`].
    fn shutdown_inner(&mut self) {
        self.handle.request_shutdown();
        // Despierta un `ConnectNamedPipe` bloqueado si estaba esperando otro cliente.
        let _ = OpenOptions::new().read(true).write(true).open(&self.pipe_name);
        if let Some(t) = self.accept_thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for WindowsPipeServer {
    fn drop(&mut self) {
        self.shutdown_inner();
    }
}

/// Crea una instancia dúplex bloqueante del Named Pipe indicado.
fn create_pipe_instance(wide_name: &[u16]) -> io::Result<windows_sys::Win32::Foundation::HANDLE> {
    let handle = unsafe {
        CreateNamedPipeW(
            wide_name.as_ptr(),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            PIPE_UNLIMITED_INSTANCES,
            8192,
            8192,
            0,
            ptr::null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(handle)
}

/// Cliente síncrono IPC v1 (NDJSON) sobre Named Pipe de Windows.
pub struct WindowsPipeClient {
    writer: File,
    reader: BufReader<File>,
    next_id: AtomicU64,
}

impl WindowsPipeClient {
    /// Conecta a un Named Pipe existente reintentando ante `ERROR_PIPE_BUSY` (carrera Win32
    /// estándar cuando múltiples clientes se conectan simultáneamente).
    pub fn connect(pipe_name: &str) -> Result<Self, IpcClientError> {
        let wide = to_wide_null(pipe_name);
        let deadline = Instant::now() + Duration::from_secs(3);

        let writer = loop {
            match OpenOptions::new().read(true).write(true).open(pipe_name) {
                Ok(file) => break file,
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                    let now = Instant::now();
                    if now >= deadline {
                        return Err(IpcClientError::ConnectionFailed(format!(
                            "no se pudo conectar al daemon xm6d en {pipe_name}: {e}"
                        )));
                    }
                    let remaining_ms = deadline
                        .saturating_duration_since(now)
                        .as_millis()
                        .clamp(10, 500) as u32;
                    let waited = unsafe { WaitNamedPipeW(wide.as_ptr(), remaining_ms) };
                    if waited == 0 {
                        thread::sleep(Duration::from_millis(10));
                    }
                }
                Err(e) => {
                    return Err(IpcClientError::ConnectionFailed(format!(
                        "no se pudo conectar al daemon xm6d en {pipe_name}: {e}"
                    )));
                }
            }
        };

        let reader_file = writer
            .try_clone()
            .map_err(|e| IpcClientError::Io(format!("failed to clone Named Pipe handle: {e}")))?;

        Ok(Self {
            writer,
            reader: BufReader::new(reader_file),
            next_id: AtomicU64::new(1),
        })
    }

    /// Envía un [`IpcCommand`] y devuelve la [`IpcPayload`] de respuesta.
    pub(crate) fn request_typed(&mut self, command: IpcCommand) -> Result<IpcPayload, IpcClientError> {
        send_ndjson_request(&mut self.writer, &mut self.reader, &self.next_id, command)
    }

    /// Suscribe el Named Pipe a notificaciones en vivo (`ProtocolEvent`).
    pub(crate) fn subscribe_events_typed<F>(
        mut self,
        on_event: F,
    ) -> Result<(), IpcClientError>
    where
        F: FnMut(ProtocolEvent) -> bool,
    {
        subscribe_ndjson_events(&mut self.writer, &mut self.reader, &self.next_id, on_event)
    }
}
