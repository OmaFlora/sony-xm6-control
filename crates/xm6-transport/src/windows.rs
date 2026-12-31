//! Backend nativo de Windows para Bluetooth Classic RFCOMM mediante Winsock (`AF_BTH`) y Win32 Bluetooth API.
//!
//! - **Descubrimiento**: enumera dispositivos emparejados y conectados usando
//!   `BluetoothFindFirstDevice` / `BluetoothFindNextDevice` e inspecciona los servicios SDP
//!   instalados con `BluetoothEnumerateInstalledServices` para detectar `SONY_MDR_V2_UUID`.
//! - **Transporte RFCOMM**: abre un socket `AF_BTH` / `BTHPROTO_RFCOMM` con `SOCKADDR_BTH`.
//!   Si el usuario no especifica canal (`None`), utiliza `serviceClassId = SONY_MDR_V2_UUID`
//!   con `port = BT_PORT_ANY` (`0`) para que Windows resuelva el canal automáticamente por SDP.

use crate::addr::{format_bth_addr_u64, parse_bth_addr_u64, parse_uuid_to_guid_parts};
use std::io;
use std::mem;
use std::ptr;
use std::sync::OnceLock;
use std::time::Duration;
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::Bluetooth::{
    BluetoothEnumerateInstalledServices, BluetoothFindDeviceClose, BluetoothFindFirstDevice,
    BluetoothFindNextDevice, AF_BTH, BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS,
    BTHPROTO_RFCOMM, SOCKADDR_BTH,
};
use windows_sys::Win32::Foundation::ERROR_MORE_DATA;
use windows_sys::Win32::Networking::WinSock::{
    closesocket, connect, recv, select, send, socket, WSACleanup, WSAGetLastError, WSAStartup,
    FD_SET, INVALID_SOCKET, SOCKADDR, SOCKET, SOCKET_ERROR, SOCK_STREAM, TIMEVAL, WSADATA,
};
use xm6_core::frame::{SONY_MDR_V1_UUID, SONY_MDR_V2_UUID, XM6_DEFAULT_RFCOMM_CHANNEL};
use xm6_core::transport::{BluetoothDeviceInfo, BluetoothTransport};
use xm6_core::TransportError;

/// Inicialización única de Winsock 2.2 por proceso.
static WSA_INIT: OnceLock<Result<(), String>> = OnceLock::new();

/// Garantiza que `WSAStartup(2.2)` se haya ejecutado correctamente al menos una vez.
fn ensure_winsock_initialized() -> Result<(), TransportError> {
    let res = WSA_INIT.get_or_init(|| unsafe {
        let mut data: WSADATA = mem::zeroed();
        let rc = WSAStartup(0x0202, &mut data);
        if rc != 0 {
            Err(format!("WSAStartup failed with WinSock error {rc}"))
        } else {
            Ok(())
        }
    });
    res.clone().map_err(TransportError::ConnectionFailed)
}

/// Construye un `GUID` de Win32 a partir de una cadena UUID estándar.
fn uuid_to_guid(uuid: &str) -> Result<GUID, TransportError> {
    let (data1, data2, data3, data4) = parse_uuid_to_guid_parts(uuid)?;
    Ok(GUID {
        data1,
        data2,
        data3,
        data4,
    })
}

/// Compara dos `GUID` de Win32 campo por campo.
fn guid_eq(a: &GUID, b: &GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}

/// Extrae el nombre UTF-16 terminado en nulo de `BLUETOOTH_DEVICE_INFO::szName`.
fn decode_utf16_z(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

/// Enumera los GUIDs de servicios Bluetooth registrados en Windows para un dispositivo dado.
fn enumerate_device_services(info: &BLUETOOTH_DEVICE_INFO) -> Vec<GUID> {
    let mut count: u32 = 0;
    let first = unsafe {
        BluetoothEnumerateInstalledServices(
            ptr::null_mut(),
            info as *const _,
            &mut count,
            ptr::null_mut(),
        )
    };
    if first != ERROR_MORE_DATA && count == 0 {
        return Vec::new();
    }
    let mut guids = vec![
        GUID {
            data1: 0,
            data2: 0,
            data3: 0,
            data4: [0; 8],
        };
        count as usize
    ];
    let rc = unsafe {
        BluetoothEnumerateInstalledServices(
            ptr::null_mut(),
            info as *const _,
            &mut count,
            guids.as_mut_ptr(),
        )
    };
    if rc == 0 {
        guids.truncate(count as usize);
        guids
    } else {
        Vec::new()
    }
}

/// Descubre dispositivos Bluetooth emparejados/conectados mediante la Win32 Bluetooth API.
pub fn discover_windows_devices() -> Result<Vec<BluetoothDeviceInfo>, TransportError> {
    let mdr_v2_guid = uuid_to_guid(SONY_MDR_V2_UUID)?;
    let mdr_v1_guid = uuid_to_guid(SONY_MDR_V1_UUID)?;

    let params = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: 1,
        fReturnRemembered: 1,
        fReturnUnknown: 0,
        fReturnConnected: 1,
        fIssueInquiry: 0,
        cTimeoutMultiplier: 0,
        hRadio: ptr::null_mut(),
    };

    let mut info: BLUETOOTH_DEVICE_INFO = unsafe { mem::zeroed() };
    info.dwSize = mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32;

    let find_handle = unsafe { BluetoothFindFirstDevice(&params, &mut info) };
    if find_handle.is_null() {
        return Ok(Vec::new());
    }

    let mut devices = Vec::new();
    loop {
        let addr_u64 = unsafe { info.Address.Anonymous.ullLong };
        let address = format_bth_addr_u64(addr_u64);
        let name = {
            let decoded = decode_utf16_z(&info.szName);
            if decoded.is_empty() {
                address.clone()
            } else {
                decoded
            }
        };
        let connected = info.fConnected != 0;
        let services = enumerate_device_services(&info);
        let supports_mdr_v2 = services.iter().any(|g| guid_eq(g, &mdr_v2_guid));
        let supports_mdr_v1 = services.iter().any(|g| guid_eq(g, &mdr_v1_guid));

        devices.push(BluetoothDeviceInfo {
            name,
            address,
            connected,
            supports_mdr_v2,
            supports_mdr_v1,
            rfcomm_channel: supports_mdr_v2.then_some(XM6_DEFAULT_RFCOMM_CHANNEL),
        });

        let has_next = unsafe { BluetoothFindNextDevice(find_handle, &mut info) };
        if has_next == 0 {
            break;
        }
    }

    unsafe {
        BluetoothFindDeviceClose(find_handle);
    }

    devices.sort_by(|a, b| {
        b.supports_mdr_v2
            .cmp(&a.supports_mdr_v2)
            .then_with(|| b.connected.cmp(&a.connected))
            .then_with(|| a.name.cmp(&b.name))
    });

    Ok(devices)
}

/// Transporte nativo Bluetooth Classic RFCOMM para Windows sobre Winsock (`AF_BTH`).
pub struct WindowsRfcommTransport {
    address: String,
    channel: Option<u8>,
    sock: Option<SOCKET>,
}

impl WindowsRfcommTransport {
    /// Crea un transporte RFCOMM de Windows apuntando a `address` y canal opcional `channel`.
    ///
    /// Cuando `channel` es `None`, conecta usando el `GUID` Sony MDR v2 con `port = 0` (`BT_PORT_ANY`)
    /// para resolver el canal dinámicamente mediante SDP en Windows.
    pub fn new(address: impl Into<String>, channel: Option<u8>) -> Self {
        Self {
            address: address.into(),
            channel,
            sock: None,
        }
    }

    /// Devuelve la dirección MAC Bluetooth configurada.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Devuelve el canal RFCOMM explícito si fue configurado (`None` = resolución SDP automática).
    pub fn channel(&self) -> Option<u8> {
        self.channel
    }
}

impl Drop for WindowsRfcommTransport {
    fn drop(&mut self) {
        let _ = self.disconnect();
    }
}

impl BluetoothTransport for WindowsRfcommTransport {
    fn connect(&mut self) -> Result<(), TransportError> {
        if self.sock.is_some() {
            return Ok(());
        }

        ensure_winsock_initialized()?;
        let bt_addr = parse_bth_addr_u64(&self.address)?;
        let service_guid = uuid_to_guid(SONY_MDR_V2_UUID)?;

        let sock = unsafe { socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32) };
        if sock == INVALID_SOCKET {
            let code = unsafe { WSAGetLastError() };
            return Err(TransportError::ConnectionFailed(format!(
                "Winsock socket(AF_BTH, BTHPROTO_RFCOMM) failed (WSA error {code})"
            )));
        }

        let addr = SOCKADDR_BTH {
            addressFamily: AF_BTH as u16,
            btAddr: bt_addr,
            serviceClassId: if self.channel.is_some() {
                GUID {
                    data1: 0,
                    data2: 0,
                    data3: 0,
                    data4: [0; 8],
                }
            } else {
                service_guid
            },
            port: self.channel.map(u32::from).unwrap_or(0),
        };

        let rc = unsafe {
            connect(
                sock,
                (&addr as *const SOCKADDR_BTH).cast::<SOCKADDR>(),
                mem::size_of::<SOCKADDR_BTH>() as i32,
            )
        };
        if rc == SOCKET_ERROR {
            let code = unsafe { WSAGetLastError() };
            unsafe {
                closesocket(sock);
            }
            return Err(TransportError::ConnectionFailed(format!(
                "Winsock RFCOMM connect to {} failed (WSA error {code}; verifica que los WH-1000XM6 estén conectados y ningún otro cliente use el canal)",
                self.address
            )));
        }

        self.sock = Some(sock);
        Ok(())
    }

    fn disconnect(&mut self) -> Result<(), TransportError> {
        if let Some(sock) = self.sock.take() {
            unsafe {
                closesocket(sock);
            }
        }
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.sock.is_some()
    }

    fn write_all(&mut self, mut data: &[u8]) -> Result<(), TransportError> {
        let sock = self.sock.ok_or(TransportError::NotConnected)?;
        while !data.is_empty() {
            let chunk_len = data.len().min(i32::MAX as usize) as i32;
            let sent = unsafe { send(sock, data.as_ptr(), chunk_len, 0) };
            if sent == SOCKET_ERROR {
                let code = unsafe { WSAGetLastError() };
                if matches!(code, 10053 | 10054 | 10057 | 10058) {
                    let _ = self.disconnect();
                    return Err(TransportError::Disconnected);
                }
                return Err(TransportError::Io(io::Error::from_raw_os_error(code)));
            }
            if sent == 0 {
                let _ = self.disconnect();
                return Err(TransportError::Disconnected);
            }
            data = &data[sent as usize..];
        }
        Ok(())
    }

    fn read_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, TransportError> {
        let sock = self.sock.ok_or(TransportError::NotConnected)?;

        let mut read_set: FD_SET = unsafe { mem::zeroed() };
        read_set.fd_count = 1;
        read_set.fd_array[0] = sock;

        let tv = TIMEVAL {
            tv_sec: timeout.as_secs().min(i32::MAX as u64) as i32,
            tv_usec: timeout.subsec_micros() as i32,
        };

        let ready = unsafe { select(0, &mut read_set, ptr::null_mut(), ptr::null_mut(), &tv) };
        if ready == SOCKET_ERROR {
            let code = unsafe { WSAGetLastError() };
            return Err(TransportError::Io(io::Error::from_raw_os_error(code)));
        }
        if ready == 0 {
            return Err(TransportError::Timeout);
        }

        let cap = buf.len().min(i32::MAX as usize) as i32;
        let n = unsafe { recv(sock, buf.as_mut_ptr(), cap, 0) };
        if n == SOCKET_ERROR {
            let code = unsafe { WSAGetLastError() };
            if matches!(code, 10053 | 10054 | 10057 | 10058) {
                let _ = self.disconnect();
                return Err(TransportError::Disconnected);
            }
            return Err(TransportError::Io(io::Error::from_raw_os_error(code)));
        }
        if n == 0 {
            let _ = self.disconnect();
            return Err(TransportError::Disconnected);
        }
        Ok(n as usize)
    }
}

/// Referencia interna para evitar advertencias si se añade limpieza explícita de Winsock.
#[allow(dead_code)]
fn _wsa_cleanup_symbol_ref() {
    let _ = WSACleanup as unsafe extern "system" fn() -> i32;
}
