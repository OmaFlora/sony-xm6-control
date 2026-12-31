package dev.sonyxm6.control

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothSocket
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat
import java.io.IOException
import java.util.UUID
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Metadatos de un auricular emparejado descubierto en Android.
 */
data class AndroidBluetoothDeviceInfo(
    val name: String,
    val address: String,
    val supportsMdrV2: Boolean,
)

/**
 * Puente Bluetooth Classic RFCOMM para Android (`BluetoothSocket`) consumido desde Rust vía JNI.
 *
 * Implementa:
 * - Verificación de permisos modernos (`BLUETOOTH_CONNECT` en Android 12+ / API 31+).
 * - Descubrimiento de dispositivos emparejados filtrando por `SONY_MDR_V2_UUID`.
 * - Lecturas no bloqueantes con timeout mediante un hilo lector dedicado y [LinkedBlockingQueue],
 *   ya que [BluetoothSocket.getInputStream] en Android no soporta `SO_RCVTIMEO`.
 */
class Xm6BluetoothBridge(
    private val context: Context,
    private val macAddress: String,
) {
    companion object {
        /** UUID oficial del servicio Sony MDR v2 sobre RFCOMM. */
        val SONY_MDR_V2_UUID: UUID = UUID.fromString("956c7b26-d49a-4ba8-b03f-b17d393cb6e2")

        /** Comprueba si la app dispone del permiso requerido para conectar por Bluetooth Classic. */
        fun hasConnectPermission(context: Context): Boolean {
            return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                ContextCompat.checkSelfPermission(
                    context,
                    Manifest.permission.BLUETOOTH_CONNECT
                ) == PackageManager.PERMISSION_GRANTED
            } else {
                ContextCompat.checkSelfPermission(
                    context,
                    Manifest.permission.BLUETOOTH
                ) == PackageManager.PERMISSION_GRANTED
            }
        }

        /** Lista dispositivos emparejados en Android detectando compatibilidad Sony MDR v2. */
        @SuppressLint("MissingPermission")
        fun discoverPairedDevices(context: Context): List<AndroidBluetoothDeviceInfo> {
            if (!hasConnectPermission(context)) {
                return emptyList()
            }
            val manager = context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
            val adapter: BluetoothAdapter = manager?.adapter ?: return emptyList()
            return adapter.bondedDevices.orEmpty().map { dev ->
                val supportsV2 = dev.uuids?.any { it.uuid == SONY_MDR_V2_UUID } == true
                AndroidBluetoothDeviceInfo(
                    name = dev.name ?: dev.address,
                    address = dev.address,
                    supportsMdrV2 = supportsV2,
                )
            }.sortedByDescending { it.supportsMdrV2 }
        }
    }

    @Volatile
    private var socket: BluetoothSocket? = null
    private val connected = AtomicBoolean(false)
    private val rxQueue = LinkedBlockingQueue<ByteArray>()
    private var readerThread: Thread? = null

    /**
     * Invocado desde Rust (`JniBluetoothTransport::connect`).
     * Devuelve `0` en éxito o código negativo en error de permisos/conexión.
     */
    @SuppressLint("MissingPermission")
    fun connect(): Int {
        if (connected.get()) return 0
        if (!hasConnectPermission(context)) return -1

        val manager = context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
        val adapter = manager?.adapter ?: return -1
        val device: BluetoothDevice = try {
            adapter.getRemoteDevice(macAddress)
        } catch (_: IllegalArgumentException) {
            return -1
        }

        return try {
            val rfcomm = device.createRfcommSocketToServiceRecord(SONY_MDR_V2_UUID)
            rfcomm.connect()
            socket = rfcomm
            rxQueue.clear()
            connected.set(true)
            startReaderLoop(rfcomm)
            0
        } catch (_: IOException) {
            disconnect()
            -1
        }
    }

    /** Invocado desde Rust (`JniBluetoothTransport::disconnect`). */
    fun disconnect(): Int {
        connected.set(false)
        readerThread?.interrupt()
        readerThread = null
        try {
            socket?.close()
        } catch (_: IOException) {
            // Ignorado al cerrar el socket
        } finally {
            socket = null
            rxQueue.clear()
        }
        return 0
    }

    /** Invocado desde Rust (`JniBluetoothTransport::is_connected`). */
    fun isConnected(): Boolean = connected.get() && (socket?.isConnected == true)

    /**
     * Invocado desde Rust (`JniBluetoothTransport::write_all`).
     * Devuelve `0` en éxito, `-3` si no está conectado, `-2` si el enlace cayó.
     */
    fun writeAll(data: ByteArray): Int {
        val s = socket ?: return -3
        if (!connected.get()) return -3
        return try {
            s.outputStream.write(data)
            s.outputStream.flush()
            0
        } catch (_: IOException) {
            disconnect()
            -2
        }
    }

    /**
     * Invocado desde Rust (`JniBluetoothTransport::read_timeout`).
     * Devuelve el siguiente bloque de bytes disponible o `null` si expira `timeoutMs`.
     */
    fun readTimeout(maxLen: Int, timeoutMs: Long): ByteArray? {
        if (!connected.get() && rxQueue.isEmpty()) return null
        return try {
            val chunk = rxQueue.poll(timeoutMs.coerceAtLeast(1L), TimeUnit.MILLISECONDS)
                ?: return null
            if (chunk.size <= maxLen) chunk else chunk.copyOf(maxLen)
        } catch (_: InterruptedException) {
            null
        }
    }

    /** Hilo lector en segundo plano que alimenta `rxQueue` sin bloquear `readTimeout`. */
    private fun startReaderLoop(rfcomm: BluetoothSocket) {
        val t = Thread({
            val buf = ByteArray(512)
            val input = rfcomm.inputStream
            while (connected.get()) {
                try {
                    val n = input.read(buf)
                    if (n <= 0) {
                        connected.set(false)
                        break
                    }
                    rxQueue.offer(buf.copyOf(n))
                } catch (_: IOException) {
                    connected.set(false)
                    break
                }
            }
        }, "xm6-android-rfcomm-rx")
        t.isDaemon = true
        t.start()
        readerThread = t
    }
}
