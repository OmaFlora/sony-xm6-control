# Guía de Empaquetado y Distribución (`packaging/`)

## Linux (`.desktop`, `systemd --user`, `.deb`, `.rpm`, `.AppImage`)

### Instalar el daemon compartido `xm6d` como servicio de usuario
```bash
mkdir -p ~/.local/bin ~/.config/systemd/user
cp target/release/xm6 target/release/xm6d ~/.local/bin/
cp packaging/linux/xm6d.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now xm6d.service
```

### Instalar lanzador de escritorio e icono
```bash
mkdir -p ~/.local/share/applications ~/.local/share/icons/hicolor/scalable/apps
cp packaging/linux/sony-xm6-control.desktop ~/.local/share/applications/
cp packaging/icons/sony-xm6-control.svg ~/.local/share/icons/hicolor/scalable/apps/
```

### Generar paquetes nativos Tauri v2
```bash
cd app
npm install
npx @tauri-apps/cli@^2 build --bundles deb,rpm,appimage
```

## Windows (`.msi` / `.exe`)
```powershell
cd app
npm install
npx @tauri-apps/cli@^2 build --bundles msi,nsis
```

## macOS (`.dmg`)
`app/src-tauri/Info.plist` incluye `NSBluetoothAlwaysUsageDescription` para acceso a `IOBluetooth`.
```bash
cd app
npm install
npx @tauri-apps/cli@^2 build --bundles dmg
```

## Android (`.apk` / `.aab` con Tauri v2 Mobile)
1. Compila la librería nativa JNI:
   ```bash
   cargo build -p xm6-mobile --features jni --release --target aarch64-linux-android
   ```
2. Inicializa el proyecto Android de Tauri v2 e incorpora el puente Kotlin de `crates/xm6-mobile/android/`:
   ```bash
   cd app
   npx @tauri-apps/cli@^2 android init
   npx @tauri-apps/cli@^2 android build
   ```
