//! Backend nativo de Linux para Bluetooth Classic RFCOMM y descubrimiento BlueZ.
//!
//! Combina dos piezas sin requerir cabeceras C (`libdbus-dev` ni `libbluetooth-dev`):
//! 1. **Descubrimiento por D-Bus del sistema** usando `zbus` contra `org.bluez`
//!    (`org.freedesktop.DBus.ObjectManager::GetManagedObjects`), inspeccionando las
//!    propiedades `org.bluez.Device1` (`Address`, `Name`/`Alias`, `Connected`, `UUIDs`).
//! 2. **Enlace RFCOMM directo al kernel** mediante `libc::socket(AF_BLUETOOTH, SOCK_STREAM, BTPROTO_RFCOMM)`
//!    con `struct sockaddr_rc`, lecturas con timeout vía `libc::poll` y cierre seguro en `Drop`.

use std::collections::HashMap;
use std::io;
use std::mem;
use std::os::fd::RawFd;
use std::process::Command;
use std::time::Duration;
use xm6_core::frame::{SONY_MDR_V1_UUID, SONY_MDR_V2_UUID, XM6_DEFAULT_RFCOMM_CHANNEL};
use xm6_core::transport::{BluetoothDeviceInfo, BluetoothTransport};
use xm6_core::TransportError;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// Familia de sockets Bluetooth en el kernel de Linux (`AF_BLUETOOTH = 31`).
const AF_BLUETOOTH: libc::c_int = 31;
/// Protocolo Bluetooth Classic RFCOMM en el kernel de Linux (`BTPROTO_RFCOMM = 3`).
const BTPROTO_RFCOMM: libc::c_int = 3;

/// Equivalente exacto en memoria de `struct sockaddr_rc` de `<bluetooth/rfcomm.h>`.
#[repr(C)]
#[derive(Clone, Copy)]
struct SockAddrRc {
    /// Familia de direcciones (`AF_BLUETOOTH`).
    rc_family: libc::sa_family_t,
    /// Dirección Bluetooth en orden little-endian (invertido respecto al texto `AA:BB:...`).
    rc_bdaddr: [u8; 6],
    /// Canal RFCOMM destino (`1..=30`, habitualmente `9` en WH-1000XM6).
    rc_channel: u8,
}

/// Tipo devuelto por `org.freedesktop.DBus.ObjectManager.GetManagedObjects` en BlueZ.
type ManagedObjects =
    HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

/// Tiempo máximo de espera al establecer una conexión RFCOMM en Linux (evita bloqueos de ~40 s).
const RFCOMM_CONNECT_TIMEOUT_MS: libc::c_int = 8_000;

/// Convierte una dirección MAC `"AA:BB:CC:DD:EE:FF"` al orden invertido (`bdaddr_t`) de BlueZ Linux.
///
/// # Errores
/// Devuelve [`TransportError::ConnectionFailed`] si la cadena no tiene exactamente 6 octetos hexadecimales de 2 dígitos.
pub fn parse_bdaddr(address: &str) -> Result<[u8; 6], TransportError> {
    let mut bytes = crate::addr::parse_mac_bytes(address)?;
    // BlueZ expects bdaddr_t in little-endian (reversed) byte order.
    bytes.reverse();
    Ok(bytes)
}

/// Determina si un `errno` de socket Linux indica que el enlace RFCOMM remoto se perdió.
fn is_disconnect_errno(err: &io::Error) -> bool {
    matches!(
        err.raw_os_error(),
        Some(
            libc::EPIPE
                | libc::ECONNRESET
                | libc::ENOTCONN
                | libc::ESHUTDOWN
                | libc::EHOSTDOWN
                | libc::ENETDOWN
                | libc::ECONNABORTED
        )
    )
}

/// Descubre dispositivos Bluetooth emparejados consultando a BlueZ por el D-Bus del sistema.
///
/// Marca compatibilidad con [`SONY_MDR_V2_UUID`] y [`SONY_MDR_V1_UUID`], y ordena los resultados
/// colocando primero los auriculares MDR v2 conectados para facilitar la auto-selección.
pub fn discover_linux_devices() -> Result<Vec<BluetoothDeviceInfo>, TransportError> {
    let conn = Connection::system().map_err(|e| {
        TransportError::ConnectionFailed(format!("failed to connect to Linux system D-Bus: {e}"))
    })?;

    let proxy = zbus::blocking::Proxy::new(
        &conn,
        "org.bluez",
        "/",
        "org.freedesktop.DBus.ObjectManager",
    )
    .map_err(|e| TransportError::ConnectionFailed(format!("BlueZ D-Bus proxy error: {e}")))?;

    let objects: ManagedObjects = proxy.call("GetManagedObjects", &()).map_err(|e| {
        TransportError::ConnectionFailed(format!(
            "BlueZ GetManagedObjects failed (is bluetoothd running?): {e}"
        ))
    })?;

    let mut devices = Vec::new();
    for (_path, interfaces) in objects {
        let Some(props) = interfaces.get("org.bluez.Device1") else {
            continue;
        };

        let address = props
            .get("Address")
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();
        if address.is_empty() {
            continue;
        }

        let name = props
            .get("Name")
            .or_else(|| props.get("Alias"))
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_else(|| address.clone());

        let connected = props
            .get("Connected")
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(false);

        let uuids: Vec<String> = props
            .get("UUIDs")
            .and_then(|v| Vec::<String>::try_from(v.clone()).ok())
            .unwrap_or_default();

        let supports_mdr_v2 = uuids
            .iter()
            .any(|u| u.eq_ignore_ascii_case(SONY_MDR_V2_UUID));
        let supports_mdr_v1 = uuids
            .iter()
            .any(|u| u.eq_ignore_ascii_case(SONY_MDR_V1_UUID));

        devices.push(BluetoothDeviceInfo {
            name,
            address,
            connected,
            supports_mdr_v2,
            supports_mdr_v1,
            rfcomm_channel: supports_mdr_v2.then_some(XM6_DEFAULT_RFCOMM_CHANNEL),
        });
    }

    // Sort Sony MDR v2 connected devices first for ergonomic auto-selection.
    devices.sort_by(|a, b| {
        b.supports_mdr_v2
            .cmp(&a.supports_mdr_v2)
            .then_with(|| b.connected.cmp(&a.connected))
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(devices)
}

/// Intenta resolver el canal RFCOMM del servicio MDR v2 ejecutando `sdptool browse <address>`.
///
/// Si `sdptool` no está instalado o falla, recurre limpiamente a [`XM6_DEFAULT_RFCOMM_CHANNEL`] (`9`).
pub fn resolve_rfcomm_channel(address: &str) -> u8 {
    let output = Command::new("sdptool")
        .args(["browse", address])
        .output();

    if let Ok(out) = output {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(ch) = parse_sdptool_channel_for_uuid(&text, SONY_MDR_V2_UUID) {
                return ch;
            }
        }
    }

    XM6_DEFAULT_RFCOMM_CHANNEL
}

/// Extrae el número de `Channel:` del bloque de `sdptool browse` que contiene `target_uuid`.
fn parse_sdptool_channel_for_uuid(text: &str, target_uuid: &str) -> Option<u8> {
    let needle = target_uuid.to_ascii_lowercase();
    for block in text.split("Service Name:") {
        if block.to_ascii_lowercase().contains(&needle) {
            for line in block.lines() {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("Channel:") {
                    if let Ok(ch) = rest.trim().parse::<u8>() {
                        return Some(ch);
                    }
                }
            }
        }
    }
    None
}

/// Transporte nativo Linux BlueZ RFCOMM (`AF_BLUETOOTH`, `BTPROTO_RFCOMM`) sin dependencias C.
pub struct LinuxRfcommTransport {
    address: String,
    channel: u8,
    fd: Option<RawFd>,
}

impl LinuxRfcommTransport {
    /// Crea un transporte RFCOMM apuntando a `address`; si `channel` es `None`, consulta SDP/canal 9.
    pub fn new(address: impl Into<String>, channel: Option<u8>) -> Self {
        let address = address.into();
        let channel = channel.unwrap_or_else(|| resolve_rfcomm_channel(&address));
        Self {
            address,
            channel,
            fd: None,
        }
    }

    /// Devuelve la dirección MAC Bluetooth configurada para este transporte.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Devuelve el canal RFCOMM seleccionado para conectar.
    pub fn channel(&self) -> u8 {
        self.channel
    }
}

impl Drop for LinuxRfcommTransport {
    fn drop(&mut self) {
        let _ = self.disconnect();
    }
}

impl BluetoothTransport for LinuxRfcommTransport {
    fn connect(&mut self) -> Result<(), TransportError> {
        if self.fd.is_some() {
            return Ok(());
        }

        let bdaddr = parse_bdaddr(&self.address)?;
        let fd = unsafe {
            libc::socket(
                AF_BLUETOOTH,
                libc::SOCK_STREAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
                BTPROTO_RFCOMM,
            )
        };
        if fd < 0 {
            return Err(TransportError::ConnectionFailed(format!(
                "socket(AF_BLUETOOTH, BTPROTO_RFCOMM) failed: {}",
                io::Error::last_os_error()
            )));
        }

        let addr = SockAddrRc {
            rc_family: AF_BLUETOOTH as libc::sa_family_t,
            rc_bdaddr: bdaddr,
            rc_channel: self.channel,
        };

        let rc = unsafe {
            libc::connect(
                fd,
                (&addr as *const SockAddrRc).cast::<libc::sockaddr>(),
                mem::size_of::<SockAddrRc>() as libc::socklen_t,
            )
        };

        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINPROGRESS) {
                let mut pfd = libc::pollfd {
                    fd,
                    events: libc::POLLOUT,
                    revents: 0,
                };
                let ready = unsafe { libc::poll(&mut pfd, 1, RFCOMM_CONNECT_TIMEOUT_MS) };
                if ready <= 0 {
                    let wait_err = if ready == 0 {
                        io::Error::new(io::ErrorKind::TimedOut, "RFCOMM connect timed out")
                    } else {
                        io::Error::last_os_error()
                    };
                    unsafe { libc::close(fd) };
                    return Err(TransportError::ConnectionFailed(format!(
                        "RFCOMM connect to {} channel {} failed: {} (hint: ensure the WH-1000XM6 is connected in Bluetooth settings and no other app holds the control channel)",
                        self.address, self.channel, wait_err
                    )));
                }
                let mut so_err: libc::c_int = 0;
                let mut so_len = mem::size_of::<libc::c_int>() as libc::socklen_t;
                let gso = unsafe {
                    libc::getsockopt(
                        fd,
                        libc::SOL_SOCKET,
                        libc::SO_ERROR,
                        (&mut so_err as *mut libc::c_int).cast::<libc::c_void>(),
                        &mut so_len,
                    )
                };
                if gso < 0 || so_err != 0 {
                    let final_err = if gso < 0 {
                        io::Error::last_os_error()
                    } else {
                        io::Error::from_raw_os_error(so_err)
                    };
                    unsafe { libc::close(fd) };
                    return Err(TransportError::ConnectionFailed(format!(
                        "RFCOMM connect to {} channel {} failed: {} (hint: ensure the WH-1000XM6 is connected in Bluetooth settings and no other app holds the control channel)",
                        self.address, self.channel, final_err
                    )));
                }
            } else {
                unsafe { libc::close(fd) };
                return Err(TransportError::ConnectionFailed(format!(
                    "RFCOMM connect to {} channel {} failed: {} (hint: ensure the WH-1000XM6 is connected in Bluetooth settings and no other app holds the control channel)",
                    self.address, self.channel, err
                )));
            }
        }

        // Restaurar modo bloqueante para `send`/`read` tras completar el handshake con timeout.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags >= 0 {
            let _ = unsafe { libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK) };
        }

        self.fd = Some(fd);
        Ok(())
    }

    fn disconnect(&mut self) -> Result<(), TransportError> {
        if let Some(fd) = self.fd.take() {
            unsafe {
                libc::close(fd);
            }
        }
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.fd.is_some()
    }

    fn write_all(&mut self, mut data: &[u8]) -> Result<(), TransportError> {
        let fd = self.fd.ok_or(TransportError::NotConnected)?;
        while !data.is_empty() {
            // `MSG_NOSIGNAL` evita que una desconexión abrupta mate el proceso con `SIGPIPE`.
            let written = unsafe {
                libc::send(
                    fd,
                    data.as_ptr().cast::<libc::c_void>(),
                    data.len(),
                    libc::MSG_NOSIGNAL,
                )
            };
            if written < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                if is_disconnect_errno(&err) {
                    let _ = self.disconnect();
                    return Err(TransportError::Disconnected);
                }
                return Err(TransportError::Io(err));
            }
            if written == 0 {
                let _ = self.disconnect();
                return Err(TransportError::Disconnected);
            }
            data = &data[written as usize..];
        }
        Ok(())
    }

    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, TransportError> {
        let fd = self.fd.ok_or(TransportError::NotConnected)?;
        let timeout_ms = if timeout.is_zero() {
            0
        } else {
            timeout.as_millis().clamp(1, i32::MAX as u128) as libc::c_int
        };

        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };

        let ready = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
        if ready < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                return Err(TransportError::Timeout);
            }
            return Err(TransportError::Io(err));
        }
        if ready == 0 {
            return Err(TransportError::Timeout);
        }
        if (pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0
            && (pfd.revents & libc::POLLIN) == 0
        {
            let _ = self.disconnect();
            return Err(TransportError::Disconnected);
        }

        let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len()) };
        if n < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                return Err(TransportError::Timeout);
            }
            if is_disconnect_errno(&err) {
                let _ = self.disconnect();
                return Err(TransportError::Disconnected);
            }
            return Err(TransportError::Io(err));
        }
        if n == 0 {
            let _ = self.disconnect();
            return Err(TransportError::Disconnected);
        }
        Ok(n as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifica la inversión de octetos al formato little-endian (`bdaddr_t`) de BlueZ.
    #[test]
    fn parses_bdaddr_in_little_endian_order() {
        let parsed = parse_bdaddr("AA:BB:CC:DD:EE:FF").unwrap();
        assert_eq!(parsed, [0xFF, 0xEE, 0xDD, 0xCC, 0xBB, 0xAA]);
    }

    /// Verifica el rechazo de direcciones MAC incompletas, de 1 dígito o con caracteres no hexadecimales.
    #[test]
    fn rejects_malformed_bdaddr() {
        assert!(parse_bdaddr("AA:BB:CC").is_err());
        assert!(parse_bdaddr("A:BB:CC:DD:EE:FF").is_err());
        assert!(parse_bdaddr("ZZ:BB:CC:DD:EE:FF").is_err());
    }

    /// Comprueba la extracción del canal RFCOMM desde una salida típica de `sdptool browse`.
    #[test]
    fn parses_sdptool_channel_output() {
        let sample = r#"
Service Name: Sony MDR
Service RecHandle: 0x1000b
Service Class ID List:
  UUID 128: 956c7b26-d49a-4ba8-b03f-b17d393cb6e2
Protocol Descriptor List:
  "L2CAP" (0x0100)
  "RFCOMM" (0x0003)
    Channel: 9
"#;
        assert_eq!(
            parse_sdptool_channel_for_uuid(sample, SONY_MDR_V2_UUID),
            Some(9)
        );
    }
}
