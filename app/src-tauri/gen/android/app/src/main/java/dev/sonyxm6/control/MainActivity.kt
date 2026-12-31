package dev.sonyxm6.control

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.enableEdgeToEdge
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    // Registra el puente Bluetooth y `filesDir` en Rust antes de iniciar Tauri.
    Xm6AndroidPlugin.register(applicationContext)
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    requestBluetoothPermissionsIfNeeded()
  }

  private fun requestBluetoothPermissionsIfNeeded() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      val missing = mutableListOf<String>()
      if (ContextCompat.checkSelfPermission(this, Manifest.permission.BLUETOOTH_CONNECT)
        != PackageManager.PERMISSION_GRANTED
      ) {
        missing.add(Manifest.permission.BLUETOOTH_CONNECT)
      }
      if (ContextCompat.checkSelfPermission(this, Manifest.permission.BLUETOOTH_SCAN)
        != PackageManager.PERMISSION_GRANTED
      ) {
        missing.add(Manifest.permission.BLUETOOTH_SCAN)
      }
      if (missing.isNotEmpty()) {
        ActivityCompat.requestPermissions(this, missing.toTypedArray(), 1006)
      }
    }
  }
}
