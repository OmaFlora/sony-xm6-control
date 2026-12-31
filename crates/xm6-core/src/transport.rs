//! Abstracción independiente del sistema operativo para enlaces Bluetooth Classic RFCOMM.
//!
//! Define el trait [`BluetoothTransport`] que desacopla el protocolo MDR v2 (`xm6-core`)
//! de las implementaciones concretas por sistema operativo en `xm6-transport` (BlueZ en Linux,
//! simulador en memoria y futuros backends para Windows, macOS y Android).

use crate::error::TransportError;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Metadatos de un dispositivo Bluetooth descubierto o emparejado en el host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BluetoothDeviceInfo {
    /// Nombre visible reportado por el dispositivo (o alias/MAC si no anuncia nombre).
    pub name: String,
    /// Dirección MAC Bluetooth en formato `AA:BB:CC:DD:EE:FF`.
    pub address: String,
    /// Indica si el sistema operativo reporta un enlace activo con el dispositivo.
    pub connected: bool,
    /// `true` si el perfil SDP/UUID anuncia el servicio Sony MDR v2 (WH-1000XM4/XM5/XM6).
    pub supports_mdr_v2: bool,
    /// `true` si anuncia el servicio legado Sony MDR v1 (WH-1000XM3 y anteriores).
    pub supports_mdr_v1: bool,
    /// Canal RFCOMM detectado o por defecto para MDR v2 (`Some(9)` habitual en WH-1000XM6).
    pub rfcomm_channel: Option<u8>,
}

/// Transporte de flujo de bytes sobre Bluetooth Classic RFCOMM independiente de la plataforma.
///
/// Implementado por plataforma en `xm6-transport`:
/// - Fase 1/2: Linux (`AF_BLUETOOTH` + BlueZ D-Bus) y `MockTransport` en memoria.
/// - Fase 3: Windows (`Winsock AF_BTH`), macOS (`IOBluetooth`) y Android (puente Kotlin/JNI).
pub trait BluetoothTransport: Send {
    /// Abre el enlace RFCOMM de control hacia el dispositivo objetivo.
    ///
    /// Debe ser idempotente si el enlace ya está abierto.
    fn connect(&mut self) -> std::result::Result<(), TransportError>;

    /// Cierra limpiamente el enlace RFCOMM si está abierto.
    fn disconnect(&mut self) -> std::result::Result<(), TransportError>;

    /// Devuelve `true` cuando el enlace RFCOMM subyacente se encuentra abierto.
    fn is_connected(&self) -> bool;

    /// Escribe todos los bytes de `data` en el flujo RFCOMM hasta vaciar el slice o fallar.
    fn write_all(&mut self, data: &[u8]) -> std::result::Result<(), TransportError>;

    /// Lee bytes disponibles en `buf` esperando como máximo `timeout`.
    ///
    /// Devuelve `Ok(n)` con el número de bytes leídos (`n > 0`), `Err(TransportError::Timeout)`
    /// si no llega ningún byte antes de vencer `timeout`, o `Err(TransportError::Disconnected)`
    /// si el extremo remoto cierra el socket.
    fn read_timeout(
        &mut self,
        buf: &mut [u8],
        timeout: Duration,
    ) -> std::result::Result<usize, TransportError>;
}
