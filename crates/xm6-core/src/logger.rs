//! Registro hexadecimal de tramas MDR v2 para depuración y validación con hardware real.
//!
//! Proporciona el trait [`ProtocolLogger`] y dos implementaciones:
//! - [`NoopLogger`]: sin coste cuando la depuración está desactivada.
//! - [`HexLogger`]: imprime marcas de tiempo en milisegundos, dirección (`TX`/`RX`),
//!   tipo de trama, secuencia, payload y bytes crudos en `stderr` y/o archivo.

use crate::frame::Frame;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

/// Dirección de una trama registrada en el flujo RFCOMM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameDirection {
    /// Trama transmitida desde el host hacia los auriculares.
    Tx,
    /// Trama recibida desde los auriculares hacia el host.
    Rx,
}

impl FrameDirection {
    /// Representación textual corta (`"TX"` o `"RX"`) usada en las líneas de log.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tx => "TX",
            Self::Rx => "RX",
        }
    }
}

/// Sumidero thread-safe para transcripciones hexadecimales del protocolo (`--debug-protocol`).
pub trait ProtocolLogger: Send + Sync {
    /// Registra una trama enviada o recibida junto con su representación binaria en el cable.
    fn log_frame(&self, dir: FrameDirection, wire: &[u8], frame: &Frame);

    /// Registra una nota informativa de ciclo de vida (conexión, handshake, etc.).
    fn log_note(&self, message: &str);
}

/// Logger vacío usado por defecto cuando la depuración de protocolo está desactivada.
#[derive(Debug, Default)]
pub struct NoopLogger;

impl ProtocolLogger for NoopLogger {
    fn log_frame(&self, _dir: FrameDirection, _wire: &[u8], _frame: &Frame) {}
    fn log_note(&self, _message: &str) {}
}

/// Escribe transcripciones hexadecimales con timestamp a `stderr` y/o un archivo en modo append.
pub struct HexLogger {
    to_stderr: bool,
    file: Option<Mutex<std::fs::File>>,
}

impl HexLogger {
    /// Crea un logger que escribe únicamente en `stderr`.
    pub fn stderr() -> Self {
        Self {
            to_stderr: true,
            file: None,
        }
    }

    /// Crea un logger que escribe en `path` (creándolo si no existe, en modo append) y opcionalmente en `stderr`.
    pub fn with_file(to_stderr: bool, path: &Path) -> std::io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self {
            to_stderr,
            file: Some(Mutex::new(file)),
        })
    }

    /// Construye un logger opcional a partir de los flags estándar (`--debug-protocol` / `--log-file`).
    ///
    /// Devuelve `Ok(None)` si ambos están desactivados.
    pub fn from_flags(
        to_stderr: bool,
        log_file: Option<&Path>,
    ) -> std::io::Result<Option<Arc<dyn ProtocolLogger>>> {
        match (to_stderr, log_file) {
            (false, None) => Ok(None),
            (true, None) => Ok(Some(Arc::new(Self::stderr()))),
            (stderr, Some(path)) => Ok(Some(Arc::new(Self::with_file(stderr, path)?))),
        }
    }

    /// Emite una línea formateada hacia `stderr` y/o el archivo protegido por `Mutex`.
    fn write_line(&self, line: &str) {
        if self.to_stderr {
            eprintln!("{line}");
        }
        if let Some(ref file) = self.file {
            if let Ok(mut guard) = file.lock() {
                let _ = writeln!(guard, "{line}");
                let _ = guard.flush();
            }
        }
    }
}

impl ProtocolLogger for HexLogger {
    fn log_frame(&self, dir: FrameDirection, wire: &[u8], frame: &Frame) {
        let ts = now_millis();
        let hex_wire = format_hex(wire);
        let hex_payload = format_hex(&frame.payload);
        let line = format!(
            "[{ts}] {} type={:?}(0x{:02X}) seq={} len={} payload=[{}] wire=[{}]",
            dir.as_str(),
            frame.data_type,
            frame.data_type.as_u8(),
            frame.seq,
            frame.payload.len(),
            hex_payload,
            hex_wire
        );
        self.write_line(&line);
    }

    fn log_note(&self, message: &str) {
        let ts = now_millis();
        self.write_line(&format!("[{ts}] NOTE {message}"));
    }
}

/// Formatea un slice de bytes como pares hexadecimales en mayúsculas separados por espacio.
pub fn format_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Devuelve el tiempo actual en milisegundos desde `UNIX_EPOCH` (o `0` si el reloj es anterior).
fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;

    /// Verifica el formateo hexadecimal con slice vacío y varios bytes.
    #[test]
    fn formats_bytes_as_uppercase_hex() {
        assert_eq!(format_hex(&[]), "");
        assert_eq!(format_hex(&[0x00, 0x0A, 0x3E, 0xFF]), "00 0A 3E FF");
    }

    /// Comprueba la construcción condicional de `HexLogger::from_flags` con archivo temporal.
    #[test]
    fn from_flags_respects_combinations_and_writes_file() {
        assert!(HexLogger::from_flags(false, None).unwrap().is_none());
        assert!(HexLogger::from_flags(true, None).unwrap().is_some());

        let path = std::env::temp_dir().join(format!("xm6-logger-test-{}.log", now_millis()));
        let logger = HexLogger::from_flags(false, Some(&path)).unwrap().unwrap();
        let frame = Frame::ack(1);
        logger.log_note("handshake ok");
        logger.log_frame(FrameDirection::Tx, &frame.encode(), &frame);

        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("NOTE handshake ok"));
        assert!(content.contains("TX type=Ack(0x01)"));
        let _ = std::fs::remove_file(&path);
    }
}
