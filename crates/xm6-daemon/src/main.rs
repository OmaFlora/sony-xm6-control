//! Punto de entrada del binario daemon `xm6d`.
//!
//! Analiza los argumentos CLI con `clap`, inicializa el transporte RFCOMM (nativo o simulador
//! `--mock`), instala el manejador de señales (`SIGINT`/`SIGTERM`/`Ctrl+C`), arranca
//! [`DaemonService`] junto al [`IpcServer`] multiplataforma y bloquea hasta el apagado limpio.

use clap::Parser;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use xm6_core::{HexLogger, Xm6Client};
use xm6_daemon::{
    default_ipc_endpoint, install_shutdown_signal_handler, DaemonConfig, DaemonService, IpcServer,
};
use xm6_transport::{
    find_default_xm6_address, open_native_transport, DynamicTransport, MockTransport,
};

/// Argumentos de línea de comandos aceptados por el binario `xm6d`.
#[derive(Parser, Debug)]
#[command(
    name = "xm6d",
    version,
    about = "Daemon local compartido para Sony WH-1000XM6 (conexión RFCOMM única + IPC v1)"
)]
struct DaemonCli {
    /// Dirección MAC Bluetooth de los auriculares (opcional: auto-detecta Sony MDR v2).
    #[arg(short, long)]
    address: Option<String>,

    /// Canal RFCOMM explícito (por defecto SDP o canal 9).
    #[arg(short, long)]
    channel: Option<u8>,

    /// Ejecutar contra el simulador virtual WH-1000XM6 (sin hardware Bluetooth).
    #[arg(long)]
    mock: bool,

    /// Endpoint IPC (socket Unix en Linux/macOS o Named Pipe en Windows).
    #[arg(short, long)]
    socket: Option<String>,

    /// Registrar tramas hexadecimales MDR v2 en stderr.
    #[arg(long)]
    debug_protocol: bool,

    /// Guardar registro hexadecimal MDR v2 en archivo.
    #[arg(long)]
    log_file: Option<PathBuf>,

    /// Backoff inicial de reconexión en milisegundos.
    #[arg(long, default_value_t = 500)]
    backoff_ms: u64,

    /// Backoff máximo de reconexión en milisegundos.
    #[arg(long, default_value_t = 5000)]
    max_backoff_ms: u64,
}

/// Función principal del proceso `xm6d`; traduce errores de [`run`] en código de salida estándar.
fn main() -> ExitCode {
    let args = DaemonCli::parse();
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Error en xm6d: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Configura transporte, logger, servicio worker, señales del SO y servidor IPC, esperando el apagado.
fn run(args: DaemonCli) -> Result<(), String> {
    let endpoint = args.socket.unwrap_or_else(default_ipc_endpoint);
    let logger = HexLogger::from_flags(args.debug_protocol, args.log_file.as_deref())
        .map_err(|e| format!("no se pudo configurar logger de protocolo: {e}"))?;

    let (transport, target_label) = if args.mock {
        (
            DynamicTransport(Box::new(MockTransport::default())),
            "WH-1000XM6 (Simulated)".to_string(),
        )
    } else {
        let address = match args.address {
            Some(addr) => addr,
            None => find_default_xm6_address().map_err(|e| e.to_string())?,
        };
        let t = open_native_transport(&address, args.channel).map_err(|e| e.to_string())?;
        (DynamicTransport(t), address)
    };

    let mut client = Xm6Client::new(transport);
    if let Some(l) = logger {
        client = client.with_logger(l);
    }

    let config = DaemonConfig {
        target_label: target_label.clone(),
        initial_backoff: Duration::from_millis(args.backoff_ms),
        max_backoff: Duration::from_millis(args.max_backoff_ms),
        poll_interval: Duration::from_millis(25),
    };

    let service = DaemonService::start(client, config);
    install_shutdown_signal_handler(service.handle());

    let server = IpcServer::bind(&endpoint, service.handle())
        .map_err(|e| format!("no se pudo abrir endpoint IPC {endpoint}: {e}"))?;

    eprintln!(
        "xm6d iniciado | objetivo: {} | endpoint IPC v1: {}",
        target_label,
        server.endpoint()
    );

    server.wait_until_shutdown();
    server.stop();
    service.stop();
    eprintln!("xm6d detenido limpiamente.");
    Ok(())
}
