//! Punto de entrada binario de escritorio para `Sony WH-1000XM6 Control` (Tauri v2).
//!
//! En Windows oculta la consola en compilaciones release mediante `windows_subsystem = "windows"`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Inicia la aplicación Tauri v2 delegando en [`xm6_app_lib::run`].
fn main() {
    xm6_app_lib::run();
}
