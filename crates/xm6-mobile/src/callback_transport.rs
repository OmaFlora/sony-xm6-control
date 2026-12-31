//! Adaptador de transporte RFCOMM basado en callbacks C (`Xm6TransportVTable`).
//!
//! Permite que lenguajes externos (Kotlin/JNI en Android, Swift en iOS/macOS, C/C++)
//! inyecten su propio socket Bluetooth Classic RFCOMM como implementación directa del trait
//! [`xm6_core::BluetoothTransport`] sin modificar una sola línea de `xm6-core`.

use std::ffi::{c_int, c_void};
use std::io;
use std::time::Duration;
use xm6_core::transport::BluetoothTransport;
use xm6_core::TransportError;

/// Código de retorno FFI que indica operación completada con éxito.
pub const XM6_TRANSPORT_OK: c_int = 0;
/// Código de retorno FFI que indica error genérico de conexión o E/S.
pub const XM6_TRANSPORT_ERR_IO: c_int = -1;
/// Código de retorno FFI que indica que el extremo remoto cerró la conexión.
pub const XM6_TRANSPORT_ERR_DISCONNECTED: c_int = -2;
/// Código de retorno FFI que indica que el transporte aún no está conectado.
pub const XM6_TRANSPORT_ERR_NOT_CONNECTED: c_int = -3;

/// Tabla de punteros de función C que implementa un transporte RFCOMM externo.
///
/// # Convenciones de retorno
/// - `connect`, `disconnect`, `write_all`: `0` = éxito, `-2` = desconectado, `-3` = no conectado, `< 0` = error.
/// - `is_connected`: distinto de `0` si conectado, `0` si desconectado.
/// - `read_timeout`: `> 0` bytes leídos, `0` = timeout limpio, `-2` = desconectado, `-3` = no conectado, `< 0` = error.
/// - `drop_user_data` (opcional): invocado una sola vez cuando Rust libera [`CallbackTransport`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Xm6TransportVTable {
    /// Puntero opaco de contexto propiedad del llamador (pasado como primer argumento a cada callback).
    pub user_data: *mut c_void,
    /// Abre el enlace Bluetooth Classic RFCOMM.
    pub connect: Option<unsafe extern "C" fn(user_data: *mut c_void) -> c_int>,
    /// Cierra limpiamente el enlace RFCOMM.
    pub disconnect: Option<unsafe extern "C" fn(user_data: *mut c_void) -> c_int>,
    /// Devuelve `1` si el enlace está abierto o `0` en caso contrario.
    pub is_connected: Option<unsafe extern "C" fn(user_data: *mut c_void) -> c_int>,
    /// Escribe `len` bytes desde `data` en el flujo RFCOMM.
    pub write_all:
        Option<unsafe extern "C" fn(user_data: *mut c_void, data: *const u8, len: usize) -> c_int>,
    /// Lee hasta `cap` bytes en `buf` esperando como máximo `timeout_ms` milisegundos.
    pub read_timeout: Option<
        unsafe extern "C" fn(
            user_data: *mut c_void,
            buf: *mut u8,
            cap: usize,
            timeout_ms: u64,
        ) -> c_int,
    >,
    /// Destructor opcional para liberar `user_data` al destruir la sesión.
    pub drop_user_data: Option<unsafe extern "C" fn(user_data: *mut c_void)>,
}

/// Implementación de [`BluetoothTransport`] respaldada por una [`Xm6TransportVTable`] en ABI C.
pub struct CallbackTransport {
    vtable: Xm6TransportVTable,
}

// SAFETY: El contrato FFI documentado en `docs/FFI_API.md` establece que `Xm6SessionHandle`
// serializa todo acceso al transporte detrás de un `Mutex`, garantizando que no haya llamadas
// concurrentes sobre `user_data`.
unsafe impl Send for CallbackTransport {}

impl CallbackTransport {
    /// Valida que todos los callbacks obligatorios estén presentes y construye el adaptador.
    ///
    /// # Errores
    /// Devuelve [`TransportError::Unsupported`] si falta alguno de los 5 callbacks obligatorios.
    pub fn new(vtable: Xm6TransportVTable) -> Result<Self, TransportError> {
        if vtable.connect.is_none()
            || vtable.disconnect.is_none()
            || vtable.is_connected.is_none()
            || vtable.write_all.is_none()
            || vtable.read_timeout.is_none()
        {
            return Err(TransportError::Unsupported(
                "Xm6TransportVTable is missing one or more required callbacks".into(),
            ));
        }
        Ok(Self { vtable })
    }
}

impl Drop for CallbackTransport {
    fn drop(&mut self) {
        if let Some(drop_fn) = self.vtable.drop_user_data {
            unsafe { drop_fn(self.vtable.user_data) };
        }
    }
}

impl BluetoothTransport for CallbackTransport {
    fn connect(&mut self) -> Result<(), TransportError> {
        let f = self.vtable.connect.unwrap();
        let rc = unsafe { f(self.vtable.user_data) };
        match rc {
            XM6_TRANSPORT_OK => Ok(()),
            XM6_TRANSPORT_ERR_DISCONNECTED => Err(TransportError::Disconnected),
            _ => Err(TransportError::ConnectionFailed(format!(
                "FFI transport connect callback failed (code {rc})"
            ))),
        }
    }

    fn disconnect(&mut self) -> Result<(), TransportError> {
        let f = self.vtable.disconnect.unwrap();
        let rc = unsafe { f(self.vtable.user_data) };
        if rc == XM6_TRANSPORT_OK {
            Ok(())
        } else {
            Err(TransportError::Io(io::Error::other(format!(
                "FFI transport disconnect callback failed (code {rc})"
            ))))
        }
    }

    fn is_connected(&self) -> bool {
        let f = self.vtable.is_connected.unwrap();
        unsafe { f(self.vtable.user_data) != 0 }
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), TransportError> {
        let f = self.vtable.write_all.unwrap();
        let rc = unsafe { f(self.vtable.user_data, data.as_ptr(), data.len()) };
        match rc {
            XM6_TRANSPORT_OK => Ok(()),
            XM6_TRANSPORT_ERR_DISCONNECTED => Err(TransportError::Disconnected),
            XM6_TRANSPORT_ERR_NOT_CONNECTED => Err(TransportError::NotConnected),
            _ => Err(TransportError::Io(io::Error::other(format!(
                "FFI transport write callback failed (code {rc})"
            )))),
        }
    }

    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, TransportError> {
        let f = self.vtable.read_timeout.unwrap();
        let ms = timeout.as_millis().min(u64::MAX as u128) as u64;
        let rc = unsafe { f(self.vtable.user_data, buf.as_mut_ptr(), buf.len(), ms) };
        if rc > 0 {
            Ok((rc as usize).min(buf.len()))
        } else if rc == 0 {
            Err(TransportError::Timeout)
        } else if rc == XM6_TRANSPORT_ERR_DISCONNECTED {
            Err(TransportError::Disconnected)
        } else if rc == XM6_TRANSPORT_ERR_NOT_CONNECTED {
            Err(TransportError::NotConnected)
        } else {
            Err(TransportError::Io(io::Error::other(format!(
                "FFI transport read callback failed (code {rc})"
            ))))
        }
    }
}
