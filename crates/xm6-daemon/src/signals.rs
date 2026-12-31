//! Manejo multiplataforma de señales de terminación (`SIGINT`/`SIGTERM` y `Ctrl+C`) para `xm6d`.
//!
//! Permite que el daemon se detenga limpiamente al pulsar `Ctrl+C` o recibir `SIGTERM` desde
//! `systemd`, desconectando el enlace RFCOMM y eliminando el archivo de socket Unix sin dejar
//! recursos huérfanos.

use crate::service::DaemonHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// Bandera atómica global activada por el manejador asíncrono-seguro del sistema operativo.
static TERMINATE_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Instala manejadores de terminación del SO y arranca un hilo ligero que propaga la señal a `handle`.
///
/// - En **Unix (Linux/macOS)**: captura `SIGINT` y `SIGTERM` mediante `libc::signal`.
/// - En **Windows**: registra un callback de consola mediante `SetConsoleCtrlHandler`.
pub fn install_shutdown_signal_handler(handle: DaemonHandle) {
    TERMINATE_REQUESTED.store(false, Ordering::SeqCst);

    #[cfg(unix)]
    install_unix_handlers();

    #[cfg(windows)]
    install_windows_handler();

    thread::spawn(move || {
        while !handle.is_shutting_down() {
            if TERMINATE_REQUESTED.load(Ordering::SeqCst) {
                handle.request_shutdown();
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    });
}

/// Registra los manejadores POSIX de `SIGINT` y `SIGTERM` (solo fija una bandera atómica).
#[cfg(unix)]
fn install_unix_handlers() {
    /// Callback asíncrono-seguro invocado por el kernel al recibir `SIGINT` o `SIGTERM`.
    extern "C" fn on_signal(_sig: libc::c_int) {
        TERMINATE_REQUESTED.store(true, Ordering::SeqCst);
    }

    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
    }
}

/// Registra el manejador de eventos de consola de Windows (`Ctrl+C`, `Ctrl+Break`, cierre).
#[cfg(windows)]
fn install_windows_handler() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

    /// Callback de consola Win32 que activa `TERMINATE_REQUESTED` ante `Ctrl+C` o cierre.
    unsafe extern "system" fn on_ctrl(_ctrl_type: u32) -> i32 {
        TERMINATE_REQUESTED.store(true, Ordering::SeqCst);
        1
    }

    unsafe {
        SetConsoleCtrlHandler(Some(on_ctrl), 1);
    }
}
