# Contrato IPC v1 (`xm6d` ↔ Clientes CLI / GUI / Móvil)

Este documento congela el contrato de comunicación local **versión `1`** (`IPC_PROTOCOL_VERSION = 1`) definido en [`crates/xm6-core/src/ipc.rs`](../crates/xm6-core/src/ipc.rs).

Su propósito es permitir que múltiples clientes simultáneos (CLI, widgets Waybar/Polybar, GUI Tauri v2 en escritorio) compartan una **única conexión RFCOMM** con los Sony WH-1000XM6 sin colisiones.

---

## 1. Transporte y Codificación

- **Formato**: **NDJSON** (un objeto JSON serializado por línea, terminado en `\n`).
- **Linux / macOS**: Unix Domain Socket (`0600`) en `$XDG_RUNTIME_DIR/xm6d.sock` (fallback `/tmp/xm6d-<uid>.sock`).
- **Windows**: Named Pipe `\\.\pipe\xm6d` con el mismo formato NDJSON (`crates/xm6-daemon/src/ipc_windows.rs`).
- **Android / FFI**: Los mismos tipos Rust (`IpcRequest`, `IpcResponse`, `IpcEventEnvelope`) expuestos en memoria por [`crates/xm6-mobile`](../crates/xm6-mobile) (ver [`docs/FFI_API.md`](FFI_API.md)).

---

## 2. Estructura de Petición (`IpcRequest`)

```json
{
  "version": 1,
  "id": 1,
  "command": {
    "method": "set_noise_control",
    "params": {
      "mode": "ambient",
      "ambient_level": 14,
      "focus_on_voice": true,
      "auto_ambient": false,
      "adaptive_sensitivity": "standard"
    }
  }
}
```

### Métodos soportados (`command.method`)

| Método | Parámetros (`params`) | Respuesta (`data.kind`) |
| --- | --- | --- |
| `ping` | *(omitido)* | `pong` |
| `daemon_info` | *(omitido)* | `daemon_info` |
| `get_state` | *(omitido)* | `state` (caché en vivo) |
| `refresh_state` | *(omitido)* | `state` (consulta fresca RFCOMM) |
| `set_noise_control` | `NoiseControlState` | `noise_control` |
| `set_eq_preset` | `EqPreset` | `eq` |
| `set_eq_bands` | `{ "preset": ..., "bands_db": [10 x i8] }` | `eq` |
| `set_dsee` | `"off" \| "auto"` | `dsee` |
| `set_speak_to_chat` | `SpeakToChatState` | `speak_to_chat` |
| `set_pause_when_taken_off` | `bool` | `system` |
| `set_auto_power_off` | `AutoPowerOffTimeout` | `system` |
| `set_touch_panel` | `bool` | `system` |
| `set_sidetone` | `bool` | `system` |
| `set_multipoint_enabled` | `bool` | `multipoint` |
| `switch_multipoint_device` | `{ "address": "AA:BB:CC:DD:EE:FF" }` | `multipoint` |
| `disconnect_multipoint_device` | `{ "address": "AA:BB:CC:DD:EE:FF" }` | `multipoint` |
| `apply_profile` | `Profile` (`schema_version: 1`) | `state` |
| `subscribe_events` | *(omitido)* | `subscribed`, seguido de stream `IpcEventEnvelope` |
| `shutdown` | *(omitido)* | `shutting_down` |

---

## 3. Estructura de Respuesta (`IpcResponse`)

### Éxito
```json
{
  "version": 1,
  "id": 1,
  "status": "ok",
  "data": {
    "kind": "dsee",
    "value": "auto"
  }
}
```

### Error
```json
{
  "version": 1,
  "id": 2,
  "status": "err",
  "error": {
    "code": "not_connected",
    "message": "headset is currently disconnected; daemon is retrying in background"
  }
}
```

Códigos de error estandarizados: `invalid_json`, `unsupported_version`, `invalid_parameter`, `device_rejected`, `not_connected`, `timeout`, `protocol_error`, `daemon_stopped`.

---

## 4. Stream de Eventos (`IpcEventEnvelope`)

Tras responder `{"status":"ok","data":{"kind":"subscribed"}}`, el socket entra en modo push y emite una línea JSON por cada notificación del auricular o cambio de conexión:

```json
{"version":1,"event":{"event":"battery","data":{"level":82,"charging":false}}}
{"version":1,"event":{"event":"connection_state_changed","data":{"connected":true,"reason":null}}}
```
