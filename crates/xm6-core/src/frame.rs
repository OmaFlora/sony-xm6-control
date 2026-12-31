//! Capa de entramado binario del protocolo Sony MDR v2 sobre Bluetooth RFCOMM.
//!
//! # Formato en el cable
//!
//! Cada trama viaja delimitada por marcadores ASCII `'>'` (`0x3E`) y `'<'` (`0x3C`):
//!
//! ```text
//! [0x3E] | escape( data_type:1 | seq:1 | payload_len:u32 BE | payload:N | checksum:1 ) | [0x3C]
//! ```
//!
//! - **Escape**: cualquier byte `0x3C`, `0x3D` o `0x3E` dentro del cuerpo se reemplaza por
//!   `0x3D` seguido de `byte & 0xEF` (al desescapar se restaura con `byte | 0x10`).
//! - **Checksum**: suma módulo 256 (`wrapping_add`) de todos los bytes del cuerpo sin escapar
//!   (cabecera + payload), excluyendo los marcadores `0x3E`/`0x3C`.
//! - **Secuencia (`seq`)**: alterna `0 <-> 1` en modo Stop-and-Wait; los ACK devuelven `1 - seq`.
//! - **Límite de memoria**: [`FrameStreamDecoder`] acota cada trama a [`MAX_FRAME_WIRE_LEN`]
//!   bytes en el cable para evitar crecimiento sin límite ante ruido RFCOMM.

use crate::error::{Result, Xm6Error};

/// Marcador de inicio de trama (`'>'`).
pub const START_MARKER: u8 = 0x3E;
/// Marcador de fin de trama (`'<'`).
pub const END_MARKER: u8 = 0x3C;
/// Prefijo de escape (`'='`) para codificar bytes reservados dentro del cuerpo.
pub const ESCAPE_MARKER: u8 = 0x3D;

/// Máscara aplicada al escapar bytes especiales (`0x3C`, `0x3D`, `0x3E`).
pub const ESCAPE_MASK: u8 = 0xEF;
/// Bit restaurado al desescapar el byte que sigue a `0x3D`.
pub const UNESCAPE_BIT: u8 = 0x10;

/// Tamaño máximo aceptado por [`FrameStreamDecoder`] para una trama en el cable (4 KiB).
///
/// Protege contra consumo ilimitado de memoria si el flujo RFCOMM entrega ruido sin `0x3C`.
pub const MAX_FRAME_WIRE_LEN: usize = 4096;

/// UUID del servicio Sony MDR v2 sobre Bluetooth Classic RFCOMM (WH-1000XM4/XM5/XM6).
pub const SONY_MDR_V2_UUID: &str = "956c7b26-d49a-4ba8-b03f-b17d393cb6e2";
/// UUID legado del servicio Sony MDR v1 (WH-1000XM3 y anteriores), usado para diagnóstico.
pub const SONY_MDR_V1_UUID: &str = "96cc203e-5068-46ad-b32d-e316f5e069ba";
/// Canal RFCOMM por defecto expuesto por WH-1000XM6 para MDR v2 cuando SDP no está disponible.
pub const XM6_DEFAULT_RFCOMM_CHANNEL: u8 = 9;

/// Tipos de trama (canal lógico) del protocolo Sony MDR v2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataType {
    /// Trama de acuse de recibo bidireccional (`0x01`), siempre con payload vacío.
    Ack,
    /// Tabla primaria de comandos MDR (`0x0C`), utilizada para la mayoría de ajustes XM6.
    DataMdr,
    /// Tabla secundaria de comandos MDR (`0x0E`), utilizada para Multipoint y comandos extendidos.
    DataMdrNo2,
    /// Canal común / metadatos (`0x09`).
    DataCommon,
    /// Cualquier identificador desconocido preservado intacto para compatibilidad futura.
    Unknown(u8),
}

impl DataType {
    /// Convierte el tipo de trama a su byte en el protocolo MDR v2.
    pub fn as_u8(self) -> u8 {
        match self {
            Self::Ack => 0x01,
            Self::DataMdr => 0x0C,
            Self::DataMdrNo2 => 0x0E,
            Self::DataCommon => 0x09,
            Self::Unknown(v) => v,
        }
    }

    /// Construye un [`DataType`] a partir del byte de cabecera recibido en la trama.
    pub fn from_u8(value: u8) -> Self {
        match value {
            0x01 => Self::Ack,
            0x0C => Self::DataMdr,
            0x0E => Self::DataMdrNo2,
            0x09 => Self::DataCommon,
            other => Self::Unknown(other),
        }
    }
}

/// Trama Sony MDR v2 decodificada en memoria.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Tipo de canal lógico de la trama (`Ack`, `DataMdr`, `DataMdrNo2`, etc.).
    pub data_type: DataType,
    /// Número de secuencia Stop-and-Wait (`0` o `1`).
    pub seq: u8,
    /// Carga útil sin escapar (vacía para tramas `Ack`).
    pub payload: Vec<u8>,
}

impl Frame {
    /// Crea una trama genérica enmascarando `seq` al bit menos significativo (`0` o `1`).
    pub fn new(data_type: DataType, seq: u8, payload: Vec<u8>) -> Self {
        Self {
            data_type,
            seq: seq & 0x01,
            payload,
        }
    }

    /// Crea una trama `Ack` (`0x01`) con el siguiente número de secuencia esperado (`1 - seq`).
    pub fn ack(next_seq: u8) -> Self {
        Self {
            data_type: DataType::Ack,
            seq: next_seq & 0x01,
            payload: Vec::new(),
        }
    }

    /// Crea una trama de comandos de Tabla 1 (`DataMdr`, `0x0C`).
    pub fn data_mdr(seq: u8, payload: Vec<u8>) -> Self {
        Self::new(DataType::DataMdr, seq, payload)
    }

    /// Crea una trama de comandos de Tabla 2 (`DataMdrNo2`, `0x0E`).
    pub fn data_mdr_no2(seq: u8, payload: Vec<u8>) -> Self {
        Self::new(DataType::DataMdrNo2, seq, payload)
    }

    /// Serializa la trama a bytes listos para transmitir por RFCOMM (`0x3E ... 0x3C`).
    ///
    /// Calcula el checksum de 8 bits sobre la cabecera y el payload sin escapar,
    /// escapa los bytes `0x3C`, `0x3D` y `0x3E`, y añade los marcadores de inicio y fin.
    pub fn encode(&self) -> Vec<u8> {
        let len = u32::try_from(self.payload.len()).unwrap_or(u32::MAX);
        let len_bytes = len.to_be_bytes();

        let mut raw = Vec::with_capacity(6 + self.payload.len() + 1);
        raw.push(self.data_type.as_u8());
        raw.push(self.seq);
        raw.extend_from_slice(&len_bytes);
        raw.extend_from_slice(&self.payload);

        let checksum = compute_checksum(&raw);
        raw.push(checksum);

        let mut wire = Vec::with_capacity(raw.len() + 4);
        wire.push(START_MARKER);
        for b in raw {
            match b {
                START_MARKER | END_MARKER | ESCAPE_MARKER => {
                    wire.push(ESCAPE_MARKER);
                    wire.push(b & ESCAPE_MASK);
                }
                _ => wire.push(b),
            }
        }
        wire.push(END_MARKER);
        wire
    }

    /// Decodifica una trama completa del cable (`0x3E ... 0x3C`) verificando escape, longitud y checksum.
    ///
    /// # Errores
    /// - [`Xm6Error::InvalidFrame`] si faltan marcadores, hay secuencias de escape inválidas,
    ///   el cuerpo mide menos de 7 bytes o la longitud declarada no coincide con el payload.
    /// - [`Xm6Error::ChecksumMismatch`] si el checksum calculado difiere del recibido.
    pub fn decode(wire: &[u8]) -> Result<Self> {
        if wire.len() < 2 || wire[0] != START_MARKER || *wire.last().unwrap() != END_MARKER {
            return Err(Xm6Error::InvalidFrame(
                "missing start (0x3E) or end (0x3C) frame markers".into(),
            ));
        }

        let inner = &wire[1..wire.len() - 1];
        let unescaped = unescape_bytes(inner)?;
        // Minimum unescaped body: type(1) + seq(1) + len(4) + checksum(1) = 7 bytes.
        if unescaped.len() < 7 {
            return Err(Xm6Error::InvalidFrame(format!(
                "frame body too short: {} bytes",
                unescaped.len()
            )));
        }

        let body_without_checksum = &unescaped[..unescaped.len() - 1];
        let actual_checksum = *unescaped.last().unwrap();
        let expected_checksum = compute_checksum(body_without_checksum);
        if actual_checksum != expected_checksum {
            return Err(Xm6Error::ChecksumMismatch {
                expected: expected_checksum,
                actual: actual_checksum,
            });
        }

        let data_type = DataType::from_u8(unescaped[0]);
        let seq = unescaped[1];
        let declared_len =
            u32::from_be_bytes([unescaped[2], unescaped[3], unescaped[4], unescaped[5]]) as usize;
        let payload = &unescaped[6..unescaped.len() - 1];

        if payload.len() != declared_len {
            return Err(Xm6Error::InvalidFrame(format!(
                "payload length mismatch: header declares {declared_len}, actual {}",
                payload.len()
            )));
        }

        Ok(Self {
            data_type,
            seq,
            payload: payload.to_vec(),
        })
    }
}

/// Calcula el checksum MDR v2 como suma módulo 256 (`wrapping_add`) de todos los bytes.
pub fn compute_checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b))
}

/// Revierte las secuencias de escape `0x3D <byte>` del cuerpo interno de una trama.
///
/// Rechaza escapes truncados al final del buffer o bytes restaurados que no correspondan
/// a uno de los marcadores reservados (`0x3C`, `0x3D`, `0x3E`).
fn unescape_bytes(input: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let b = input[i];
        if b == ESCAPE_MARKER {
            i += 1;
            if i >= input.len() {
                return Err(Xm6Error::InvalidFrame(
                    "dangling escape byte 0x3D at end of frame".into(),
                ));
            }
            let restored = input[i] | UNESCAPE_BIT;
            if !matches!(restored, START_MARKER | END_MARKER | ESCAPE_MARKER) {
                return Err(Xm6Error::InvalidFrame(format!(
                    "invalid escaped byte 0x{:02X} -> 0x{:02X}",
                    input[i], restored
                )));
            }
            out.push(restored);
        } else {
            out.push(b);
        }
        i += 1;
    }
    Ok(out)
}

/// Decodificador incremental de flujo para lecturas RFCOMM que fragmentan o agrupan tramas.
///
/// Descarta bytes previos a `START_MARKER` y acota la acumulación a [`MAX_FRAME_WIRE_LEN`].
#[derive(Debug, Default)]
pub struct FrameStreamDecoder {
    buf: Vec<u8>,
    in_frame: bool,
}

impl FrameStreamDecoder {
    /// Crea un decodificador incremental vacío listo para recibir chunks RFCOMM.
    pub fn new() -> Self {
        Self::default()
    }

    /// Alimenta bytes crudos recibidos desde RFCOMM y devuelve todas las tramas completas
    /// detectadas junto con sus bytes exactos del cable (útiles para logging hexadecimal).
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Result<(Frame, Vec<u8>)>> {
        let mut results = Vec::new();
        for &b in chunk {
            if b == START_MARKER {
                self.buf.clear();
                self.buf.push(b);
                self.in_frame = true;
            } else if self.in_frame {
                self.buf.push(b);
                if b == END_MARKER {
                    let raw = std::mem::take(&mut self.buf);
                    self.in_frame = false;
                    match Frame::decode(&raw) {
                        Ok(frame) => results.push(Ok((frame, raw))),
                        Err(e) => results.push(Err(e)),
                    }
                } else if self.buf.len() >= MAX_FRAME_WIRE_LEN {
                    self.buf.clear();
                    self.in_frame = false;
                    results.push(Err(Xm6Error::InvalidFrame(format!(
                        "frame exceeded maximum wire length ({MAX_FRAME_WIRE_LEN} bytes)"
                    ))));
                }
            }
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifica codificación y decodificación de una trama ACK simple.
    #[test]
    fn roundtrip_simple_ack() {
        let frame = Frame::ack(1);
        let encoded = frame.encode();
        assert_eq!(encoded.first(), Some(&START_MARKER));
        assert_eq!(encoded.last(), Some(&END_MARKER));
        let decoded = Frame::decode(&encoded).unwrap();
        assert_eq!(decoded, frame);
    }

    /// Comprueba que los bytes reservados `0x3C`, `0x3D`, `0x3E` se escapan y restauran intactos.
    #[test]
    fn roundtrip_with_special_bytes_escaped() {
        let payload = vec![0x3C, 0x3D, 0x3E, 0x00, 0xFF, 0x3E, 0x3C];
        let frame = Frame::data_mdr(0, payload.clone());
        let wire = frame.encode();
        // Ensure no raw 0x3C or 0x3E appears inside the frame body.
        let body = &wire[1..wire.len() - 1];
        assert!(!body.contains(&START_MARKER));
        assert!(!body.contains(&END_MARKER));
        let decoded = Frame::decode(&wire).unwrap();
        assert_eq!(decoded.payload, payload);
        assert_eq!(decoded.data_type, DataType::DataMdr);
        assert_eq!(decoded.seq, 0);
    }

    /// Comprueba que una alteración en el checksum produce `ChecksumMismatch`.
    #[test]
    fn rejects_corrupted_checksum() {
        let frame = Frame::data_mdr(1, vec![0x22, 0x00]);
        let mut wire = frame.encode();
        // Flip a bit in the payload byte inside wire.
        let len = wire.len();
        wire[len - 2] ^= 0x01;
        let err = Frame::decode(&wire).unwrap_err();
        assert!(matches!(err, Xm6Error::ChecksumMismatch { .. }));
    }

    /// Verifica que el decodificador de flujo reensambla tramas fragmentadas y agrupadas ignorando ruido previo.
    #[test]
    fn stream_decoder_handles_fragmented_and_coalesced_frames() {
        let f1 = Frame::data_mdr(0, vec![0x22, 0x00]);
        let f2 = Frame::ack(1);
        let mut combined = vec![0xAA, 0xBB]; // leading noise ignored
        combined.extend(f1.encode());
        combined.extend(f2.encode());

        let mut decoder = FrameStreamDecoder::new();
        let mut decoded = Vec::new();
        for chunk in combined.chunks(3) {
            for item in decoder.push(chunk) {
                decoded.push(item.unwrap().0);
            }
        }
        assert_eq!(decoded, vec![f1, f2]);
    }

    /// Verifica que `FrameStreamDecoder` corta tramas sin cierre al superar `MAX_FRAME_WIRE_LEN` y se recupera después.
    #[test]
    fn stream_decoder_rejects_oversized_unterminated_frame_and_recovers() {
        let mut decoder = FrameStreamDecoder::new();
        let mut noise = vec![START_MARKER];
        noise.resize(MAX_FRAME_WIRE_LEN + 10, 0x41);
        let res = decoder.push(&noise);
        assert_eq!(res.len(), 1);
        assert!(matches!(res[0], Err(Xm6Error::InvalidFrame(_))));

        // Una trama válida posterior debe decodificarse con normalidad.
        let valid = Frame::ack(0);
        let recovered = decoder.push(&valid.encode());
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].as_ref().unwrap().0, valid);
    }

    /// Verifica el rechazo de escapes truncados o que no decodifican a bytes reservados.
    #[test]
    fn rejects_invalid_escape_sequences() {
        let dangling = [START_MARKER, 0x01, 0x00, ESCAPE_MARKER, END_MARKER];
        assert!(matches!(
            Frame::decode(&dangling),
            Err(Xm6Error::InvalidFrame(_))
        ));

        let bad_target = [START_MARKER, ESCAPE_MARKER, 0x05, END_MARKER];
        assert!(matches!(
            Frame::decode(&bad_target),
            Err(Xm6Error::InvalidFrame(_))
        ));
    }
}
