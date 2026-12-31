//! Icono y menú nativo en la bandeja del sistema (*System Tray*) para escritorio (Linux/Windows/macOS).
//!
//! Muestra batería rápida, permite conmutar ANC / Sonido Ambiente / Off con un clic y sincroniza
//! la ventana principal emitiendo el evento `xm6-state-updated`.

use crate::SharedBackend;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};
use xm6_core::{AdaptiveSensitivity, NoiseControlMode, NoiseControlState};

/// Configura el icono de bandeja del sistema y su menú contextual en escritorios compatibles.
pub fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let battery_text = app
        .try_state::<SharedBackend>()
        .and_then(|s| s.lock().ok().and_then(|b| b.cached_state().battery))
        .map(|b| {
            format!(
                "WH-1000XM6 · Batería {}%{}",
                b.level,
                if b.charging { " (Cargando)" } else { "" }
            )
        })
        .unwrap_or_else(|| "WH-1000XM6 Control".to_string());

    let title_item = MenuItem::with_id(app, "info", battery_text, false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let anc_item = MenuItem::with_id(app, "mode_anc", "ANC (Cancelación de Ruido)", true, None::<&str>)?;
    let amb_item = MenuItem::with_id(app, "mode_ambient", "Sonido Ambiente", true, None::<&str>)?;
    let off_item = MenuItem::with_id(app, "mode_off", "Control de Ruido Off", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let show_item = MenuItem::with_id(app, "show", "Abrir panel", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &title_item,
            &sep1,
            &anc_item,
            &amb_item,
            &off_item,
            &sep2,
            &show_item,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("xm6-tray")
        .menu(&menu)
        .tooltip("Sony WH-1000XM6 Control")
        .on_menu_event(|app_handle, event| match event.id.as_ref() {
            "mode_anc" => apply_quick_mode(app_handle, NoiseControlMode::NoiseCancelling),
            "mode_ambient" => apply_quick_mode(app_handle, NoiseControlMode::Ambient),
            "mode_off" => apply_quick_mode(app_handle, NoiseControlMode::Off),
            "show" => {
                if let Some(win) = app_handle.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            "quit" => app_handle.exit(0),
            _ => {}
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let _ = builder.build(app)?;
    Ok(())
}

/// Ejecuta un cambio rápido de control de ruido en un hilo de fondo y notifica a la ventana principal.
fn apply_quick_mode(app: &AppHandle, mode: NoiseControlMode) {
    let Some(state_handle) = app.try_state::<SharedBackend>() else {
        return;
    };
    let backend_arc = Arc::clone(state_handle.inner());
    let app_clone = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let next_state = {
            let Ok(mut backend) = backend_arc.lock() else {
                return;
            };
            let prev = backend.cached_state().noise_control;
            let desired = match mode {
                NoiseControlMode::Ambient => {
                    let prev_nc = prev.unwrap_or_default();
                    let level = if (1..=20).contains(&prev_nc.ambient_level) {
                        prev_nc.ambient_level
                    } else {
                        14
                    };
                    NoiseControlState {
                        mode: NoiseControlMode::Ambient,
                        ambient_level: level,
                        focus_on_voice: prev_nc.focus_on_voice,
                        auto_ambient: prev_nc.auto_ambient,
                        adaptive_sensitivity: prev_nc.adaptive_sensitivity,
                    }
                }
                other => NoiseControlState {
                    mode: other,
                    ambient_level: 0,
                    focus_on_voice: false,
                    auto_ambient: false,
                    adaptive_sensitivity: AdaptiveSensitivity::Standard,
                },
            };
            if backend.set_noise_control(desired).is_ok() {
                Some(backend.cached_state().clone())
            } else {
                None
            }
        };
        if let Some(st) = next_state {
            let _ = app_clone.emit("xm6-state-updated", st);
        }
    });
}
