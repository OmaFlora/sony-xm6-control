package dev.sonyxm6.control

import android.content.Context
import java.io.Closeable

/**
 * Bindings JNI 1:1 con `crates/xm6-mobile/src/jni_bridge.rs` (`libxm6_mobile.so`).
 */
object Xm6Native {
    init {
        System.loadLibrary("xm6_mobile")
    }

    /** Devuelve la versión congelada del contrato FFI/JNI (`1`). */
    external fun nativeFfiVersion(): Int

    /** Crea una sesión conectada al simulador en memoria WH-1000XM6. */
    external fun nativeCreateMockSession(): Long

    /** Crea una sesión nativa vinculada a un [Xm6BluetoothBridge]. */
    external fun nativeCreateAndroidSession(bridge: Xm6BluetoothBridge, targetLabel: String): Long

    /** Ejecuta una petición JSON IPC v1 (`IpcRequest`) y devuelve `IpcResponse` en JSON. */
    external fun nativeExecuteJson(handlePtr: Long, requestJson: String): String

    /** Sondea un evento asíncrono del auricular durante `timeoutMs` ms; devuelve `null` si no hay eventos. */
    external fun nativePollEventJson(handlePtr: Long, timeoutMs: Int): String?

    /** Libera la sesión nativa y el puente RFCOMM asociado. */
    external fun nativeDestroySession(handlePtr: Long)
}

/**
 * Fachada Kotlin segura con ciclo de vida [Closeable] sobre una sesión nativa de `xm6-mobile`.
 */
class Xm6AndroidSession private constructor(private var handlePtr: Long) : Closeable {
    companion object {
        /** Abre una sesión contra el simulador interno sin requerir hardware Bluetooth. */
        fun openMock(): Xm6AndroidSession =
            Xm6AndroidSession(Xm6Native.nativeCreateMockSession())

        /** Abre una sesión nativa contra unos Sony WH-1000XM6 emparejados por dirección MAC. */
        fun openBluetooth(context: Context, macAddress: String): Xm6AndroidSession {
            val bridge = Xm6BluetoothBridge(context.applicationContext, macAddress)
            val ptr = Xm6Native.nativeCreateAndroidSession(bridge, macAddress)
            check(ptr != 0L) { "No se pudo inicializar la sesión JNI de xm6-mobile" }
            return Xm6AndroidSession(ptr)
        }
    }

    /** Envía una petición JSON `IpcRequest` v1 y devuelve la respuesta JSON `IpcResponse`. */
    fun executeJson(requestJson: String): String {
        check(handlePtr != 0L) { "La sesión xm6-mobile ya fue cerrada" }
        return Xm6Native.nativeExecuteJson(handlePtr, requestJson)
    }

    /** Espera hasta `timeoutMs` ms por una notificación espontánea (`IpcEventEnvelope` JSON). */
    fun pollEventJson(timeoutMs: Int = 100): String? {
        if (handlePtr == 0L) return null
        return Xm6Native.nativePollEventJson(handlePtr, timeoutMs)
    }

    override fun close() {
        if (handlePtr != 0L) {
            Xm6Native.nativeDestroySession(handlePtr)
            handlePtr = 0L
        }
    }
}
