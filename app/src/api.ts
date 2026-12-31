import { invoke } from "@tauri-apps/api/core";
import type {
  AutoPowerOffTimeout,
  BackendConnectionInfo,
  BluetoothDeviceInfo,
  DebugLogStatus,
  DeviceState,
  DseeMode,
  EqPresetId,
  EqState,
  MultipointState,
  NoiseControlState,
  Profile,
  SpeakToChatState,
  SystemSettings,
} from "./types";

/** Error tipado devuelto por la capa de comunicación con Tauri v2. */
export class Xm6ApiError extends Error {
  readonly command: string;
  readonly rawMessage: string;

  constructor(command: string, rawMessage: string) {
    super(humanizeBackendError(rawMessage));
    this.name = "Xm6ApiError";
    this.command = command;
    this.rawMessage = rawMessage;
  }
}

/** Traduce errores habituales del transporte Rust a mensajes claros en español. */
export function humanizeBackendError(raw: string): string {
  const lower = raw.toLowerCase();
  if (lower.includes("unsupported") && lower.includes("android")) {
    return "En Android el escaneo/RFCOMM directo requiere el puente Kotlin/JNI de xm6-mobile.";
  }
  if (lower.includes("no paired sony mdr v2") || lower.includes("devicenotfound")) {
    return "No se encontró ningún Sony WH-1000XM6 emparejado. Verifica Bluetooth en el sistema.";
  }
  if (lower.includes("timeout")) {
    return "Tiempo de espera agotado al comunicar con los auriculares.";
  }
  if (lower.includes("connection refused") || lower.includes("no such file")) {
    return "No se pudo conectar al daemon xm6d. Comprueba que esté en ejecución o usa Bluetooth directo.";
  }
  if (lower.includes("ebusy") || lower.includes("busy")) {
    return "El canal Bluetooth RFCOMM está ocupado por otra aplicación (p. ej. xm6d o la app de Sony).";
  }
  return raw;
}

/** Detecta si el frontend corre dentro del WebView nativo de Tauri v2 (Escritorio o Android). */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Cliente tipado que mapea 1:1 los comandos `#[tauri::command]` de `app/src-tauri/src/lib.rs`.
 * Incluye un respaldo en memoria para pruebas unitarias (`vitest`) y vista previa web (`vite`).
 */
export class Xm6ApiClient {
  private mockDebugLogging = false;
  private readonly mockLogPath = "~/.config/sony-xm6-control/xm6-app.log (simulador)";
  private mockLogs: string[] = [
    "[00:00:00.000] [NOTE] Simulador local activo (fuera de Tauri)",
  ];

  private mockState: DeviceState = {
    info: {
      model_name: "WH-1000XM6",
      firmware_version: "3.1.5-sim",
      protocol_version: "2.0",
    },
    battery: { level: 84, charging: false },
    noise_control: {
      mode: "noise_cancelling",
      ambient_level: 12,
      focus_on_voice: false,
      auto_ambient: false,
      adaptive_sensitivity: "standard",
    },
    eq: { preset: "custom", bands_db: [1, 0, -1, 0, 1, 2, 1, 0, 1, 2] },
    eq_capabilities: {
      band_count: 10,
      step_count: 13,
      presets: ["off", "heavy", "clear", "hard", "soft", "custom", "custom1", "custom2"],
    },
    dsee: "auto",
    speak_to_chat: { enabled: false, sensitivity: "auto", timeout: "standard" },
    system: {
      pause_when_taken_off: true,
      auto_power_off: "when_taken_off",
      touch_panel_enabled: true,
      sidetone_enabled: false,
    },
    multipoint: {
      enabled: true,
      devices: [
        { address: "11:22:33:44:55:66", name: "Linux Workstation", connected: true, active_playback: true },
        { address: "AA:BB:CC:DD:EE:FF", name: "Android Phone", connected: true, active_playback: false },
        { address: "77:88:99:AA:BB:CC", name: "Tablet", connected: false, active_playback: false },
      ],
    },
  };

  private mockProfiles: Profile[] = [
    {
      schema_version: 1,
      name: "studio_focus",
      description: "ANC máximo + EQ Custom equilibrado + DSEE Auto",
      noise_control: {
        mode: "noise_cancelling",
        ambient_level: 0,
        focus_on_voice: false,
        auto_ambient: false,
        adaptive_sensitivity: "standard",
      },
      eq: { preset: "custom", bands_db: [1, 0, -1, 0, 1, 2, 1, 0, 1, 2] },
      dsee: "auto",
    },
    {
      schema_version: 1,
      name: "oficina_ambiente",
      description: "Sonido Ambiente 14/20 con enfoque en voz y EQ Clear",
      noise_control: {
        mode: "ambient",
        ambient_level: 14,
        focus_on_voice: true,
        auto_ambient: false,
        adaptive_sensitivity: "standard",
      },
      eq: { preset: "clear", bands_db: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
      dsee: "auto",
    },
  ];

  private pushMockLog(level: "APP" | "CMD" | "ERR", message: string): void {
    if (!this.mockDebugLogging && level === "CMD") return;
    const ts = new Date().toISOString().slice(11, 23);
    this.mockLogs.push(`[${ts}] [${level}] ${message}`);
    if (this.mockLogs.length > 400) this.mockLogs.shift();
  }

  private mockDebugStatus(): DebugLogStatus {
    return {
      enabled: this.mockDebugLogging,
      log_file_path: this.mockLogPath,
      entry_count: this.mockLogs.length,
      entries: [...this.mockLogs],
    };
  }

  /** Ejecuta `invoke` de `@tauri-apps/api/core` con captura y normalización explícita de errores. */
  private async invokeTauri<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
    try {
      return await invoke<T>(cmd, args);
    } catch (err) {
      const raw = err instanceof Error ? err.message : String(err);
      throw new Xm6ApiError(cmd, raw);
    }
  }

  async getConnectionInfo(): Promise<BackendConnectionInfo> {
    if (isTauriRuntime()) return this.invokeTauri("get_connection_info");
    return {
      backend_kind: "mock",
      connected: true,
      target_label: "WH-1000XM6 (Simulador Web)",
      protocol_log_tail: [...this.mockLogs],
      debug_logging_enabled: this.mockDebugLogging,
      log_file_path: this.mockLogPath,
    };
  }

  async setDebugLogging(enabled: boolean): Promise<DebugLogStatus> {
    if (isTauriRuntime()) return this.invokeTauri("set_debug_logging", { enabled });
    this.mockDebugLogging = enabled;
    this.pushMockLog(
      "APP",
      `Logs de desarrollo ${enabled ? "ACTIVADOS" : "DESACTIVADOS"} (archivo: ${this.mockLogPath})`
    );
    return this.mockDebugStatus();
  }

  async getDebugLogs(): Promise<DebugLogStatus> {
    if (isTauriRuntime()) return this.invokeTauri("get_debug_logs");
    return this.mockDebugStatus();
  }

  async clearDebugLogs(): Promise<DebugLogStatus> {
    if (isTauriRuntime()) return this.invokeTauri("clear_debug_logs");
    this.mockLogs = [];
    this.pushMockLog("APP", "Registro de logs limpiado");
    return this.mockDebugStatus();
  }

  async scanDevices(): Promise<BluetoothDeviceInfo[]> {
    if (isTauriRuntime()) return this.invokeTauri("scan_devices");
    this.pushMockLog("CMD", "scan_devices -> OK (1ms)");
    return [
      {
        name: "WH-1000XM6 (Simulado)",
        address: "00:11:22:33:44:66",
        connected: true,
        supports_mdr_v2: true,
        supports_mdr_v1: false,
        rfcomm_channel: 9,
      },
    ];
  }

  async connectMock(): Promise<DeviceState> {
    if (isTauriRuntime()) return this.invokeTauri("connect_mock");
    this.pushMockLog("CMD", "connect_mock -> OK (1ms)");
    return structuredClone(this.mockState);
  }

  async connectDaemon(endpoint?: string): Promise<DeviceState> {
    if (isTauriRuntime()) return this.invokeTauri("connect_daemon", { endpoint: endpoint ?? null });
    this.pushMockLog("CMD", "connect_daemon -> OK (1ms)");
    return structuredClone(this.mockState);
  }

  async connectDirect(address?: string): Promise<DeviceState> {
    if (isTauriRuntime()) return this.invokeTauri("connect_direct", { address: address ?? null });
    this.pushMockLog("CMD", "connect_direct -> OK (1ms)");
    return structuredClone(this.mockState);
  }

  async getState(refresh = false): Promise<DeviceState> {
    if (isTauriRuntime()) return this.invokeTauri("get_state", { refresh });
    return structuredClone(this.mockState);
  }

  async setNoiseControl(state: NoiseControlState): Promise<NoiseControlState> {
    if (isTauriRuntime()) return this.invokeTauri("set_noise_control", { state });
    this.mockState.noise_control = { ...state };
    this.pushMockLog("CMD", `set_noise_control (${state.mode}) -> OK (2ms)`);
    return { ...state };
  }

  async setEqPreset(preset: EqPresetId): Promise<EqState> {
    if (isTauriRuntime()) return this.invokeTauri("set_eq_preset", { preset });
    const bands = this.mockState.eq?.bands_db ?? [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    this.mockState.eq = { preset, bands_db: [...bands] };
    return structuredClone(this.mockState.eq);
  }

  async setEqBands(preset: EqPresetId, bandsDb: number[]): Promise<EqState> {
    if (isTauriRuntime()) return this.invokeTauri("set_eq_bands", { preset, bandsDb });
    this.mockState.eq = { preset, bands_db: [...bandsDb] };
    return structuredClone(this.mockState.eq);
  }

  async setDsee(mode: DseeMode): Promise<DseeMode> {
    if (isTauriRuntime()) return this.invokeTauri("set_dsee", { mode });
    this.mockState.dsee = mode;
    return mode;
  }

  async setSpeakToChat(state: SpeakToChatState): Promise<SpeakToChatState> {
    if (isTauriRuntime()) return this.invokeTauri("set_speak_to_chat", { state });
    this.mockState.speak_to_chat = { ...state };
    return { ...state };
  }

  async setPauseWhenTakenOff(enabled: boolean): Promise<SystemSettings> {
    if (isTauriRuntime()) return this.invokeTauri("set_pause_when_taken_off", { enabled });
    this.mockState.system = {
      ...(this.mockState.system ?? {
        pause_when_taken_off: null,
        auto_power_off: null,
        touch_panel_enabled: null,
        sidetone_enabled: null,
      }),
      pause_when_taken_off: enabled,
    };
    return { ...this.mockState.system };
  }

  async setAutoPowerOff(timeout: AutoPowerOffTimeout): Promise<SystemSettings> {
    if (isTauriRuntime()) return this.invokeTauri("set_auto_power_off", { timeout });
    this.mockState.system = {
      ...(this.mockState.system ?? {
        pause_when_taken_off: null,
        auto_power_off: null,
        touch_panel_enabled: null,
        sidetone_enabled: null,
      }),
      auto_power_off: timeout,
    };
    return { ...this.mockState.system };
  }

  async setTouchPanel(enabled: boolean): Promise<SystemSettings> {
    if (isTauriRuntime()) return this.invokeTauri("set_touch_panel", { enabled });
    this.mockState.system = {
      ...(this.mockState.system ?? {
        pause_when_taken_off: null,
        auto_power_off: null,
        touch_panel_enabled: null,
        sidetone_enabled: null,
      }),
      touch_panel_enabled: enabled,
    };
    return { ...this.mockState.system };
  }

  async setSidetone(enabled: boolean): Promise<SystemSettings> {
    if (isTauriRuntime()) return this.invokeTauri("set_sidetone", { enabled });
    this.mockState.system = {
      ...(this.mockState.system ?? {
        pause_when_taken_off: null,
        auto_power_off: null,
        touch_panel_enabled: null,
        sidetone_enabled: null,
      }),
      sidetone_enabled: enabled,
    };
    return { ...this.mockState.system };
  }

  async setMultipointEnabled(enabled: boolean): Promise<MultipointState> {
    if (isTauriRuntime()) return this.invokeTauri("set_multipoint_enabled", { enabled });
    const mp = this.mockState.multipoint ?? { enabled: null, devices: [] };
    mp.enabled = enabled;
    this.mockState.multipoint = mp;
    return structuredClone(mp);
  }

  async switchMultipointDevice(address: string): Promise<MultipointState> {
    if (isTauriRuntime()) return this.invokeTauri("switch_multipoint_device", { address });
    const mp = this.mockState.multipoint ?? { enabled: true, devices: [] };
    mp.devices = mp.devices.map((d) => ({
      ...d,
      connected: d.address === address ? true : d.connected,
      active_playback: d.address === address,
    }));
    this.mockState.multipoint = mp;
    return structuredClone(mp);
  }

  async disconnectMultipointDevice(address: string): Promise<MultipointState> {
    if (isTauriRuntime()) return this.invokeTauri("disconnect_multipoint_device", { address });
    const mp = this.mockState.multipoint ?? { enabled: true, devices: [] };
    mp.devices = mp.devices.map((d) =>
      d.address === address ? { ...d, connected: false, active_playback: false } : d
    );
    this.mockState.multipoint = mp;
    return structuredClone(mp);
  }

  async listProfiles(): Promise<Profile[]> {
    if (isTauriRuntime()) return this.invokeTauri("list_profiles");
    return structuredClone(this.mockProfiles);
  }

  async saveCurrentProfile(name: string, description: string | null): Promise<Profile> {
    if (isTauriRuntime()) return this.invokeTauri("save_current_profile", { name, description });
    const p: Profile = {
      schema_version: 1,
      name,
      description,
      noise_control: this.mockState.noise_control,
      eq: this.mockState.eq,
      dsee: this.mockState.dsee,
      speak_to_chat: this.mockState.speak_to_chat,
      system: this.mockState.system,
      multipoint_enabled: this.mockState.multipoint?.enabled ?? null,
    };
    this.mockProfiles = [p, ...this.mockProfiles.filter((x) => x.name !== name)];
    return structuredClone(p);
  }

  async applyProfile(name: string): Promise<DeviceState> {
    if (isTauriRuntime()) return this.invokeTauri("apply_profile", { name });
    const p = this.mockProfiles.find((x) => x.name === name);
    if (!p) throw new Xm6ApiError("apply_profile", `Perfil '${name}' no encontrado`);
    if (p.noise_control) this.mockState.noise_control = { ...p.noise_control };
    if (p.eq) this.mockState.eq = structuredClone(p.eq);
    if (p.dsee) this.mockState.dsee = p.dsee;
    if (p.speak_to_chat) this.mockState.speak_to_chat = { ...p.speak_to_chat };
    if (p.system) this.mockState.system = { ...p.system };
    if (p.multipoint_enabled !== undefined && p.multipoint_enabled !== null) {
      const mp = this.mockState.multipoint ?? { enabled: null, devices: [] };
      mp.enabled = p.multipoint_enabled;
      this.mockState.multipoint = mp;
    }
    return structuredClone(this.mockState);
  }

  async deleteProfile(name: string): Promise<void> {
    if (isTauriRuntime()) {
      await this.invokeTauri("delete_profile", { name });
      return;
    }
    this.mockProfiles = this.mockProfiles.filter((p) => p.name !== name);
  }

  async importProfileJson(json: string): Promise<Profile> {
    if (isTauriRuntime()) return this.invokeTauri("import_profile_json", { json });
    let parsed: Profile;
    try {
      parsed = JSON.parse(json) as Profile;
    } catch {
      throw new Xm6ApiError("import_profile_json", "El texto introducido no es un JSON válido.");
    }
    if (parsed.schema_version !== 1 || !parsed.name) {
      throw new Xm6ApiError("import_profile_json", "Se requiere schema_version: 1 y un campo name.");
    }
    this.mockProfiles = [parsed, ...this.mockProfiles.filter((p) => p.name !== parsed.name)];
    return parsed;
  }

  /** Suscribe la ventana a actualizaciones emitidas desde la bandeja del sistema en escritorio. */
  async listenBackendEvents(onState: (state: DeviceState) => void): Promise<() => void> {
    if (!isTauriRuntime()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    return listen<DeviceState>("xm6-state-updated", (event) => onState(event.payload));
  }
}
