import { useSyncExternalStore } from "react";
import type { Xm6ApiClient } from "../api";
import {
  formatEqPresetLabel,
  isEditablePreset,
  type AdaptiveSensitivity,
  type AutoPowerOffTimeout,
  type BackendConnectionInfo,
  type BluetoothDeviceInfo,
  type DebugLogStatus,
  type DeviceState,
  type EqPresetId,
  type EventLogEntry,
  type LogFilterKind,
  type NoiseControlMode,
  type Profile,
  type SpeakToChatState,
  type TabId,
} from "../types";

export interface ToastMessage {
  text: string;
  isError: boolean;
}

export interface AppState {
  tab: TabId;
  devMode: boolean;
  debugLogsEnabled: boolean;
  debugLogPath: string;
  debugLogEntries: string[];
  logFilter: LogFilterKind;
  quickOpen: boolean;
  connectionModalOpen: boolean;
  loading: boolean;
  busyAction: string | null;
  lastError: string | null;
  deviceState: DeviceState | null;
  conn: BackendConnectionInfo;
  profiles: Profile[];
  discovered: BluetoothDeviceInfo[];
  events: EventLogEntry[];
  toast: ToastMessage | null;
  lastAmbientLevel: number;
}

type Listener = () => void;

/**
 * Almacén reactivo centralizado del frontend (compatible con React `useSyncExternalStore`):
 * gestiona estado de conexión, errores explícitos, estados de carga, logs de desarrollo y
 * todas las acciones tipadas hacia `Xm6ApiClient`.
 */
export class AppStore {
  readonly api: Xm6ApiClient;
  readonly state: AppState;
  private listeners = new Set<Listener>();
  private version = 0;
  private toastTimer: number | undefined;

  constructor(api: Xm6ApiClient) {
    this.api = api;
    const savedDebugLogs =
      typeof localStorage !== "undefined" && localStorage.getItem("xm6_debug_logs") === "true";
    this.state = {
      tab: "noise",
      devMode: typeof localStorage !== "undefined" && localStorage.getItem("xm6_dev") === "true",
      debugLogsEnabled: savedDebugLogs,
      debugLogPath: "",
      debugLogEntries: [],
      logFilter: "all",
      quickOpen: false,
      connectionModalOpen: false,
      loading: true,
      busyAction: null,
      lastError: null,
      deviceState: null,
      conn: {
        backend_kind: "mock",
        connected: false,
        target_label: "Conectando...",
        protocol_log_tail: [],
        debug_logging_enabled: savedDebugLogs,
        log_file_path: "",
      },
      profiles: [],
      discovered: [],
      events: [],
      toast: null,
      lastAmbientLevel: 14,
    };
  }

  subscribe = (listener: Listener): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  getVersion = (): number => this.version;

  notify(): void {
    this.version += 1;
    this.listeners.forEach((fn) => fn());
  }

  rememberAmbientLevel(nc: DeviceState["noise_control"]): void {
    if (nc && nc.ambient_level >= 1 && nc.ambient_level <= 20) {
      this.state.lastAmbientLevel = nc.ambient_level;
    }
  }

  logEvent(summary: string, payload: unknown): void {
    const ts = new Date().toTimeString().slice(0, 8);
    this.state.events = [
      { ts, summary, raw_json: JSON.stringify(payload) },
      ...this.state.events.slice(0, 29),
    ];
  }

  applyDebugLogStatus(status: DebugLogStatus): void {
    this.state.debugLogsEnabled = status.enabled;
    this.state.debugLogPath = status.log_file_path;
    this.state.debugLogEntries = status.entries;
    this.state.conn = {
      ...this.state.conn,
      debug_logging_enabled: status.enabled,
      log_file_path: status.log_file_path,
      protocol_log_tail: status.entries,
    };
    if (typeof localStorage !== "undefined") {
      localStorage.setItem("xm6_debug_logs", String(status.enabled));
    }
  }

  setTab(tab: TabId): void {
    this.state.tab = tab;
    this.state.quickOpen = false;
    this.notify();
    if (tab === "monitor") {
      void this.runAction(
        "Actualizar monitor",
        async () => {
          const [conn, logs] = await Promise.all([
            this.api.getConnectionInfo(),
            this.api.getDebugLogs(),
          ]);
          this.state.conn = conn;
          this.applyDebugLogStatus(logs);
        },
        true
      );
    }
  }

  setQuickOpen(open: boolean): void {
    this.state.quickOpen = open;
    this.notify();
  }

  setConnectionModalOpen(open: boolean): void {
    if (open) this.state.quickOpen = false;
    this.state.connectionModalOpen = open;
    this.notify();
  }

  setLogFilter(filter: LogFilterKind): void {
    this.state.logFilter = filter;
    this.notify();
  }

  showToast(text: string, isError = false): void {
    this.state.toast = { text, isError };
    this.notify();
    if (typeof window !== "undefined") {
      window.clearTimeout(this.toastTimer);
      this.toastTimer = window.setTimeout(() => {
        this.state.toast = null;
        this.notify();
      }, 3400);
    }
  }

  clearError(): void {
    this.state.lastError = null;
    this.notify();
  }

  toggleDevMode(): void {
    this.state.devMode = !this.state.devMode;
    if (typeof localStorage !== "undefined") {
      localStorage.setItem("xm6_dev", String(this.state.devMode));
    }
    if (!this.state.devMode && this.state.tab === "monitor") {
      this.state.tab = "noise";
    }
    this.notify();
  }

  /** Activa o desactiva los logs detallados de desarrollo en memoria y archivo `xm6-app.log`. */
  async setDebugLogging(enabled: boolean): Promise<void> {
    await this.runAction(
      "Logs de desarrollo",
      async () => {
        const status = await this.api.setDebugLogging(enabled);
        this.applyDebugLogStatus(status);
        this.logEvent(`Logs de desarrollo ${enabled ? "activados" : "desactivados"}`, {
          enabled: status.enabled,
          log_file_path: status.log_file_path,
        });
        this.showToast(
          enabled
            ? `Logs activados en ${status.log_file_path || "xm6-app.log"}`
            : "Logs detallados desactivados"
        );
      },
      true
    );
  }

  /** Recarga las entradas de log desde el backend. */
  async refreshDebugLogs(silent = false): Promise<void> {
    if (silent) {
      try {
        const status = await this.api.getDebugLogs();
        this.applyDebugLogStatus(status);
        this.notify();
      } catch {
        // Silencioso en refrescos secundarios tras otras acciones.
      }
      return;
    }
    await this.runAction(
      "Actualizar logs",
      async () => {
        const status = await this.api.getDebugLogs();
        this.applyDebugLogStatus(status);
      },
      true
    );
  }

  /** Limpia el búfer de logs en memoria y trunca el archivo en disco. */
  async clearDebugLogs(): Promise<void> {
    await this.runAction(
      "Limpiar logs",
      async () => {
        const status = await this.api.clearDebugLogs();
        this.applyDebugLogStatus(status);
        this.showToast("Registro de logs limpiado");
      },
      true
    );
  }

  /** Envuelve cualquier operación hacia el backend con estado de carga y manejo de errores claro. */
  async runAction(label: string, fn: () => Promise<void>, skipLogRefresh = false): Promise<void> {
    this.state.busyAction = label;
    this.state.lastError = null;
    this.notify();
    try {
      await fn();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      this.state.lastError = `${label}: ${msg}`;
      this.logEvent(`Error en ${label}`, { error: msg });
      this.showToast(`${label}: ${msg}`, true);
    } finally {
      if (!skipLogRefresh && (this.state.debugLogsEnabled || this.state.tab === "monitor")) {
        try {
          const status = await this.api.getDebugLogs();
          this.applyDebugLogStatus(status);
        } catch {
          // No bloquear el cierre de la acción si falla la lectura auxiliar de logs.
        }
      }
      this.state.busyAction = null;
      this.notify();
    }
  }

  private readSavedProfileOrder(): string[] {
    if (typeof localStorage === "undefined") return [];
    try {
      const raw = localStorage.getItem("xm6_profile_order");
      if (!raw) return [];
      const parsed = JSON.parse(raw);
      return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string") : [];
    } catch {
      return [];
    }
  }

  private saveProfileOrder(profiles: Profile[]): void {
    if (typeof localStorage === "undefined") return;
    try {
      localStorage.setItem(
        "xm6_profile_order",
        JSON.stringify(profiles.map((p) => p.name))
      );
    } catch {
      // Ignorar si el almacenamiento local no está disponible.
    }
  }

  private sortProfilesBySavedOrder(profiles: Profile[]): Profile[] {
    const saved = this.readSavedProfileOrder();
    if (saved.length === 0) return profiles;
    const rank = new Map(saved.map((name, idx) => [name, idx]));
    return [...profiles].sort((a, b) => {
      const ra = rank.get(a.name) ?? Number.MAX_SAFE_INTEGER;
      const rb = rank.get(b.name) ?? Number.MAX_SAFE_INTEGER;
      return ra - rb;
    });
  }

  /** Reordena los perfiles guardados y persiste la prioridad (el índice 0 es el acceso rápido #1). */
  reorderProfiles(fromIndex: number, toIndex: number): void {
    const list = this.state.profiles;
    if (
      fromIndex === toIndex ||
      fromIndex < 0 ||
      toIndex < 0 ||
      fromIndex >= list.length ||
      toIndex >= list.length
    ) {
      return;
    }
    const next = [...list];
    const [moved] = next.splice(fromIndex, 1);
    next.splice(toIndex, 0, moved);
    this.state.profiles = next;
    this.saveProfileOrder(next);
    this.logEvent(`Orden de perfiles actualizado (#1: ${next[0]?.name ?? "-"})`, {
      order: next.map((p) => p.name),
    });
    this.notify();
  }

  async refreshAll(forceRefresh = false): Promise<void> {
    const [conn, deviceState, profiles] = await Promise.all([
      this.api.getConnectionInfo(),
      this.api.getState(forceRefresh),
      this.api.listProfiles(),
    ]);
    this.state.conn = conn;
    this.state.debugLogsEnabled = conn.debug_logging_enabled;
    this.state.debugLogPath = conn.log_file_path;
    this.state.debugLogEntries = conn.protocol_log_tail;
    this.state.deviceState = deviceState;
    this.state.profiles = this.sortProfilesBySavedOrder(profiles);
    this.state.loading = false;
    this.rememberAmbientLevel(deviceState.noise_control);
    this.notify();
  }

  /** Cambia el modo principal de ruido validando la respuesta real devuelta por el auricular. */
  async applyNoiseMode(mode: NoiseControlMode): Promise<void> {
    await this.runAction("Control de ruido", async () => {
      const current = this.state.deviceState?.noise_control ?? {
        mode: "noise_cancelling",
        ambient_level: this.state.lastAmbientLevel,
        focus_on_voice: false,
        auto_ambient: false,
        adaptive_sensitivity: "standard",
      };
      const updated = await this.api.setNoiseControl({
        ...current,
        mode,
        ambient_level:
          mode === "ambient" ? Math.max(1, current.ambient_level || this.state.lastAmbientLevel) : 0,
      });
      this.rememberAmbientLevel(updated);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, noise_control: updated };
      }
      const names: Record<NoiseControlMode, string> = {
        noise_cancelling: "ANC",
        ambient: `Sonido Ambiente (${updated.ambient_level}/20)`,
        off: "Apagado",
      };
      this.logEvent(`Control de ruido → ${names[updated.mode]}`, updated);
      if (updated.mode !== mode) {
        this.showToast(
          `El auricular mantuvo ${names[updated.mode]} (comprueba llevarlos puestos o revisa el registro)`,
          true
        );
      }
    });
  }

  async setAmbientLevel(level: number): Promise<void> {
    await this.runAction("Nivel Sonido Ambiente", async () => {
      const current = this.state.deviceState?.noise_control ?? {
        mode: "ambient" as const,
        ambient_level: this.state.lastAmbientLevel,
        focus_on_voice: false,
        auto_ambient: false,
        adaptive_sensitivity: "standard" as const,
      };
      const updated = await this.api.setNoiseControl({
        ...current,
        mode: "ambient",
        ambient_level: Math.max(1, Math.min(20, Math.round(level))),
      });
      this.rememberAmbientLevel(updated);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, noise_control: updated };
      }
      this.logEvent(`Sonido Ambiente → ${updated.ambient_level}/20`, updated);
    });
  }

  async toggleNoiseOption(key: "focus_on_voice" | "auto_ambient"): Promise<void> {
    const label = key === "focus_on_voice" ? "Enfoque en Voz" : "Auto Ambient";
    await this.runAction(label, async () => {
      const nc = this.state.deviceState?.noise_control ?? {
        mode: "ambient" as const,
        ambient_level: this.state.lastAmbientLevel,
        focus_on_voice: false,
        auto_ambient: false,
        adaptive_sensitivity: "standard" as const,
      };
      const updated = await this.api.setNoiseControl({
        ...nc,
        mode: "ambient",
        ambient_level: Math.max(1, nc.ambient_level || this.state.lastAmbientLevel),
        [key]: !nc[key],
      });
      this.rememberAmbientLevel(updated);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, noise_control: updated };
      }
      this.logEvent(`${label} → ${updated[key] ? "activo" : "inactivo"}`, updated);
    });
  }

  async setAdaptiveSensitivity(sensitivity: AdaptiveSensitivity): Promise<void> {
    await this.runAction("Sensibilidad adaptativa", async () => {
      const nc = this.state.deviceState?.noise_control;
      if (!nc || !this.state.deviceState) return;
      const updated = await this.api.setNoiseControl({
        ...nc,
        mode: "ambient",
        ambient_level: Math.max(1, nc.ambient_level || this.state.lastAmbientLevel),
        adaptive_sensitivity: sensitivity,
      });
      this.rememberAmbientLevel(updated);
      this.state.deviceState = { ...this.state.deviceState, noise_control: updated };
      this.logEvent(`Sensibilidad adaptativa → ${updated.adaptive_sensitivity}`, updated);
    });
  }

  async toggleDsee(): Promise<void> {
    await this.runAction("DSEE Extreme", async () => {
      const cur = this.state.deviceState?.dsee;
      const updated = await this.api.setDsee(cur === "auto" ? "off" : "auto");
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, dsee: updated };
      }
      this.logEvent(`DSEE Extreme → ${updated}`, { dsee: updated });
    });
  }

  async updateSpeakToChat(patch: Partial<SpeakToChatState>): Promise<void> {
    await this.runAction("Speak-to-Chat", async () => {
      const cur = this.state.deviceState?.speak_to_chat ?? {
        enabled: false,
        sensitivity: "auto" as const,
        timeout: "standard" as const,
      };
      const updated = await this.api.setSpeakToChat({ ...cur, ...patch });
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, speak_to_chat: updated };
      }
      this.logEvent(`Speak-to-Chat actualizado`, updated);
    });
  }

  async setEqPreset(preset: EqPresetId): Promise<void> {
    await this.runAction("Preset EQ", async () => {
      const updated = await this.api.setEqPreset(preset);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, eq: updated };
      }
      this.logEvent(`EQ preset → ${formatEqPresetLabel(updated.preset)}`, updated);
    });
  }

  setLocalEqBands(bands: number[]): void {
    if (!this.state.deviceState?.eq) return;
    this.state.deviceState = {
      ...this.state.deviceState,
      eq: { ...this.state.deviceState.eq, bands_db: [...bands] },
    };
    this.notify();
  }

  async setEqBands(preset: EqPresetId, bands: number[]): Promise<void> {
    if (!isEditablePreset(preset)) return;
    await this.runAction("Bandas EQ", async () => {
      const updated = await this.api.setEqBands(preset, bands);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, eq: updated };
      }
      this.logEvent(`EQ bandas (${formatEqPresetLabel(updated.preset)})`, updated);
    });
  }

  async resetEqFlat(): Promise<void> {
    const eq = this.state.deviceState?.eq;
    if (!eq || !isEditablePreset(eq.preset)) return;
    await this.runAction("Restablecer EQ", async () => {
      const updated = await this.api.setEqBands(eq.preset, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, eq: updated };
      }
      this.logEvent(`EQ ${formatEqPresetLabel(updated.preset)} → plano (0 dB)`, updated);
      this.showToast("Ecualizador restablecido a 0 dB");
    });
  }

  async applyProfile(name: string): Promise<void> {
    await this.runAction("Aplicar perfil", async () => {
      this.state.quickOpen = false;
      const updated = await this.api.applyProfile(name);
      this.state.deviceState = updated;
      this.rememberAmbientLevel(updated.noise_control);
      this.logEvent(`Perfil '${name}' aplicado`, { name });
      this.showToast(`Perfil '${name}' aplicado`);
    });
  }

  async saveProfile(name: string, description: string | null): Promise<void> {
    await this.runAction("Guardar perfil", async () => {
      const trimmed = name.trim();
      if (!trimmed) throw new Error("Indica un nombre válido (letras, números, '-' o '_').");
      const saved = await this.api.saveCurrentProfile(trimmed, description?.trim() || null);
      this.state.profiles = this.sortProfilesBySavedOrder(await this.api.listProfiles());
      this.logEvent(`Perfil '${saved.name}' guardado`, saved);
      this.showToast(`Perfil '${saved.name}' guardado`);
    });
  }

  async deleteProfile(name: string): Promise<void> {
    await this.runAction("Eliminar perfil", async () => {
      await this.api.deleteProfile(name);
      this.state.profiles = this.sortProfilesBySavedOrder(await this.api.listProfiles());
      this.saveProfileOrder(this.state.profiles);
      this.showToast(`Perfil '${name}' eliminado`);
    });
  }

  async importProfile(json: string): Promise<void> {
    await this.runAction("Importar perfil", async () => {
      const imported = await this.api.importProfileJson(json);
      this.state.profiles = this.sortProfilesBySavedOrder(await this.api.listProfiles());
      this.logEvent(`Perfil '${imported.name}' importado`, imported);
      this.showToast(`Perfil '${imported.name}' importado`);
    });
  }

  async toggleWearPause(): Promise<void> {
    await this.runAction("Pausa al quitarse", async () => {
      const next = !this.state.deviceState?.system?.pause_when_taken_off;
      const sys = await this.api.setPauseWhenTakenOff(next);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, system: sys };
      }
      this.logEvent("Pausa al quitarse actualizada", sys);
    });
  }

  async toggleTouchPanel(): Promise<void> {
    await this.runAction("Panel táctil", async () => {
      const next = !this.state.deviceState?.system?.touch_panel_enabled;
      const sys = await this.api.setTouchPanel(next);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, system: sys };
      }
      this.logEvent("Panel táctil actualizado", sys);
    });
  }

  async toggleSidetone(): Promise<void> {
    await this.runAction("Sidetone", async () => {
      const next = !this.state.deviceState?.system?.sidetone_enabled;
      const sys = await this.api.setSidetone(next);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, system: sys };
      }
      this.logEvent("Sidetone actualizado", sys);
    });
  }

  async setAutoPowerOff(timeout: AutoPowerOffTimeout): Promise<void> {
    await this.runAction("Apagado automático", async () => {
      const sys = await this.api.setAutoPowerOff(timeout);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, system: sys };
      }
      this.logEvent(`Apagado automático → ${sys.auto_power_off}`, sys);
    });
  }

  async toggleMultipoint(): Promise<void> {
    await this.runAction("Multipoint", async () => {
      const next = !this.state.deviceState?.multipoint?.enabled;
      const mp = await this.api.setMultipointEnabled(next);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, multipoint: mp };
      }
      this.logEvent("Multipoint actualizado", mp);
    });
  }

  async switchMultipoint(address: string): Promise<void> {
    await this.runAction("Conmutar Multipoint", async () => {
      const mp = await this.api.switchMultipointDevice(address);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, multipoint: mp };
      }
      this.logEvent(`Multipoint activo → ${address}`, mp);
    });
  }

  async disconnectMultipoint(address: string): Promise<void> {
    await this.runAction("Desconectar Multipoint", async () => {
      const mp = await this.api.disconnectMultipointDevice(address);
      if (this.state.deviceState) {
        this.state.deviceState = { ...this.state.deviceState, multipoint: mp };
      }
      this.logEvent(`Multipoint desconectado → ${address}`, mp);
    });
  }

  async scanBluetoothDevices(): Promise<void> {
    await this.runAction("Escaneo Bluetooth", async () => {
      this.state.discovered = await this.api.scanDevices();
      this.logEvent(`Escaneo: ${this.state.discovered.length} dispositivos`, this.state.discovered);
    });
  }

  async connectBackend(kind: "daemon" | "direct" | "mock", address?: string): Promise<void> {
    const label =
      kind === "daemon"
        ? "Conectar a xm6d"
        : kind === "direct"
          ? "Conectar RFCOMM directo"
          : "Modo Simulador";
    await this.runAction(label, async () => {
      this.state.quickOpen = false;
      const deviceState =
        kind === "daemon"
          ? await this.api.connectDaemon()
          : kind === "direct"
            ? await this.api.connectDirect(address)
            : await this.api.connectMock();
      this.state.deviceState = deviceState;
      this.rememberAmbientLevel(deviceState.noise_control);
      this.state.conn = await this.api.getConnectionInfo();
      this.state.connectionModalOpen = false;
      this.showToast(
        kind === "daemon"
          ? "Conectado al daemon compartido xm6d"
          : kind === "direct"
            ? `Conectado a ${address ?? "WH-1000XM6"}`
            : "Simulador WH-1000XM6 activo"
      );
    });
  }
}

/** Hook de React que suscribe cualquier componente a los cambios del `AppStore`. */
export function useAppStore(store: AppStore): AppState {
  useSyncExternalStore(store.subscribe, store.getVersion, store.getVersion);
  return store.state;
}
