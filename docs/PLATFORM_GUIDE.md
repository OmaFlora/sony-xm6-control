# Guía Multiplataforma: Linux, Windows, macOS y Android

Este documento resume los requisitos de compilación, permisos del sistema operativo y transporte nativo para cada plataforma soportada por `sony-xm6-control`.

---

## Matriz de Backends

| Plataforma | Transporte Bluetooth RFCOMM | Transporte IPC `xm6d` | Requisitos de compilación |
| --- | --- | --- | --- |
| **Linux** | BlueZ D-Bus (`zbus`) + `AF_BLUETOOTH`/`BTPROTO_RFCOMM` (`libc`) | Unix Domain Socket (`0600`) | Solo Rust estable (sin `libdbus-dev` ni `libbluetooth-dev`) |
| **Windows** | Win32 Bluetooth API + Winsock `AF_BTH` (`windows-sys`) | Named Pipe (`\\.\pipe\xm6d`) | Rust MSVC o GNU (`windows-latest`) |
| **macOS** | Apple `IOBluetooth` (`native/macos_rfcomm.m` vía `cc`) | Unix Domain Socket (`0600`) | Xcode Command Line Tools (`IOBluetooth.framework`) |
| **Android** | Kotlin `BluetoothSocket` (`Xm6BluetoothBridge.kt`) + JNI (`xm6-mobile`) | En memoria (FFI/JNI JSON v1) | Android NDK + targets `aarch64-linux-android` / `armv7-linux-androideabi` |

---

## 1. Linux
- **Permisos**: no requiere `root`; el usuario debe tener acceso al servicio `bluetoothd` por D-Bus del sistema (habitual en escritorios modernos).
- **Resolución de canal**: intenta `sdptool browse <MAC>` si `bluez-utils` está instalado; en caso contrario usa el canal `9` por defecto del WH-1000XM6.
- **Señales**: `xm6d` captura `SIGINT` y `SIGTERM` para cerrar el enlace RFCOMM y eliminar automáticamente `$XDG_RUNTIME_DIR/xm6d.sock`.

## 2. Windows
- **Bluetooth**: empareja y conecta tus WH-1000XM6 desde *Configuración → Bluetooth y dispositivos*. `WindowsRfcommTransport` usa `SOCKADDR_BTH` con el `GUID` de Sony MDR v2 y `port = BT_PORT_ANY (0)` para resolución SDP automática (o canal explícito si pasas `--channel`).
- **Daemon `xm6d`**: escucha por defecto en `\\.\pipe\xm6d` (configurable con `--socket \\.\pipe\mi-pipe`) y captura `Ctrl+C` vía `SetConsoleCtrlHandler`.
- **Compilación**:
  ```powershell
  cargo build --release
  .\target\release\xm6d.exe --mock
  .\target\release\xm6.exe --daemon status
  ```

## 3. macOS
- **Permisos**: a partir de macOS Monterey/Sonoma, la terminal o app Tauri debe contar con el permiso de privacidad *Bluetooth* (`NSBluetoothAlwaysUsageDescription` en bundles `.app`).
- **Compilación**: `crates/xm6-transport/build.rs` compila automáticamente `native/macos_rfcomm.m` con ARC y enlaza `Foundation` e `IOBluetooth`.
  ```bash
  cargo build --release
  ./target/release/xm6 scan
  ```

## 4. Android
- **Permisos** (incluidos en `crates/xm6-mobile/android/AndroidManifest.xml`):
  - Android 12+ (API 31+): `BLUETOOTH_CONNECT` (y `BLUETOOTH_SCAN` con `neverForLocation`), solicitados en tiempo de ejecución antes de llamar a `Xm6BluetoothBridge.connect()`.
  - Android 11 y anteriores (API <= 30): `BLUETOOTH` y `BLUETOOTH_ADMIN`.
- **Compilación cruzada de la librería nativa**:
  ```bash
  rustup target add aarch64-linux-android armv7-linux-androideabi
  cargo build -p xm6-mobile --features jni --release --target aarch64-linux-android
  ```
  El artefacto resultante `target/aarch64-linux-android/release/libxm6_mobile.so` se copia a `jniLibs/arm64-v8a/` junto con los archivos Kotlin de `crates/xm6-mobile/android/src/main/kotlin/`.

---

## Códigos de Salida de la CLI `xm6`

Útiles para scripts, Waybar, Polybar o automatizaciones:

| Código | Significado |
| --- | --- |
| `0` | Operación completada con éxito |
| `1` | Error genérico de protocolo, JSON o E/S |
| `2` | Parámetro inválido o perfil JSON rechazado |
| `3` | Auriculares no encontrados o enlace Bluetooth desconectado |
| `4` | Daemon `xm6d` no disponible en el endpoint IPC |
| `5` | Timeout esperando respuesta del auricular o del daemon |
| `6` | Comando rechazado por el dispositivo o por la guardia de seguridad |
