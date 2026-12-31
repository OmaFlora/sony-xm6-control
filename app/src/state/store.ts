import type { Xm6ApiClient } from "../api";
import type {
  BackendConnectionInfo,
  BluetoothDeviceInfo,
  DeviceState,
  EventLogEntry,
  NoiseControlMode,
  Profile,
  TabId,
} from "../types";

export interface ToastMessage {
  text: string;
  isError: boolean;
}

export interface AppState {
  tab: TabId;
  devMode: boolean;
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
 * Almacén centralizado del frontend: gestiona estado de conexión, errores explícitos,
 * estados de carga y sincronización con `Xm6ApiClient`.
 */
export class AppStore {
  readonly api: Xm6ApiClient;
  readonly state: AppState;
  private listeners = new Set<Listener>();
  private toastTimer: number | undefined;

  constructor(api: Xm6ApiClient) {
    this.api = api;
    this.state = {
      tab: "noise",
      devMode: typeof localStorage !== "undefined" && localStorage.getItem("xm6_dev") === "true",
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
      },
      profiles: [],
      discovered: [],
      events: [],
      toast: null,
      lastAmbientLevel: 14,
    };
  }

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  notify(): void {
    this.listeners.forEach((fn) => fn());
  }

  rememberAmbientLevel(nc: DeviceState["noise_control"]): void {
    if (nc && nc.ambient_level >= 1 && nc.ambient_level <= 20) {
      this.state.lastAmbientLevel = nc.ambient_level;
    }
  }

  logEvent(summary: string, payload: unknown): void {
    const ts = new Date().toTimeString().slice(0, 8);
    this.state.events.unshift({ ts, summary, raw_json: JSON.stringify(payload) });
    if (this.state.events.length > 30) this.state.events.pop();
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

  /** Envuelve cualquier operación hacia el backend con estado de carga y manejo de errores claro. */
  async runAction(label: string, fn: () => Promise<void>): Promise<void> {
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
      this.state.busyAction = null;
      this.notify();
    }
  }

  async refreshAll(forceRefresh = false): Promise<void> {
    const [conn, deviceState, profiles] = await Promise.all([
      this.api.getConnectionInfo(),
      this.api.getState(forceRefresh),
      this.api.listProfiles(),
    ]);
    this.state.conn = conn;
    this.state.deviceState = deviceState;
    this.state.profiles = profiles;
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
        ambient_level: mode === "ambient" ? Math.max(1, current.ambient_level || this.state.lastAmbientLevel) : 0,
      });
      this.rememberAmbientLevel(updated);
      if (this.state.deviceState) {
        this.state.deviceState.noise_control = updated;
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
}
