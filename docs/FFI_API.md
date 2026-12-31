# Contrato FFI v1 (`xm6-mobile` ↔ Android JNI / Kotlin / Swift / C)

Este documento congela la interfaz nativa **versión `1`** (`FFI_API_VERSION = 1`) expuesta por el crate [`crates/xm6-mobile`](../crates/xm6-mobile) y su cabecera C99 [`crates/xm6-mobile/include/xm6_mobile.h`](../crates/xm6-mobile/include/xm6_mobile.h).

El diseño garantiza que **Desktop (IPC v1)** y **Mobile (FFI v1)** compartan exactamente los mismos esquemas JSON (`IpcRequest`, `IpcResponse`, `IpcEventEnvelope` y `Profile`), de modo que la GUI Tauri v2 de Fase 4 consuma un único modelo de datos en los 4 sistemas operativos.

---

## 1. Modelo de Memoria y Concurrencia

- **`Xm6SessionHandle`**: puntero opaco devuelto por `xm6_session_create_mock` o `xm6_session_create_custom`. Protege internamente la sesión con un `Mutex` (thread-safe). Debe destruirse exactamente una vez con `xm6_session_destroy`.
- **Cadenas JSON (`char *`)**: toda función `xm6_*_json` asigna una cadena UTF-8 terminada en `\0` en el heap de Rust. El llamador **debe** liberarla exactamente una vez con `xm6_string_free`.
- **Punteros estáticos (`const char *`)**: `xm6_mdr_v2_uuid()` devuelve memoria estática; **nunca** debe pasarse a `xm6_string_free`.
- **Seguridad frente a `NULL`**: pasar `NULL` a `xm6_session_destroy` o `xm6_string_free` es un no-op seguro; pasar `NULL` a `xm6_session_execute_json` devuelve un JSON `IpcResponse` con código `invalid_parameter`.

---

## 2. Funciones ABI C Exportadas

| Función | Firma / Propósito | Liberación |
| --- | --- | --- |
| `xm6_ffi_version` | `uint32_t xm6_ffi_version(void)` — devuelve `1`. | N/A |
| `xm6_mdr_v2_uuid` | `const char *xm6_mdr_v2_uuid(void)` — devuelve `"956c7b26-d49a-4ba8-b03f-b17d393cb6e2"`. | No liberar |
| `xm6_session_create_mock` | `Xm6SessionHandle *xm6_session_create_mock(void)` — sesión sobre `MockTransport`. | `xm6_session_destroy` |
| `xm6_session_create_custom` | `Xm6SessionHandle *xm6_session_create_custom(Xm6TransportVTable, const char *label)` — inyecta transporte externo. | `xm6_session_destroy` |
| `xm6_session_execute_json` | `char *xm6_session_execute_json(handle, const char *request_json)` — ejecuta un `IpcRequest` v1 y devuelve `IpcResponse` JSON. | `xm6_string_free` |
| `xm6_session_poll_event_json` | `char *xm6_session_poll_event_json(handle, uint32_t timeout_ms)` — devuelve `IpcEventEnvelope` JSON o `NULL` en timeout. | `xm6_string_free` |
| `xm6_validate_profile_json` | `char *xm6_validate_profile_json(const char *profile_json)` — valida un perfil sin sesión Bluetooth. | `xm6_string_free` |
| `xm6_session_destroy` | `void xm6_session_destroy(Xm6SessionHandle *handle)` — cierra enlace y libera memoria. | N/A |
| `xm6_string_free` | `void xm6_string_free(char *ptr)` — libera cadenas devueltas por Rust. | N/A |

---

## 3. Convención de Callbacks (`Xm6TransportVTable`)

Para integrar un transporte RFCOMM propio desde C/C++/Swift:

| Callback | Retorno esperado |
| --- | --- |
| `connect(user_data)` | `0` (`XM6_TRANSPORT_OK`), `-2` (desconectado), `< 0` (error) |
| `disconnect(user_data)` | `0` (`XM6_TRANSPORT_OK`) o `< 0` |
| `is_connected(user_data)` | `1` si abierto, `0` si cerrado |
| `write_all(user_data, data, len)` | `0` éxito, `-2` desconectado, `-3` no conectado, `< 0` error |
| `read_timeout(user_data, buf, cap, timeout_ms)` | `> 0` bytes leídos, `0` timeout limpio, `-2` desconectado, `-3` no conectado, `< 0` error |
| `drop_user_data(user_data)` *(opcional)* | Invocado una vez al destruir la sesión |

---

## 4. Puente Android JNI / Kotlin (`--features jni`)

El módulo Kotlin bajo [`crates/xm6-mobile/android/`](../crates/xm6-mobile/android/) evita escribir código C manual:

1. `Xm6BluetoothBridge.kt` gestiona permisos Android 12+ (`BLUETOOTH_CONNECT`), descubrimiento de dispositivos emparejados con `SONY_MDR_V2_UUID` y lecturas con timeout sobre `BluetoothSocket` mediante un hilo lector y `LinkedBlockingQueue`.
2. `Xm6Native.kt` carga `libxm6_mobile.so` y expone `Xm6AndroidSession` (`Closeable`) que envía y recibe el mismo JSON IPC v1 (`executeJson`, `pollEventJson`).
3. En Rust, `crates/xm6-mobile/src/jni_bridge.rs` implementa `BluetoothTransport` invocando directamente los métodos de `Xm6BluetoothBridge` mediante `JavaVM` + `GlobalRef`.

### Ejemplo en Kotlin
```kotlin
Xm6AndroidSession.openBluetooth(context, "AA:BB:CC:DD:EE:FF").use { session ->
    val req = """{"version":1,"id":1,"command":{"method":"get_state"}}"""
    val respJson = session.executeJson(req)
    // Procesar IpcResponse JSON idéntico al contrato de xm6d
}
```
