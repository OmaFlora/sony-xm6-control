/*
 * xm6_mobile.h — Contrato ABI C FFI v1 para Sony WH-1000XM6 (xm6-mobile).
 *
 * Todas las cadenas `char *` devueltas por funciones `xm6_*_json` deben liberarse
 * exactamente una vez mediante `xm6_string_free`.
 */
#ifndef XM6_MOBILE_H
#define XM6_MOBILE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define XM6_FFI_API_VERSION 1u

#define XM6_TRANSPORT_OK 0
#define XM6_TRANSPORT_ERR_IO (-1)
#define XM6_TRANSPORT_ERR_DISCONNECTED (-2)
#define XM6_TRANSPORT_ERR_NOT_CONNECTED (-3)

/** Manejador opaco de sesión thread-safe. */
typedef struct Xm6SessionHandle Xm6SessionHandle;

/**
 * Tabla de callbacks que implementa un transporte Bluetooth Classic RFCOMM externo
 * (por ejemplo, Android BluetoothSocket o un wrapper nativo personalizado).
 */
typedef struct Xm6TransportVTable {
    void *user_data;
    int (*connect)(void *user_data);
    int (*disconnect)(void *user_data);
    int (*is_connected)(void *user_data);
    int (*write_all)(void *user_data, const uint8_t *data, size_t len);
    int (*read_timeout)(void *user_data, uint8_t *buf, size_t cap, uint64_t timeout_ms);
    void (*drop_user_data)(void *user_data);
} Xm6TransportVTable;

/** Devuelve la versión congelada del contrato FFI (`1`). */
uint32_t xm6_ffi_version(void);

/** Devuelve puntero estático (NO liberar) al UUID de servicio Sony MDR v2. */
const char *xm6_mdr_v2_uuid(void);

/** Crea una sesión conectada al simulador en memoria WH-1000XM6. */
Xm6SessionHandle *xm6_session_create_mock(void);

/** Crea una sesión sobre una vtable RFCOMM personalizada. Devuelve NULL si faltan callbacks. */
Xm6SessionHandle *xm6_session_create_custom(Xm6TransportVTable vtable, const char *target_label);

/** Destruye una sesión y libera sus recursos (NULL es seguro). */
void xm6_session_destroy(Xm6SessionHandle *handle);

/** Ejecuta un comando IPC v1 en JSON y devuelve un JSON IpcResponse (liberar con xm6_string_free). */
char *xm6_session_execute_json(Xm6SessionHandle *handle, const char *request_json);

/** Espera hasta timeout_ms por un evento asíncrono; devuelve JSON IpcEventEnvelope o NULL. */
char *xm6_session_poll_event_json(Xm6SessionHandle *handle, uint32_t timeout_ms);

/** Valida un JSON de perfil sin sesión Bluetooth; devuelve JSON IpcResponse. */
char *xm6_validate_profile_json(const char *profile_json);

/** Libera una cadena devuelta por funciones xm6_*_json (NULL es seguro). */
void xm6_string_free(char *ptr);

#ifdef __cplusplus
}
#endif

#endif /* XM6_MOBILE_H */
