//! Backend nativo de macOS sobre `IOBluetooth` RFCOMM mediante puente Objective-C (`native/macos_rfcomm.m`).
//!
//! Expone descubrimiento de dispositivos emparejados ([`discover_macos_devices`]) y el transporte
//! [`MacOsRfcommTransport`] implementando [`BluetoothTransport`], enlazado automáticamente por
//! `build.rs` contra los frameworks `Foundation` e `IOBluetooth` de Apple.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::time::Duration;
use xm6_core::transport::{BluetoothDeviceInfo, BluetoothTransport};
use xm6_core::TransportError;

extern "C" {
    /// Consulta dispositivos emparejados en `IOBluetooth` y devuelve un arreglo JSON (`malloc`).
    fn xm6_macos_discover_devices_json() -> *mut c_char;
    /// Libera una cadena C asignada por `xm6_macos_discover_devices_json`.
    fn xm6_macos_free_str(ptr: *mut c_char);
    /// Abre un canal RFCOMM síncrono hacia `mac_str` (`channel == 0` consulta SDP o canal 9).
    fn xm6_macos_rfcomm_open(
        mac_str: *const c_char,
        channel: u8,
        err_buf: *mut c_char,
        err_cap: usize,
    ) -> *mut c_void;
    /// Cierra el canal RFCOMM y libera el puente Objective-C asociado.
    fn xm6_macos_rfcomm_close(handle: *mut c_void);
    /// Devuelve distinto de `0` si el canal RFCOMM sigue abierto.
    fn xm6_macos_rfcomm_is_connected(handle: *mut c_void) -> c_int;
    /// Escribe `len` bytes en el canal RFCOMM en bloques de hasta 512 bytes.
    fn xm6_macos_rfcomm_write(handle: *mut c_void, data: *const u8, len: usize) -> c_int;
    /// Espera hasta `timeout_ms` por datos recibidos en el delegado `IOBluetoothRFCOMMChannelDelegate`.
    fn xm6_macos_rfcomm_read_timeout(
        handle: *mut c_void,
        buf: *mut u8,
        cap: usize,
        timeout_ms: u64,
    ) -> c_int;
}

/// Descubre dispositivos Bluetooth emparejados en macOS consultando `IOBluetoothDevice.pairedDevices`.
pub fn discover_macos_devices() -> Result<Vec<BluetoothDeviceInfo>, TransportError> {
    let raw = unsafe { xm6_macos_discover_devices_json() };
    if raw.is_null() {
        return Err(TransportError::ConnectionFailed(
            "IOBluetooth discovery returned null".into(),
        ));
    }
    let json = unsafe { CStr::from_ptr(raw) }
        .to_string_lossy()
        .into_owned();
    unsafe { xm6_macos_free_str(raw) };

    let mut devices: Vec<BluetoothDeviceInfo> = serde_json::from_str(&json).map_err(|e| {
        TransportError::ConnectionFailed(format!("failed to parse IOBluetooth device list: {e}"))
    })?;

    devices.sort_by(|a, b| {
        b.supports_mdr_v2
            .cmp(&a.supports_mdr_v2)
            .then_with(|| b.connected.cmp(&a.connected))
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(devices)
}

/// Transporte nativo macOS `IOBluetooth` RFCOMM respaldado por el puente Objective-C.
pub struct MacOsRfcommTransport {
    address: String,
    channel: Option<u8>,
    handle: *mut c_void,
}

// SAFETY: El puente Objective-C protege su buffer de lectura y estado con `NSCondition`,
// y `MacOsRfcommTransport` exige acceso exclusivo `&mut self` para I/O y cierre.
unsafe impl Send for MacOsRfcommTransport {}

impl MacOsRfcommTransport {
    /// Crea un transporte macOS apuntando a `address`; `channel = None` consulta SDP (o usa canal 9).
    pub fn new(address: impl Into<String>, channel: Option<u8>) -> Self {
        Self {
            address: address.into(),
            channel,
            handle: std::ptr::null_mut(),
        }
    }

    /// Devuelve la dirección MAC configurada para este transporte.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Devuelve el canal RFCOMM explícito si fue configurado (`None` = resolución SDP).
    pub fn channel(&self) -> Option<u8> {
        self.channel
    }
}

impl Drop for MacOsRfcommTransport {
    fn drop(&mut self) {
        let _ = self.disconnect();
    }
}

impl BluetoothTransport for MacOsRfcommTransport {
    fn connect(&mut self) -> Result<(), TransportError> {
        if !self.handle.is_null() {
            return Ok(());
        }
        let mac_c = CString::new(self.address.as_str()).map_err(|_| {
            TransportError::ConnectionFailed("Bluetooth address contains interior NUL byte".into())
        })?;
        let mut err_buf = [0u8; 256];
        let handle = unsafe {
            xm6_macos_rfcomm_open(
                mac_c.as_ptr(),
                self.channel.unwrap_or(0),
                err_buf.as_mut_ptr().cast::<c_char>(),
                err_buf.len(),
            )
        };
        if handle.is_null() {
            let msg = unsafe { CStr::from_ptr(err_buf.as_ptr().cast::<c_char>()) }
                .to_string_lossy()
                .into_owned();
            return Err(TransportError::ConnectionFailed(msg));
        }
        self.handle = handle;
        Ok(())
    }

    fn disconnect(&mut self) -> Result<(), TransportError> {
        if !self.handle.is_null() {
            let h = std::mem::replace(&mut self.handle, std::ptr::null_mut());
            unsafe { xm6_macos_rfcomm_close(h) };
        }
        Ok(())
    }

    fn is_connected(&self) -> bool {
        if self.handle.is_null() {
            return false;
        }
        unsafe { xm6_macos_rfcomm_is_connected(self.handle) != 0 }
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), TransportError> {
        if self.handle.is_null() {
            return Err(TransportError::NotConnected);
        }
        match unsafe { xm6_macos_rfcomm_write(self.handle, data.as_ptr(), data.len()) } {
            0 => Ok(()),
            -2 => Err(TransportError::Disconnected),
            _ => Err(TransportError::ConnectionFailed(
                "IOBluetooth RFCOMM write failed".into(),
            )),
        }
    }

    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, TransportError> {
        if self.handle.is_null() {
            return Err(TransportError::NotConnected);
        }
        let ms = timeout.as_millis().min(u64::MAX as u128) as u64;
        let rc = unsafe { xm6_macos_rfcomm_read_timeout(self.handle, buf.as_mut_ptr(), buf.len(), ms) };
        if rc > 0 {
            Ok(rc as usize)
        } else if rc == 0 {
            Err(TransportError::Timeout)
        } else if rc == -2 {
            Err(TransportError::Disconnected)
        } else {
            Err(TransportError::ConnectionFailed(
                "IOBluetooth RFCOMM read failed".into(),
            ))
        }
    }
}
