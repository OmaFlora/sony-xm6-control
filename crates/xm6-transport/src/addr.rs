//! Utilidades portables de parseo de direcciones MAC Bluetooth y UUIDs de servicio SDP.
//!
//! Este módulo se compila y prueba en todos los sistemas operativos para garantizar que
//! las conversiones de direcciones (`u64` de Windows `BTH_ADDR`, bytes big-endian y GUIDs
//! Win32) queden cubiertas por la suite de pruebas incluso en hosts Linux.

use xm6_core::TransportError;

/// Parsea una dirección MAC `"AA:BB:CC:DD:EE:FF"` en 6 octetos en orden de red (big-endian).
///
/// # Errores
/// Devuelve [`TransportError::ConnectionFailed`] si el formato o algún octeto hexadecimal es inválido.
pub fn parse_mac_bytes(address: &str) -> Result<[u8; 6], TransportError> {
    let parts: Vec<&str> = address.trim().split(':').collect();
    if parts.len() != 6 {
        return Err(TransportError::ConnectionFailed(format!(
            "invalid Bluetooth MAC address '{address}' (expected AA:BB:CC:DD:EE:FF)"
        )));
    }
    let mut out = [0u8; 6];
    for (i, part) in parts.iter().enumerate() {
        if part.len() != 2 {
            return Err(TransportError::ConnectionFailed(format!(
                "invalid hex octet '{part}' in Bluetooth address '{address}'"
            )));
        }
        out[i] = u8::from_str_radix(part, 16).map_err(|_| {
            TransportError::ConnectionFailed(format!(
                "invalid hex octet '{part}' in Bluetooth address '{address}'"
            ))
        })?;
    }
    Ok(out)
}

/// Convierte una dirección MAC `"AA:BB:CC:DD:EE:FF"` al entero `u64` (`BTH_ADDR`) usado por Winsock `AF_BTH`.
///
/// El primer octeto (`AA`) ocupa los bits `47..40` y el último (`FF`) los bits `7..0`.
pub fn parse_bth_addr_u64(address: &str) -> Result<u64, TransportError> {
    let b = parse_mac_bytes(address)?;
    Ok(((b[0] as u64) << 40)
        | ((b[1] as u64) << 32)
        | ((b[2] as u64) << 24)
        | ((b[3] as u64) << 16)
        | ((b[4] as u64) << 8)
        | (b[5] as u64))
}

/// Formatea un `BTH_ADDR` (`u64` de Win32) como cadena estándar `"AA:BB:CC:DD:EE:FF"`.
pub fn format_bth_addr_u64(addr: u64) -> String {
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        (addr >> 40) & 0xFF,
        (addr >> 32) & 0xFF,
        (addr >> 24) & 0xFF,
        (addr >> 16) & 0xFF,
        (addr >> 8) & 0xFF,
        addr & 0xFF
    )
}

/// Descompone un UUID canónico (`xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`) en las 4 partes de un `GUID` Win32:
/// `(data1: u32, data2: u16, data3: u16, data4: [u8; 8])`.
pub fn parse_uuid_to_guid_parts(uuid: &str) -> Result<(u32, u16, u16, [u8; 8]), TransportError> {
    let hex: String = uuid.chars().filter(|&c| c != '-').collect();
    if hex.len() != 32 {
        return Err(TransportError::ConnectionFailed(format!(
            "invalid UUID '{uuid}' (expected 32 hex digits)"
        )));
    }

    let data1 = u32::from_str_radix(&hex[0..8], 16)
        .map_err(|_| TransportError::ConnectionFailed(format!("invalid UUID data1 in '{uuid}'")))?;
    let data2 = u16::from_str_radix(&hex[8..12], 16)
        .map_err(|_| TransportError::ConnectionFailed(format!("invalid UUID data2 in '{uuid}'")))?;
    let data3 = u16::from_str_radix(&hex[12..16], 16)
        .map_err(|_| TransportError::ConnectionFailed(format!("invalid UUID data3 in '{uuid}'")))?;

    let mut data4 = [0u8; 8];
    for (i, slot) in data4.iter_mut().enumerate() {
        let start = 16 + i * 2;
        *slot = u8::from_str_radix(&hex[start..start + 2], 16).map_err(|_| {
            TransportError::ConnectionFailed(format!("invalid UUID data4 in '{uuid}'"))
        })?;
    }

    Ok((data1, data2, data3, data4))
}

#[cfg(test)]
mod tests {
    use super::*;
    use xm6_core::SONY_MDR_V2_UUID;

    /// Verifica el ida y vuelta entre texto MAC y entero `BTH_ADDR` (`u64`) de Windows.
    #[test]
    fn roundtrips_windows_bth_addr_u64() {
        let raw = parse_bth_addr_u64("aa:bb:cc:dd:ee:ff").unwrap();
        assert_eq!(raw, 0x0000_AABB_CCDD_EEFF);
        assert_eq!(format_bth_addr_u64(raw), "AA:BB:CC:DD:EE:FF");
        assert!(parse_bth_addr_u64("AA:BB:CC").is_err());
        assert!(parse_bth_addr_u64("A:BB:CC:DD:EE:FF").is_err());
    }

    /// Verifica la descomposición del UUID Sony MDR v2 a componentes GUID de Win32.
    #[test]
    fn parses_sony_mdr_v2_uuid_to_guid_parts() {
        let (d1, d2, d3, d4) = parse_uuid_to_guid_parts(SONY_MDR_V2_UUID).unwrap();
        assert_eq!(d1, 0x956C_7B26);
        assert_eq!(d2, 0xD49A);
        assert_eq!(d3, 0x4BA8);
        assert_eq!(d4, [0xB0, 0x3F, 0xB1, 0x7D, 0x39, 0x3C, 0xB6, 0xE2]);
        assert!(parse_uuid_to_guid_parts("not-a-uuid").is_err());
    }
}
