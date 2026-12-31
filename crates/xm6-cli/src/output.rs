//! Formateadores de salida de la CLI `xm6` (texto legible en español y JSON estructurado).
//!
//! Todas las funciones `print_*` aceptan `json: bool`: cuando es `true`, imprimen JSON
//! bonito por `stdout` pensado para integraciones con scripts, Waybar o Polybar; cuando es
//! `false`, muestran un resumen tabular o de clave/valor fácil de leer en terminal.

use crate::error::{CliError, CliResult};
use serde::Serialize;
use xm6_core::{
    BluetoothDeviceInfo, DeviceState, DseeMode, EqCapabilities, EqState, MultipointState,
    NoiseControlMode, NoiseControlState, SpeakToChatState, SystemSettings,
    XM6_EQ_BAND_FREQUENCIES_HZ,
};

/// Serializa cualquier valor `Serialize` como JSON con sangría en `stdout`.
pub fn print_json<T: Serialize>(value: &T) -> CliResult<()> {
    println!(
        "{}",
        serde_json::to_string_pretty(value).map_err(|e| CliError::Protocol(e.to_string()))?
    );
    Ok(())
}

/// Imprime la tabla de dispositivos Bluetooth descubiertos (`xm6 scan`) o su lista JSON.
pub fn print_scan(devices: &[BluetoothDeviceInfo], json: bool) -> CliResult<()> {
    if json {
        return print_json(&devices);
    }
    if devices.is_empty() {
        println!("No se detectaron dispositivos Bluetooth emparejados.");
        return Ok(());
    }
    println!(
        "{:<24} {:<19} {:<10} {:<10}",
        "NOMBRE", "DIRECCIÓN", "CONECTADO", "PROTOCOLO"
    );
    println!("{}", "-".repeat(66));
    for d in devices {
        let proto = if d.supports_mdr_v2 {
            "MDR v2 (XM6)"
        } else if d.supports_mdr_v1 {
            "MDR v1"
        } else {
            "Otro"
        };
        println!(
            "{:<24} {:<19} {:<10} {:<10}",
            d.name,
            d.address,
            if d.connected { "Sí" } else { "No" },
            proto
        );
    }
    Ok(())
}

/// Imprime la instantánea completa de estado de los auriculares (`xm6 status` / `profile apply`).
pub fn print_status(state: &DeviceState, json: bool) -> CliResult<()> {
    if json {
        return print_json(state);
    }
    println!(
        "Dispositivo  : {}",
        state.info.model_name.as_deref().unwrap_or("Desconocido")
    );
    if let Some(ref fw) = state.info.firmware_version {
        println!("Firmware     : {fw}");
    }
    if let Some(ref pv) = state.info.protocol_version {
        println!("Protocolo    : MDR v{pv}");
    }
    if let Some(bat) = state.battery {
        println!(
            "Batería      : {}%{}",
            bat.level,
            if bat.charging { " (Cargando)" } else { "" }
        );
    }
    if let Some(nc) = state.noise_control {
        println!("Ruido        : {}", format_noise_control(&nc));
    }
    if let Some(dsee) = state.dsee {
        println!("DSEE Extreme : {dsee}");
    }
    if let Some(ref eq) = state.eq {
        println!("EQ Preset    : {}", eq.preset);
        print_eq_bands(&eq.bands_db);
    }
    if let Some(stc) = state.speak_to_chat {
        println!(
            "Speak-to-Chat: {} (sensibilidad: {}, cierre: {})",
            if stc.enabled { "Activo" } else { "Desactivado" },
            stc.sensitivity,
            stc.timeout
        );
    }
    if let Some(sys) = state.system {
        println!(
            "Sistema      : pausa al quitar={} | auto-off={} | táctil={} | sidetone={}",
            fmt_opt_bool(sys.pause_when_taken_off),
            sys.auto_power_off
                .map(|a| a.to_string())
                .unwrap_or_else(|| "N/D".into()),
            fmt_opt_bool(sys.touch_panel_enabled),
            fmt_opt_bool(sys.sidetone_enabled),
        );
    }
    if let Some(ref mp) = state.multipoint {
        println!(
            "Multipoint   : {} ({} dispositivos)",
            fmt_opt_bool(mp.enabled),
            mp.devices.len()
        );
        for d in &mp.devices {
            println!(
                "  - {} [{}] conectado={} activo={}",
                d.name,
                d.address,
                if d.connected { "sí" } else { "no" },
                if d.active_playback { "sí" } else { "no" }
            );
        }
    }
    Ok(())
}

/// Imprime el estado de control de ruido tras un cambio (`xm6 anc`).
pub fn print_noise_control(nc: &NoiseControlState, json: bool) -> CliResult<()> {
    if json {
        return print_json(nc);
    }
    println!("Control de ruido actualizado: {}", format_noise_control(nc));
    Ok(())
}

/// Imprime el estado del ecualizador de 10 bandas (y capacidades si fueron consultadas).
pub fn print_eq(eq: &EqState, cap: Option<EqCapabilities>, json: bool) -> CliResult<()> {
    if json {
        return print_json(&serde_json::json!({
            "eq": eq,
            "capabilities": cap,
            "frequencies_hz": XM6_EQ_BAND_FREQUENCIES_HZ,
        }));
    }
    println!("Preset activo: {}", eq.preset);
    print_eq_bands(&eq.bands_db);
    if let Some(c) = cap {
        println!(
            "Capacidades  : {} bandas, {} pasos ({} presets reportados)",
            c.band_count,
            c.step_count,
            c.presets.len()
        );
    }
    Ok(())
}

/// Imprime el modo actual de DSEE Extreme (`xm6 dsee`).
pub fn print_dsee(mode: DseeMode, json: bool) -> CliResult<()> {
    if json {
        return print_json(&serde_json::json!({ "dsee": mode }));
    }
    println!("DSEE Extreme: {mode}");
    Ok(())
}

/// Imprime el estado de Speak-to-Chat (`xm6 speak-to-chat`).
pub fn print_stc(stc: &SpeakToChatState, json: bool) -> CliResult<()> {
    if json {
        return print_json(stc);
    }
    println!(
        "Speak-to-Chat: {} (sensibilidad: {}, cierre: {})",
        if stc.enabled { "Activo" } else { "Desactivado" },
        stc.sensitivity,
        stc.timeout
    );
    Ok(())
}

/// Imprime los 4 ajustes de sistema (`xm6 system`).
pub fn print_system(sys: &SystemSettings, json: bool) -> CliResult<()> {
    if json {
        return print_json(sys);
    }
    println!("Pausa al quitar : {}", fmt_opt_bool(sys.pause_when_taken_off));
    println!(
        "Apagado auto    : {}",
        sys.auto_power_off
            .map(|a| a.to_string())
            .unwrap_or_else(|| "N/D".into())
    );
    println!("Panel táctil    : {}", fmt_opt_bool(sys.touch_panel_enabled));
    println!("Sidetone        : {}", fmt_opt_bool(sys.sidetone_enabled));
    Ok(())
}

/// Imprime el estado Multipoint y la tabla de dispositivos emparejados/conectados (`xm6 multipoint`).
pub fn print_multipoint(mp: &MultipointState, json: bool) -> CliResult<()> {
    if json {
        return print_json(mp);
    }
    println!("Multipoint activo: {}", fmt_opt_bool(mp.enabled));
    for d in &mp.devices {
        println!(
            "  - {:<20} {:<18} conectado={:<3} reproducción={}",
            d.name,
            d.address,
            if d.connected { "sí" } else { "no" },
            if d.active_playback { "activa" } else { "-" }
        );
    }
    Ok(())
}

/// Formatea un booleano opcional como `"sí"`, `"no"` o `"N/D"`.
fn fmt_opt_bool(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "sí",
        Some(false) => "no",
        None => "N/D",
    }
}

/// Construye una descripción legible en español del estado de control de ruido.
fn format_noise_control(nc: &NoiseControlState) -> String {
    match nc.mode {
        NoiseControlMode::Off => "Off".to_string(),
        NoiseControlMode::NoiseCancelling => "Cancelación de Ruido (ANC)".to_string(),
        NoiseControlMode::Ambient => format!(
            "Sonido Ambiente (nivel {}/20, enfoque voz: {}, auto: {}, sensibilidad: {})",
            nc.ambient_level,
            if nc.focus_on_voice { "sí" } else { "no" },
            if nc.auto_ambient { "sí" } else { "no" },
            nc.adaptive_sensitivity
        ),
    }
}

/// Imprime las bandas de EQ en una sola línea emparejadas con sus frecuencias oficiales (31 Hz .. 16 kHz).
fn print_eq_bands(bands: &[i8]) {
    if bands.is_empty() {
        return;
    }
    let formatted: Vec<String> = bands
        .iter()
        .enumerate()
        .map(|(i, &db)| {
            let hz = XM6_EQ_BAND_FREQUENCIES_HZ.get(i).copied().unwrap_or(0);
            let label = if hz >= 1000 {
                format!("{}k", hz / 1000)
            } else {
                format!("{hz}")
            };
            format!("{label}Hz:{db:+}dB")
        })
        .collect();
    println!("Bandas EQ    : {}", formatted.join(" | "));
}
