# Sony WH-1000XM6 Control (`sony-xm6-control`)

Herramienta modular y multiplataforma escrita en **Rust** para controlar los auriculares **Sony WH-1000XM6** mediante el protocolo propietario **Sony MDR v2** sobre Bluetooth Classic RFCOMM (Tabla 1 `0x0C` y Tabla 2 `0x0E`).

Prioriza **funcionalidad sólida en Linux primero** (CLI + daemon local `xm6d`), con núcleo 100% portable preparado para exportar a **Windows, macOS y Android** y construir posteriormente una interfaz gráfica dedicada en **Tauri v2**.

## Estado Actual: Fase 4 Completada (GUI Tauri v2 Desktop + Android y Empaquetado)

### Binarios y aplicación GUI
```bash
# CLI + Daemon + librería FFI Android
cargo build --workspace --release

# Frontend GUI (Material Design 3 × Sony Hi-Fi) + Backend Tauri v2
cd app && npm install && npm run build
cargo build --manifest-path app/src-tauri/Cargo.toml --release
```
- `target/release/xm6`: Cliente CLI multiplataforma con códigos de salida diferenciados (`0..=6`) y modo directo RFCOMM o daemon `--daemon`.
- `target/release/xm6d`: Daemon local compartido con conexión RFCOMM única, reconexión automática con *backoff* exponencial, cierre limpio por `SIGINT`/`SIGTERM`/`Ctrl+C` e [IPC v1](docs/IPC_API.md) (Unix Socket `0600` en Linux/macOS y Named Pipe `\\.\pipe\xm6d` en Windows).
- `app/src-tauri/target/release/xm6-app`: Interfaz gráfica dedicada **Tauri v2** (Desktop + Android responsive, *System Tray*, diseño híbrido **Material Design 3 × Sony Hi-Fi** con color dinámico y tema Oscuro/Claro/Sistema).
- `crates/xm6-mobile`: Librería nativa (`libxm6_mobile.{so,dylib,dll}`) con contrato [FFI v1](docs/FFI_API.md), cabecera C99 (`include/xm6_mobile.h`) y puente Android Kotlin/JNI (`android/`).

Ver también la [Guía Multiplataforma](docs/PLATFORM_GUIDE.md) y la [Guía de Empaquetado](packaging/README.md) (`.desktop`, `systemd --user`, `.deb`/`.rpm`/`.AppImage`, `.msi`, `.dmg` y `.apk`/`.aab`).

### Uso rápido con el Daemon compartido (`xm6d`) en modo Simulador
```bash
# Terminal 1: arrancar daemon compartido en modo simulador
./target/release/xm6d --mock --socket /tmp/xm6d-demo.sock

# Terminal 2: múltiples comandos concurrentes sin colisión RFCOMM
./target/release/xm6 --socket /tmp/xm6d-demo.sock daemon info
./target/release/xm6 --socket /tmp/xm6d-demo.sock status
./target/release/xm6 --socket /tmp/xm6d-demo.sock speak-to-chat set --enable --sensitivity high --timeout short
./target/release/xm6 --socket /tmp/xm6d-demo.sock system auto-off 30m
./target/release/xm6 --socket /tmp/xm6d-demo.sock system sidetone on
./target/release/xm6 --socket /tmp/xm6d-demo.sock multipoint status
./target/release/xm6 --socket /tmp/xm6d-demo.sock multipoint switch AA:BB:CC:DD:EE:FF

# Perfiles JSON exportables/importables
./target/release/xm6 --socket /tmp/xm6d-demo.sock profile save oficina --description "ANC + Speak-to-Chat"
./target/release/xm6 --socket /tmp/xm6d-demo.sock profile export oficina /tmp/oficina.json
./target/release/xm6 --socket /tmp/xm6d-demo.sock profile apply oficina

# Apagar el daemon limpiamente
./target/release/xm6 --socket /tmp/xm6d-demo.sock daemon shutdown
```

### Uso con tus Sony WH-1000XM6 reales en Linux
1. Empareja y conecta tus WH-1000XM6 desde la configuración Bluetooth de Linux (o `bluetoothctl`).
2. Verifica detección del servicio MDR v2 (`956c7b26-d49a-4ba8-b03f-b17d393cb6e2`):
   ```bash
   ./target/release/xm6 scan
   ```
3. Arranca `xm6d` (mantendrá una sola conexión RFCOMM y reconectará automáticamente si los auriculares entran en reposo):
   ```bash
   ./target/release/xm6d --debug-protocol --log-file xm6_protocol.log
   ```
4. Controla los auriculares desde cualquier terminal, atajo de teclado o barra (Waybar/Polybar):
   ```bash
   ./target/release/xm6 --daemon status --json
   ./target/release/xm6 --daemon anc ambient --level 14 --voice-focus
   ```

## Seguridad del Protocolo
`xm6-core` incluye una compuerta de seguridad en tiempo de ejecución (`assert_safe_payload`) que bloquea cualquier opcode potencialmente destructivo (restablecimiento de fábrica `0xF8 0x09`, reinicios/boot-mode `0x96`/`0x98`/`0xB8`).

## Pruebas y Documentación
```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items
```

### Estructura del workspace
- `crates/xm6-core`: protocolo Sony MDR v2 independiente del SO (`frame`, `commands`, `types`, `client`, `transport`, `logger`, `profile`, `ipc`, `error`).
- `crates/xm6-transport`: backends nativos Linux (BlueZ D-Bus + RFCOMM), Windows (Winsock `AF_BTH` + Win32 Bluetooth API), macOS (`IOBluetooth` vía `native/macos_rfcomm.m`), helpers `addr` y simulador `MockTransport`.
- `crates/xm6-daemon`: binario `xm6d` con hilo worker único, reconexión con backoff exponencial, señales `SIGINT`/`SIGTERM`/`Ctrl+C` e IPC v1 multiplataforma (Unix Socket `0600` + Windows Named Pipe).
- `crates/xm6-cli`: binario `xm6` con backends directo/daemon unificados, `CliError` con códigos de salida diferenciados, perfiles JSON y salida en texto o `--json`.
- `crates/xm6-mobile`: librería FFI v1 (`cdylib`/`staticlib`), cabecera C99 (`include/xm6_mobile.h`), puente JNI y módulo Kotlin Android (`android/`).

