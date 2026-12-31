package dev.sonyxm6.control

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothManager
import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/**
 * Helper Kotlin registrado en Rust (`app/src-tauri/src/android_bt.rs`) al arrancar `MainActivity`.
 * Expone el descubrimiento de dispositivos Bluetooth emparejados y la creación de sockets RFCOMM
 * hacia Sony WH-1000XM6 sin requerir configuración adicional del usuario.
 */
class Xm6AndroidPlugin(private val appContext: Context) {
    companion object {
        init {
            System.loadLibrary("xm6_app_lib")
        }

        @JvmStatic
        private external fun nativeRegister(helper: Xm6AndroidPlugin, filesDir: String)

        fun register(context: Context) {
            val appCtx = context.applicationContext
            val plugin = Xm6AndroidPlugin(appCtx)
            nativeRegister(plugin, appCtx.filesDir.absolutePath)
        }
    }

    /** Crea una instancia de puente RFCOMM para la dirección MAC solicitada por Rust. */
    fun createBridge(macAddress: String): Xm6BluetoothBridge {
        return Xm6BluetoothBridge(appContext, macAddress)
    }

    /**
     * Lista dispositivos Bluetooth Classic emparejados en formato JSON compatible con
     * `xm6_core::BluetoothDeviceInfo`, detectando soporte Sony MDR v2 y estado conectado.
     */
    @SuppressLint("MissingPermission")
    fun discoverPairedDevicesJson(): String {
        if (!Xm6BluetoothBridge.hasConnectPermission(appContext)) {
            return "ERR:Permiso Bluetooth no concedido. Acepta 'Dispositivos cercanos' en Android y vuelve a pulsar Escanear."
        }
        val manager = appContext.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
            ?: return "ERR:Servicio Bluetooth no disponible en este dispositivo Android."
        val adapter = manager.adapter
            ?: return "ERR:Este dispositivo no cuenta con adaptador Bluetooth."
        if (!adapter.isEnabled) {
            return "ERR:Bluetooth está apagado en tu Android. Actívalo y vuelve a intentar."
        }

        val bonded = adapter.bondedDevices.orEmpty().sortedByDescending { dev ->
            isLikelyMdrV2(dev)
        }

        val arr = JSONArray()
        for (dev in bonded) {
            val supportsV2 = isLikelyMdrV2(dev)
            val supportsV1 = dev.uuids?.any { it.uuid == Xm6BluetoothBridge.SONY_MDR_V1_UUID } == true
            val isConnected = queryDeviceConnected(dev)
            val item = JSONObject()
            item.put("name", dev.name ?: dev.address)
            item.put("address", dev.address)
            item.put("connected", isConnected)
            item.put("supports_mdr_v2", supportsV2)
            item.put("supports_mdr_v1", supportsV1)
            item.put("rfcomm_channel", if (supportsV2) 9 else JSONObject.NULL)
            arr.put(item)
        }
        return arr.toString()
    }

    @SuppressLint("MissingPermission")
    private fun isLikelyMdrV2(dev: BluetoothDevice): Boolean {
        val byUuid = dev.uuids?.any { it.uuid == Xm6BluetoothBridge.SONY_MDR_V2_UUID } == true
        if (byUuid) return true
        val name = dev.name ?: return false
        return name.contains("WH-1000XM6", ignoreCase = true) ||
            name.contains("WH-1000XM5", ignoreCase = true) ||
            name.contains("WH-1000XM4", ignoreCase = true)
    }

    private fun queryDeviceConnected(dev: BluetoothDevice): Boolean {
        return try {
            val method = dev.javaClass.getMethod("isConnected")
            (method.invoke(dev) as? Boolean) == true
        } catch (_: Throwable) {
            false
        }
    }
}
