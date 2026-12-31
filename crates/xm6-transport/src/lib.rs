//! Backends multiplataforma de transporte Bluetooth RFCOMM para Sony WH-1000XM6.
//!
//! Este crate implementa el trait [`BluetoothTransport`] de `xm6-core` con soporte nativo
//! por sistema operativo y un simulador en memoria:
//!
//! - [`linux`] (Linux): descubrimiento BlueZ por D-Bus del sistema (`org.bluez`) y socket
//!   kernel `AF_BLUETOOTH` / `BTPROTO_RFCOMM` sin dependencias C de desarrollo.
//! - `windows` (Windows): descubrimiento vía Win32 Bluetooth API (`BluetoothFindFirstDevice` +
//!   `BluetoothEnumerateInstalledServices`) y socket Winsock `AF_BTH` / `BTHPROTO_RFCOMM`.
//! - `macos` (macOS): descubrimiento y enlace RFCOMM sobre `IOBluetooth` mediante puente
//!   Objective-C (`native/macos_rfcomm.m`).
//! - [`mock`]: simulador en memoria del auricular WH-1000XM6 sobre tramas MDR v2 reales;
//!   utilizado en pruebas automatizadas y con `--mock`.
//! - `stub` (p. ej. Android / otros): en Android el transporte RFCOMM lo suministra Kotlin
//!   (`BluetoothSocket`) a través del crate FFI `xm6-mobile`.
//! - [`addr`]: utilidades portables de parseo de MAC, `BTH_ADDR` (`u64`) y UUID/GUID.

#![warn(missing_docs)]

/// Utilidades portables para direcciones MAC Bluetooth, `BTH_ADDR` y UUID/GUID.
pub mod addr;
/// Simulador en memoria del headset WH-1000XM6 (sin hardware); ver [`MockTransport`].
pub mod mock;

#[cfg(target_os = "linux")]
/// Backend nativo de Linux: BlueZ por D-Bus para descubrimiento y socket RFCOMM para el enlace.
pub mod linux;

#[cfg(target_os = "windows")]
/// Backend nativo de Windows: Win32 Bluetooth API + Winsock `AF_BTH` RFCOMM.
pub mod windows;

#[cfg(target_os = "macos")]
/// Backend nativo de macOS: `IOBluetooth` RFCOMM mediante puente Objective-C.
pub mod macos;

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
/// Marcador para plataformas cuyo transporte RFCOMM se inyecta externamente (p. ej. Android vía `xm6-mobile`).
pub mod stub;

use xm6_core::transport::{BluetoothDeviceInfo, BluetoothTransport};
use xm6_core::TransportError;

pub use addr::{format_bth_addr_u64, parse_bth_addr_u64, parse_mac_bytes, parse_uuid_to_guid_parts};
pub use mock::{MockController, MockHeadsetState, MockTransport};

#[cfg(target_os = "linux")]
pub use linux::{
    discover_linux_devices, parse_bdaddr, resolve_rfcomm_channel, LinuxRfcommTransport,
};

#[cfg(target_os = "windows")]
pub use windows::{discover_windows_devices, WindowsRfcommTransport};

#[cfg(target_os = "macos")]
pub use macos::{discover_macos_devices, MacOsRfcommTransport};

/// Descubre dispositivos Bluetooth emparejados en el sistema operativo actual.
///
/// Usa BlueZ D-Bus en Linux, Win32 Bluetooth API en Windows e `IOBluetooth` en macOS.
/// En Android el descubrimiento nativo se realiza desde el módulo Kotlin de `xm6-mobile`.
pub fn discover_devices() -> Result<Vec<BluetoothDeviceInfo>, TransportError> {
    #[cfg(target_os = "linux")]
    {
        linux::discover_linux_devices()
    }
    #[cfg(target_os = "windows")]
    {
        windows::discover_windows_devices()
    }
    #[cfg(target_os = "macos")]
    {
        macos::discover_macos_devices()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        Err(TransportError::Unsupported(
            "native desktop discovery is not available on this target; on Android use the Kotlin BluetoothBridge in xm6-mobile, or pass --mock".into(),
        ))
    }
}

/// Selecciona la mejor dirección MAC Sony MDR v2 de una lista ya descubierta.
///
/// Prioriza un dispositivo con soporte MDR v2 actualmente conectado y, si ninguno está
/// conectado, recurre al primer dispositivo emparejado compatible con MDR v2.
pub fn select_default_xm6_address(
    devices: &[BluetoothDeviceInfo],
) -> Result<String, TransportError> {
    devices
        .iter()
        .find(|d| d.supports_mdr_v2 && d.connected)
        .or_else(|| devices.iter().find(|d| d.supports_mdr_v2))
        .map(|d| d.address.clone())
        .ok_or_else(|| {
            TransportError::DeviceNotFound(
                "no paired Sony MDR v2 headset found (run `xm6 scan`, pass `--address`, or use `--mock`)".into(),
            )
        })
}

/// Auto-selecciona la mejor dirección MAC Sony MDR v2 en una sola pasada de descubrimiento.
pub fn find_default_xm6_address() -> Result<String, TransportError> {
    let devices = discover_devices()?;
    select_default_xm6_address(&devices)
}

/// Abre un transporte Bluetooth RFCOMM nativo del sistema operativo hacia `address`.
///
/// Si `channel` es `None`, el backend intenta resolverlo vía SDP o usa el canal 9 por defecto.
pub fn open_native_transport(
    address: &str,
    channel: Option<u8>,
) -> Result<Box<dyn BluetoothTransport>, TransportError> {
    #[cfg(target_os = "linux")]
    {
        Ok(Box::new(linux::LinuxRfcommTransport::new(address, channel)))
    }
    #[cfg(target_os = "windows")]
    {
        Ok(Box::new(windows::WindowsRfcommTransport::new(
            address, channel,
        )))
    }
    #[cfg(target_os = "macos")]
    {
        Ok(Box::new(macos::MacOsRfcommTransport::new(address, channel)))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = (address, channel);
        Err(TransportError::Unsupported(
            "native desktop RFCOMM transport is not available on this target; on Android inject Kotlin BluetoothSocket via xm6-mobile FFI".into(),
        ))
    }
}

/// Adaptador que permite usar un `Box<dyn BluetoothTransport>` directamente con `Xm6Client`.
///
/// Envuelve un transporte polimórfico en el heap y delega todas las operaciones del trait
/// [`BluetoothTransport`] en el valor interno.
pub struct DynamicTransport(
    /// Transporte concreto subyacente (p. ej. `LinuxRfcommTransport`, `WindowsRfcommTransport`, `MacOsRfcommTransport` o `MockTransport`).
    pub Box<dyn BluetoothTransport>,
);

impl BluetoothTransport for DynamicTransport {
    fn connect(&mut self) -> Result<(), TransportError> {
        self.0.connect()
    }

    fn disconnect(&mut self) -> Result<(), TransportError> {
        self.0.disconnect()
    }

    fn is_connected(&self) -> bool {
        self.0.is_connected()
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), TransportError> {
        self.0.write_all(data)
    }

    fn read_timeout(
        &mut self,
        buf: &mut [u8],
        timeout: std::time::Duration,
    ) -> Result<usize, TransportError> {
        self.0.read_timeout(buf, timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Construye un `BluetoothDeviceInfo` de prueba para verificar la selección automática.
    fn dev(name: &str, address: &str, connected: bool, mdr_v2: bool) -> BluetoothDeviceInfo {
        BluetoothDeviceInfo {
            name: name.into(),
            address: address.into(),
            connected,
            supports_mdr_v2: mdr_v2,
            supports_mdr_v1: false,
            rfcomm_channel: mdr_v2.then_some(9),
        }
    }

    /// Comprueba prioridad: MDR v2 conectado > MDR v2 emparejado > error `DeviceNotFound`.
    #[test]
    fn selects_connected_mdr_v2_before_disconnected_and_ignores_other_devices() {
        let devices = vec![
            dev("Mouse", "00:00:00:00:00:01", true, false),
            dev("XM6-Offline", "AA:AA:AA:AA:AA:01", false, true),
            dev("XM6-Online", "BB:BB:BB:BB:BB:02", true, true),
        ];
        assert_eq!(
            select_default_xm6_address(&devices).unwrap(),
            "BB:BB:BB:BB:BB:02"
        );

        let only_offline = vec![
            dev("Keyboard", "00:00:00:00:00:02", true, false),
            dev("XM6-Offline", "AA:AA:AA:AA:AA:01", false, true),
        ];
        assert_eq!(
            select_default_xm6_address(&only_offline).unwrap(),
            "AA:AA:AA:AA:AA:01"
        );

        let none_compatible = vec![dev("Speaker", "00:00:00:00:00:03", true, false)];
        assert!(matches!(
            select_default_xm6_address(&none_compatible),
            Err(TransportError::DeviceNotFound(_))
        ));
    }
}
