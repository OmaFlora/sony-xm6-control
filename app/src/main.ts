import "./styles.css";
import { Xm6ApiClient } from "./api";
import { buildEqCurveSvg } from "./eq_svg";
import {
  EQ_BAND_LABELS,
  EQ_PRESET_CATALOG,
  formatEqPresetLabel,
  isEditablePreset,
  type AdaptiveSensitivity,
  type AutoPowerOffTimeout,
  type BackendConnectionInfo,
  type BluetoothDeviceInfo,
  type ColorSeed,
  type DeviceState,
  type EqPresetId,
  type EventLogEntry,
  type NoiseControlMode,
  type Profile,
  type SpeakToChatSensitivity,
  type SpeakToChatTimeout,
  type TabId,
  type ThemeMode,
} from "./types";

const ICONS: Record<TabId | "check" | "headset", string> = {
  headset: `<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="2.5" y="13.5" width="4" height="7" rx="2"/><rect x="17.5" y="13.5" width="4" height="7" rx="2"/></svg>`,
  noise: `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 3v18M8 7v10M16 7v10M4 10v4M20 10v4"/></svg>`,
  eq: `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4"/></svg>`,
  profiles: `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><path d="M17 21v-8H7v8M7 3v5h8"/></svg>`,
  system: `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.6.85 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>`,
  monitor: `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>`,
  check: `<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3"><polyline points="20 6 9 17 4 12"/></svg>`,
};

const TABS: Array<{ id: TabId; label: string; short: string; title: string; subtitle: string }> = [
  { id: "noise", label: "Ruido y Audio", short: "Audio", title: "Ruido y Audio", subtitle: "Cancelación de ruido y mejoras de sonido" },
  { id: "eq", label: "Ecualizador", short: "EQ", title: "Ecualizador 10 Bandas", subtitle: "Ajusta graves, medios y agudos" },
  { id: "profiles", label: "Perfiles", short: "Perfiles", title: "Perfiles", subtitle: "Guarda, aplica y exporta configuraciones completas" },
  { id: "system", label: "Sistema y Multipoint", short: "Sistema", title: "Sistema y Multipoint", subtitle: "Audífonos y dispositivos conectados" },
  { id: "monitor", label: "Monitor IPC", short: "Monitor", title: "Conexión y Monitor", subtitle: "Escaneo Bluetooth, transporte activo y trazas en tiempo real" },
];

const api = new Xm6ApiClient();

interface UiState {
  tab: TabId;
  themeMode: ThemeMode;
  seed: ColorSeed;
  devMode: boolean;
  quickOpen: boolean;
  deviceState: DeviceState | null;
  conn: BackendConnectionInfo;
  profiles: Profile[];
  discovered: BluetoothDeviceInfo[];
  events: EventLogEntry[];
  toast: { text: string; isError: boolean } | null;
  lastAmbientLevel: number;
}

const ui: UiState = {
  tab: "noise",
  themeMode: (localStorage.getItem("xm6_theme") as ThemeMode) || "dark",
  seed: (localStorage.getItem("xm6_seed") as ColorSeed) || "champagne",
  devMode: localStorage.getItem("xm6_dev") === "true",
  quickOpen: false,
  deviceState: null,
  conn: { backend_kind: "mock", connected: false, target_label: "Conectando...", protocol_log_tail: [] },
  profiles: [],
  discovered: [],
  events: [],
  toast: null,
  lastAmbientLevel: 14,
};

let toastTimer: number | undefined;
let eqSendTimer: number | undefined;

function visibleTabs(): typeof TABS {
  return TABS.filter((t) => ui.devMode || t.id !== "monitor");
}

function renderToastOnly(): void {
  const host = document.getElementById("toast-host");
  if (!host) return;
  host.innerHTML = ui.toast
    ? `<div class="toast ${ui.toast.isError ? "error" : ""}">${escapeHtml(ui.toast.text)}</div>`
    : "";
}

function showToast(text: string, isError = false): void {
  ui.toast = { text, isError };
  renderToastOnly();
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    ui.toast = null;
    renderToastOnly();
  }, 3200);
}

function rememberAmbientLevel(nc: DeviceState["noise_control"]): void {
  if (nc && nc.ambient_level >= 1 && nc.ambient_level <= 20) {
    ui.lastAmbientLevel = nc.ambient_level;
  }
}

function logEvent(summary: string, payload: unknown): void {
  const ts = new Date().toTimeString().slice(0, 8);
  ui.events.unshift({ ts, summary, raw_json: JSON.stringify(payload) });
  if (ui.events.length > 30) ui.events.pop();
}

function resolveTheme(mode: ThemeMode): "dark" | "light" {
  if (mode === "system") {
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }
  return mode;
}

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function renderSwitch(id: string, checked: boolean, ariaLabel: string): string {
  return `<button type="button" class="m3-switch" data-switch="${id}" role="switch" aria-checked="${checked}" aria-label="${escapeHtml(ariaLabel)}">
    <span class="m3-switch-thumb"><span class="m3-switch-check">${ICONS.check}</span></span>
  </button>`;
}

async function runAction(label: string, fn: () => Promise<void>): Promise<void> {
  try {
    await fn();
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    logEvent(`Error en ${label}`, { error: msg });
    showToast(`${label}: ${msg}`, true);
  }
}

async function refreshAll(forceRefresh = false): Promise<void> {
  const [conn, state, profiles] = await Promise.all([
    api.getConnectionInfo(),
    api.getState(forceRefresh),
    api.listProfiles(),
  ]);
  ui.conn = conn;
  ui.deviceState = state;
  rememberAmbientLevel(state.noise_control);
  ui.profiles = profiles;
  render();
}

function applyNoiseMode(mode: NoiseControlMode): Promise<void> {
  return runAction("Control de ruido", async () => {
    const current = ui.deviceState?.noise_control ?? {
      mode: "noise_cancelling",
      ambient_level: ui.lastAmbientLevel,
      focus_on_voice: false,
      auto_ambient: false,
      adaptive_sensitivity: "standard",
    };
    const next = {
      ...current,
      mode,
      ambient_level: mode === "ambient" ? Math.max(1, current.ambient_level || ui.lastAmbientLevel) : 0,
    };
    const updated = await api.setNoiseControl(next);
    rememberAmbientLevel(updated);
    if (ui.deviceState) ui.deviceState.noise_control = updated;
    const names: Record<NoiseControlMode, string> = {
      noise_cancelling: "ANC",
      ambient: `Sonido Ambiente (${updated.ambient_level}/20)`,
      off: "Apagado",
    };
    logEvent(`Control de ruido → ${names[updated.mode]}`, updated);
    if (updated.mode !== mode) {
      showToast(
        `Los auriculares mantuvieron ${names[updated.mode]} (verifica llevarlos puestos o revisa Monitor IPC)`,
        true
      );
    }
    render();
  });
}

function renderNoiseView(st: DeviceState): string {
  const nc = st.noise_control ?? {
    mode: "noise_cancelling" as NoiseControlMode,
    ambient_level: ui.lastAmbientLevel,
    focus_on_voice: false,
    auto_ambient: false,
    adaptive_sensitivity: "standard" as AdaptiveSensitivity,
  };
  const dsee = st.dsee ?? "off";
  const stc = st.speak_to_chat ?? {
    enabled: false,
    sensitivity: "auto" as SpeakToChatSensitivity,
    timeout: "standard" as SpeakToChatTimeout,
  };
  const isAmb = nc.mode === "ambient";
  const displayAmb = nc.ambient_level >= 1 && nc.ambient_level <= 20 ? nc.ambient_level : ui.lastAmbientLevel;

  return `
    ${ui.profiles.length > 0 ? `
      <section aria-label="Perfiles rápidos" class="quick-profiles-bar">
        ${ui.profiles.map((p) => `
          <button type="button" class="quick-profile-pill state-layer"
                  data-apply-profile="${escapeHtml(p.name)}"
                  title="${escapeHtml(p.description || "Aplicar perfil")}">
            ${escapeHtml(p.name)}
          </button>`).join("")}
      </section>` : ""}

    <section class="card">
      <div class="card-head">
        <div>
          <h2 class="card-title">Control de Ruido</h2>
          <p class="card-desc">Elige qué quieres escuchar de tu entorno · teclas 1, 2 y 3</p>
        </div>
      </div>

      <div class="segmented" role="radiogroup" aria-label="Modo de control de ruido">
        <button type="button" class="seg-btn state-layer ${nc.mode === "noise_cancelling" ? "active" : ""}" data-nc-mode="noise_cancelling">
          ${nc.mode === "noise_cancelling" ? ICONS.check : ""} <span>ANC</span>
        </button>
        <button type="button" class="seg-btn state-layer ${nc.mode === "ambient" ? "active" : ""}" data-nc-mode="ambient">
          ${nc.mode === "ambient" ? ICONS.check : ""} <span>Sonido Ambiente</span>
        </button>
        <button type="button" class="seg-btn state-layer ${nc.mode === "off" ? "active" : ""}" data-nc-mode="off">
          ${nc.mode === "off" ? ICONS.check : ""} <span>Apagado</span>
        </button>
      </div>

      <div class="subcard ${isAmb ? "" : "hidden"}">
        <div class="meta-row">
          <div>
            <div style="font-weight:600; font-size:14px;">Nivel de Sonido Ambiente</div>
            <div class="muted" style="font-size:13px;">Transparencia de 1 a 20</div>
          </div>
          <span class="pill pill-primary mono tabular" id="ambient-readout">${displayAmb} / 20</span>
        </div>

        <input id="ambient-slider" type="range" min="1" max="20" value="${displayAmb}"
               aria-label="Nivel de sonido ambiente" class="m3-slider" />

        <div class="grid-2">
          <div class="subrow">
            <div>
              <div style="font-weight:600; font-size:13px;">Enfoque en Voz</div>
              <div class="muted" style="font-size:13px;">Prioriza voces humanas</div>
            </div>
            ${renderSwitch("focus_on_voice", nc.focus_on_voice, "Enfoque en Voz")}
          </div>
          <div class="subrow">
            <div>
              <div style="font-weight:600; font-size:13px;">Auto Ambient</div>
              <div class="muted" style="font-size:13px;">Se ajusta según tu entorno</div>
            </div>
            ${renderSwitch("auto_ambient", nc.auto_ambient, "Auto Ambient")}
          </div>
        </div>

        ${nc.auto_ambient ? `
          <div class="meta-row" style="flex-wrap:wrap; padding-top:4px;">
            <span class="muted" style="font-size:13px; font-weight:500;">Sensibilidad adaptativa</span>
            <div class="chips">
              ${([["standard", "Estándar"], ["high", "Alta"], ["low", "Baja"]] as const).map(([v, lbl]) => `
                <button type="button" class="chip state-layer ${nc.adaptive_sensitivity === v ? "active" : ""}" data-adapt-sens="${v}">
                  ${nc.adaptive_sensitivity === v ? ICONS.check : ""} ${lbl}
                </button>`).join("")}
            </div>
          </div>` : ""}
      </div>
    </section>

    <div class="grid-2">
      <section class="card" style="justify-content:space-between;">
        <div class="card-head">
          <div>
            <h3 class="card-title">DSEE Extreme</h3>
            <p class="card-desc">Escalado de audio con IA en tiempo real.</p>
          </div>
          ${renderSwitch("dsee", dsee === "auto", "DSEE Extreme")}
        </div>
        <div>
          <span class="pill ${dsee === "auto" ? "pill-tertiary" : "pill-muted"}">
            ${dsee === "auto" ? "Auto (Activo)" : "Desactivado"}
          </span>
        </div>
      </section>

      <section class="card">
        <div class="card-head">
          <div>
            <h3 class="card-title">Speak-to-Chat</h3>
            <p class="card-desc">Pausa y activa ambiente al hablar.</p>
          </div>
          ${renderSwitch("stc_enabled", stc.enabled, "Speak-to-Chat")}
        </div>
        <div class="grid-2">
          <label style="display:flex; flex-direction:column; gap:5px; font-size:13px;" class="muted">
            Sensibilidad
            <select id="stc-sens" class="select">
              <option value="auto" ${stc.sensitivity === "auto" ? "selected" : ""}>Auto</option>
              <option value="high" ${stc.sensitivity === "high" ? "selected" : ""}>Alta</option>
              <option value="low" ${stc.sensitivity === "low" ? "selected" : ""}>Baja</option>
            </select>
          </label>
          <label style="display:flex; flex-direction:column; gap:5px; font-size:13px;" class="muted">
            Cierre
            <select id="stc-timeout" class="select">
              <option value="short" ${stc.timeout === "short" ? "selected" : ""}>Corto (~5s)</option>
              <option value="standard" ${stc.timeout === "standard" ? "selected" : ""}>Estándar (~15s)</option>
              <option value="long" ${stc.timeout === "long" ? "selected" : ""}>Largo (~30s)</option>
              <option value="off" ${stc.timeout === "off" ? "selected" : ""}>Manual</option>
            </select>
          </label>
        </div>
      </section>
    </div>`;
}

function renderEqView(st: DeviceState): string {
  const eq = st.eq ?? { preset: "custom" as EqPresetId, bands_db: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] };
  const bands = eq.bands_db.length === 10 ? eq.bands_db : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
  const editable = isEditablePreset(eq.preset);

  return `
    <section class="card">
      <div class="card-head">
        <div>
          <h2 class="card-title">${escapeHtml(formatEqPresetLabel(eq.preset))}</h2>
          <p class="card-desc">
            ${editable
              ? "Preset editable · ajusta las 10 bandas (-6 a +6 dB)."
              : "Preset fijo · selecciona Custom, Custom 1 o Custom 2 para editar."}
          </p>
        </div>
        ${editable ? `<button type="button" id="eq-flat-btn" class="btn btn-tonal state-layer">Restablecer 0 dB</button>` : ""}
      </div>

      <div id="eq-svg-host" class="eq-svg-box">${buildEqCurveSvg(bands)}</div>

      <div class="eq-faders-scroll">
        <div class="eq-faders-grid">
          ${bands.map((db, i) => `
            <div class="eq-band-col">
              <span id="eq-val-${i}" class="mono tabular" style="font-size:13px; font-weight:700; color:${editable ? "var(--md-primary)" : "var(--md-on-surface-variant)"};">
                ${db > 0 ? `+${db}` : db}
              </span>
              <div class="eq-fader-wrap">
                <input type="range" min="-6" max="6" step="1" value="${db}"
                       aria-label="Banda ${EQ_BAND_LABELS[i]} Hz"
                       data-eq-band="${i}" ${editable ? "" : "disabled"} class="eq-vertical" />
              </div>
              <span class="mono muted" style="font-size:12px;">${EQ_BAND_LABELS[i]}</span>
            </div>`).join("")}
        </div>
      </div>

      <div style="display:flex; flex-direction:column; gap:8px; padding-top:4px;">
        <span class="muted" style="font-size:13px; font-weight:600;">Presets</span>
        <div class="chips">
          ${EQ_PRESET_CATALOG.map((p) => `
            <button type="button" class="chip state-layer ${p.id === eq.preset ? "active" : ""}" data-eq-preset="${p.id}">
              ${p.id === eq.preset ? ICONS.check : ""} ${p.label}${p.editable ? " ✎" : ""}
            </button>`).join("")}
        </div>
      </div>
    </section>`;
}

function renderProfilesView(st: DeviceState): string {
  const previewJson = JSON.stringify(
    {
      schema_version: 1,
      name: "estado_actual",
      noise_control: st.noise_control,
      eq: st.eq,
      dsee: st.dsee,
      speak_to_chat: st.speak_to_chat,
      system: st.system,
      multipoint_enabled: st.multipoint?.enabled ?? null,
    },
    null,
    2
  );

  return `
    <div class="grid-profiles">
      <div style="display:flex; flex-direction:column; gap:12px;">
        ${ui.profiles.length === 0
          ? `<section class="card card-compact"><p class="card-desc">Aún no hay perfiles guardados. Crea el primero desde el panel derecho para tener acceso rápido en un toque.</p></section>`
          : ui.profiles.map((p) => `
            <section class="card card-compact">
              <div class="card-head" style="align-items:center;">
                <div style="min-width:0;">
                  <div class="card-title" style="font-size:15px;">${escapeHtml(p.name)}</div>
                  <p class="card-desc">${escapeHtml(p.description || "Perfil guardado")}</p>
                </div>
                <div style="display:flex; gap:8px;">
                  <button type="button" class="btn btn-primary state-layer" data-apply-profile="${escapeHtml(p.name)}">Aplicar</button>
                  <button type="button" class="btn btn-danger state-layer" data-delete-profile="${escapeHtml(p.name)}">Eliminar</button>
                </div>
              </div>
            </section>`).join("")}
      </div>

      <div style="display:flex; flex-direction:column; gap:14px;">
        <section class="card card-compact">
          <h3 class="card-title" style="font-size:15px;">Guardar perfil actual</h3>
          <input id="prof-name" class="input" placeholder="Nombre (ej. lectura_noche)" />
          <input id="prof-desc" class="input" placeholder="Descripción opcional" />
          <button type="button" id="prof-save-btn" class="btn btn-fab state-layer">Guardar perfil</button>
        </section>

        <section class="card card-compact" style="gap:8px;">
          <details class="m3-details">
            <summary>Importar perfil desde JSON</summary>
            <div style="display:flex; flex-direction:column; gap:10px; padding-top:8px;">
              <textarea id="prof-import-json" class="input mono" rows="4" placeholder='{"schema_version":1,"name":"viaje","dsee":"auto"}'></textarea>
              <button type="button" id="prof-import-btn" class="btn btn-tonal state-layer">Validar e importar</button>
            </div>
          </details>
        </section>

        <section class="card card-compact" style="gap:8px;">
          <details class="m3-details">
            <summary>Ver código del perfil (JSON)</summary>
            <div style="display:flex; flex-direction:column; gap:10px; padding-top:8px;">
              <button type="button" id="prof-copy-btn" class="btn btn-outlined state-layer" style="align-self:flex-start;">Copiar JSON</button>
              <pre class="log-pre mono">${escapeHtml(previewJson)}</pre>
            </div>
          </details>
        </section>
      </div>
    </div>`;
}

function renderSystemView(st: DeviceState): string {
  const sys = st.system ?? {
    pause_when_taken_off: null,
    auto_power_off: null,
    touch_panel_enabled: null,
    sidetone_enabled: null,
  };
  const mp = st.multipoint ?? { enabled: null, devices: [] };

  return `
    <div class="grid-2">
      <section class="card">
        <h2 class="card-title">Ajustes del Sistema</h2>
        <div class="setting-row">
          <div>
            <div style="font-weight:600; font-size:13px;">Pausa al quitarse los auriculares</div>
            <div class="muted" style="font-size:13px;">Detección de uso</div>
          </div>
          ${renderSwitch("wear_pause", Boolean(sys.pause_when_taken_off), "Pausa al quitarse los auriculares")}
        </div>

        <div class="setting-row">
          <div>
            <div style="font-weight:600; font-size:13px;">Panel táctil derecho</div>
            <div class="muted" style="font-size:13px;">Gestos y volumen</div>
          </div>
          ${renderSwitch("touch_panel", Boolean(sys.touch_panel_enabled), "Panel táctil derecho")}
        </div>

        <div class="setting-row">
          <div>
            <div style="font-weight:600; font-size:13px;">Sidetone en llamadas</div>
            <div class="muted" style="font-size:13px;">Retorno de voz propio</div>
          </div>
          ${renderSwitch("sidetone", Boolean(sys.sidetone_enabled), "Sidetone en llamadas")}
        </div>

        <div class="setting-row" style="flex-direction:column; align-items:stretch; gap:8px;">
          <label for="auto-power-off" style="font-weight:600; font-size:13px;">Apagado automático</label>
          <select id="auto-power-off" class="select">
            ${([
              ["off", "Desactivado"],
              ["when_taken_off", "Al quitarse los auriculares"],
              ["after5_min", "5 minutos"],
              ["after30_min", "30 minutos"],
              ["after1_hour", "1 hora"],
              ["after3_hours", "3 horas"],
            ] as const).map(([v, l]) => `<option value="${v}" ${sys.auto_power_off === v ? "selected" : ""}>${l}</option>`).join("")}
          </select>
        </div>
      </section>

      <section class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">Multipoint</h2>
            <p class="card-desc">Usa 2 dispositivos a la vez</p>
          </div>
          ${renderSwitch("multipoint_enabled", Boolean(mp.enabled), "Multipoint")}
        </div>

        <div style="display:flex; flex-direction:column; gap:10px; opacity:${mp.enabled ? 1 : 0.5};">
          ${mp.devices.map((d) => `
            <div class="setting-row ${d.active_playback ? "active-host" : ""}" style="flex-wrap:wrap;">
              <div style="min-width:0;">
                <div style="display:flex; align-items:center; gap:8px; flex-wrap:wrap;">
                  <span style="font-weight:600; font-size:13px;">${escapeHtml(d.name)}</span>
                  ${d.active_playback ? `<span class="pill" style="background:var(--md-primary); color:var(--md-on-primary); padding:2px 10px; font-size:12px;">Activo</span>` : ""}
                </div>
                <div class="mono" style="font-size:12px; opacity:0.82; margin-top:2px;">
                  ${escapeHtml(d.address)} · ${d.connected ? "Conectado" : "Emparejado"}
                </div>
              </div>
              <div style="display:flex; gap:6px;">
                ${!d.active_playback ? `<button type="button" class="btn btn-primary state-layer" data-mp-switch="${escapeHtml(d.address)}">Activar</button>` : ""}
                ${d.connected ? `<button type="button" class="btn btn-outlined state-layer" style="color:inherit;" data-mp-disconnect="${escapeHtml(d.address)}">Desconectar</button>` : ""}
              </div>
            </div>`).join("")}
        </div>
      </section>
    </div>`;
}

function renderMonitorView(): string {
  return `
    <section class="card">
      <div class="card-head">
        <div>
          <h2 class="card-title">Conexión Bluetooth y Transporte</h2>
          <p class="card-desc">Activo: <strong class="mono">${escapeHtml(ui.conn.backend_kind)}</strong> · ${escapeHtml(ui.conn.target_label)}</p>
        </div>
        <div style="display:flex; gap:8px; flex-wrap:wrap;">
          <button type="button" id="btn-scan-bt" class="btn btn-outlined state-layer">Escanear Bluetooth</button>
          <button type="button" id="btn-conn-daemon" class="btn btn-tonal state-layer">Conectar a xm6d</button>
          <button type="button" id="btn-conn-direct" class="btn btn-outlined state-layer">RFCOMM Directo</button>
          <button type="button" id="btn-conn-mock" class="btn btn-primary state-layer">Simulador</button>
        </div>
      </div>

      ${ui.discovered.length > 0 ? `
        <div style="display:flex; flex-direction:column; gap:8px;">
          ${ui.discovered.map((d) => `
            <div class="setting-row" style="flex-wrap:wrap;">
              <div>
                <div style="font-weight:600; font-size:13px;">${escapeHtml(d.name)}</div>
                <div class="mono muted" style="font-size:12px;">
                  ${escapeHtml(d.address)} · ${d.supports_mdr_v2 ? "MDR v2 (XM6)" : d.supports_mdr_v1 ? "MDR v1" : "Otro"}
                </div>
              </div>
              <button type="button" class="btn btn-tonal state-layer" data-connect-mac="${escapeHtml(d.address)}">Conectar</button>
            </div>`).join("")}
        </div>` : ""}
    </section>

    <div class="grid-2">
      <section class="card">
        <div class="card-head">
          <div>
            <h3 class="card-title">Eventos en Vivo (IPC v1 / FFI v1)</h3>
            <p class="card-desc">Trazas emitidas por cada interacción.</p>
          </div>
          <button type="button" id="btn-refresh-state" class="btn btn-tertiary state-layer">Refrescar estado</button>
        </div>
        <div style="display:flex; flex-direction:column; gap:8px;">
          ${ui.events.length === 0
            ? `<p class="card-desc">Aún no se han registrado eventos en esta sesión.</p>`
            : ui.events.slice(0, 12).map((ev) => `
              <div class="setting-row" style="flex-direction:column; align-items:stretch; gap:4px;">
                <div class="meta-row" style="font-size:13px;">
                  <strong>${escapeHtml(ev.summary)}</strong>
                  <span class="mono tabular muted" style="font-size:12px;">${ev.ts}</span>
                </div>
                <div class="mono muted" style="font-size:12px; word-break:break-all;">
                  ${escapeHtml(ev.raw_json)}
                </div>
              </div>`).join("")}
        </div>
      </section>

      <section class="card">
        <h3 class="card-title">Registro de Protocolo (Hex)</h3>
        <pre class="log-pre mono">${escapeHtml(ui.conn.protocol_log_tail.join("\n") || "Sin tramas registradas.")}</pre>
      </section>
    </div>`;
}

function render(): void {
  const root = document.getElementById("root");
  if (!root) return;

  const tabs = visibleTabs();
  if (!tabs.some((t) => t.id === ui.tab)) {
    ui.tab = "noise";
  }

  const activeTab = tabs.find((t) => t.id === ui.tab) ?? tabs[0];
  const st = ui.deviceState;
  const bat = st?.battery;
  const nc = st?.noise_control;
  const batFillWidth = bat ? Math.max(1, Math.round((bat.level / 100) * 14)) : 0;

  const modePill = !nc
    ? `<span class="pill pill-muted">Sin datos</span>`
    : nc.mode === "noise_cancelling"
      ? `<span class="pill pill-primary">ANC</span>`
      : nc.mode === "ambient"
        ? `<span class="pill pill-tertiary">Ambiente ${nc.ambient_level}/20</span>`
        : `<span class="pill pill-muted">Ruido Off</span>`;

  let bodyHtml = `<section class="card"><p class="card-desc">Inicializando conexión con Sony WH-1000XM6...</p></section>`;
  if (st) {
    if (ui.tab === "noise") bodyHtml = renderNoiseView(st);
    else if (ui.tab === "eq") bodyHtml = renderEqView(st);
    else if (ui.tab === "profiles") bodyHtml = renderProfilesView(st);
    else if (ui.tab === "system") bodyHtml = renderSystemView(st);
    else bodyHtml = renderMonitorView();
  }

  const isMock = ui.conn.backend_kind === "mock";
  const connDotClass = !ui.conn.connected ? "dot-off" : isMock ? "dot-sim" : "dot-ok";
  const connStatusLabel = !ui.conn.connected
    ? "Desconectado"
    : isMock
      ? "Modo simulador"
      : ui.conn.backend_kind === "direct"
        ? "Bluetooth directo"
        : "Conectado · xm6d";

  const simBannerHtml = isMock
    ? `
      <div class="sim-banner" role="status">
        <div class="sim-banner-text">
          <span class="dot dot-sim"></span>
          <span><strong>Modo simulador activo:</strong> los cambios no se envían a tus auriculares todavía.</span>
        </div>
        <div class="sim-banner-actions">
          <button type="button" id="btn-banner-connect-bt" class="btn btn-primary state-layer" style="padding:0 14px;">Conectar Bluetooth</button>
          <button type="button" id="btn-banner-connect-daemon" class="btn btn-outlined state-layer" style="padding:0 12px;">Usar xm6d</button>
        </div>
      </div>`
    : "";

  const firstProfile = ui.profiles[0];

  root.innerHTML = `
    <div class="xm6-app" data-theme="${resolveTheme(ui.themeMode)}" data-seed="${ui.seed}">
      <aside class="sidebar">
        <div>
          <div class="brand-card">
            <div class="brand-icon">${ICONS.headset}</div>
            <div style="min-width:0;">
              <div class="brand-title">${escapeHtml(st?.info.model_name ?? "WH-1000XM6")}</div>
              <div class="brand-sub">
                <span class="dot ${connDotClass}"></span>
                <span>${connStatusLabel}</span>
              </div>
            </div>
          </div>

          <nav class="nav-list" aria-label="Secciones">
            ${tabs.map((t) => `
              <button type="button" class="nav-item state-layer ${t.id === ui.tab ? "active" : ""}" data-tab="${t.id}">
                ${ICONS[t.id]} <span>${t.label}</span>
              </button>`).join("")}
          </nav>
        </div>

        <div class="sidebar-bottom">
          <div class="sidebar-card">
            <div class="meta-row">
              <span>Color</span>
              <div style="display:flex; gap:6px; align-items:center;">
                ${([
                  ["champagne", "#d8a86c", "Sony Champagne"],
                  ["indigo", "#5b73b8", "Indigo Pixel"],
                  ["teal", "#26a69a", "Teal Audio"],
                  ["sage", "#6fa363", "Sage Green"],
                ] as const).map(([s, hex, title]) => `
                  <button type="button" class="seed-dot ${ui.seed === s ? "active" : ""}" data-seed="${s}" title="${title}" aria-label="${title}" style="background:${hex};"></button>`).join("")}
              </div>
            </div>
            <div class="meta-row">
              <span>Tema</span>
              <div class="theme-pill-group">
                ${([["dark", "Osc"], ["light", "Cla"], ["system", "Sis"]] as const).map(([m, lbl]) => `
                  <button type="button" class="theme-pill-btn ${ui.themeMode === m ? "active" : ""}" data-theme-mode="${m}">${lbl}</button>`).join("")}
              </div>
            </div>
          </div>

          <button type="button" id="btn-dev-toggle" class="dev-toggle-btn state-layer" aria-pressed="${ui.devMode}">
            ${ui.devMode ? "Ocultar" : "Mostrar"} opciones de desarrollador
          </button>

          <div class="sidebar-card ${ui.devMode ? "" : "hidden"}">
            <div class="meta-row">
              <span>Firmware</span>
              <span class="mono tabular" style="color:var(--md-on-surface);">${escapeHtml(st?.info.firmware_version ?? "N/D")}</span>
            </div>
            <div class="meta-row">
              <span>Transporte</span>
              <span class="mono" style="color:var(--md-primary);">${escapeHtml(ui.conn.backend_kind.toUpperCase())}</span>
            </div>
            <div class="meta-row">
              <span>Guardia</span>
              <span style="color:var(--md-ok); font-weight:600;">Activa</span>
            </div>
          </div>
        </div>
      </aside>

      <div class="main-col">
        <header class="top-bar">
          <div style="min-width:0;">
            <div class="top-title-group">
              <h1 class="top-title">${activeTab.title}</h1>
              ${modePill}
            </div>
            <p class="top-sub">${activeTab.subtitle}</p>
          </div>

          <div class="top-actions">
            ${bat ? `
              <div class="battery-chip" title="Nivel de batería del auricular">
                <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                  <rect x="2" y="7" width="18" height="10" rx="2" fill="none" stroke="currentColor" stroke-width="2"/>
                  <rect x="4" y="9" width="${batFillWidth}" height="6" rx="1"/>
                  <rect x="20" y="10" width="2" height="4" rx="1"/>
                </svg>
                <span class="mono tabular">${bat.level}%</span>
                <span>${bat.charging ? "· Cargando" : "· Batería"}</span>
              </div>` : ""}

            <button type="button" id="btn-quick-popover" class="quick-btn state-layer" aria-expanded="${ui.quickOpen}">
              <span class="dot ${connDotClass}"></span>
              <span>Acceso rápido</span>
            </button>
          </div>
        </header>

        <div id="quick-popover" class="quick-popover ${ui.quickOpen ? "" : "hidden"}">
          <div class="meta-row">
            <div>
              <div style="font-weight:700; font-size:14px;">${escapeHtml(st?.info.model_name ?? "WH-1000XM6")}</div>
              <div class="muted" style="font-size:12px;">${connStatusLabel}</div>
            </div>
            ${bat ? `<span class="pill pill-ok mono tabular">${bat.level}%${bat.charging ? " ⚡" : ""}</span>` : ""}
          </div>

          <div class="quick-grid-3">
            <button type="button" class="btn btn-tonal state-layer" style="padding:0 8px;" data-quick-mode="noise_cancelling">ANC</button>
            <button type="button" class="btn btn-tonal state-layer" style="padding:0 8px;" data-quick-mode="ambient">Ambiente</button>
            <button type="button" class="btn btn-outlined state-layer" style="padding:0 8px;" data-quick-mode="off">Off</button>
          </div>

          ${firstProfile ? `
            <button type="button" class="btn btn-fab state-layer" style="justify-content:flex-start; padding:0 14px;" data-apply-profile="${escapeHtml(firstProfile.name)}">
              Aplicar perfil: ${escapeHtml(firstProfile.name)}
            </button>` : ""}

          <div style="display:flex; flex-direction:column; gap:6px; border-top:1px solid var(--md-outline-variant); padding-top:10px;">
            <span class="muted" style="font-size:12px; font-weight:600;">Conexión Bluetooth</span>
            <div style="display:flex; gap:6px; flex-wrap:wrap;">
              <button type="button" class="btn ${ui.conn.backend_kind === "daemon" ? "btn-primary" : "btn-outlined"} state-layer" style="flex:1; padding:0 10px;" data-quick-conn="daemon">xm6d</button>
              <button type="button" class="btn ${ui.conn.backend_kind === "direct" ? "btn-primary" : "btn-outlined"} state-layer" style="flex:1; padding:0 10px;" data-quick-conn="direct">Bluetooth</button>
              <button type="button" class="btn ${ui.conn.backend_kind === "mock" ? "btn-primary" : "btn-outlined"} state-layer" style="flex:1; padding:0 10px;" data-quick-conn="mock">Sim</button>
            </div>
            <button type="button" id="btn-quick-dev" class="dev-toggle-btn state-layer" style="padding:4px 8px;">
              ${ui.devMode ? "Ocultar" : "Mostrar"} opciones de desarrollador
            </button>
          </div>
        </div>

        <main class="content">${simBannerHtml}${bodyHtml}</main>

        <nav class="bottom-nav" aria-label="Navegación móvil" style="grid-template-columns: repeat(${tabs.length}, minmax(0, 1fr));">
          ${tabs.map((t) => `
            <button type="button" class="bottom-nav-btn ${t.id === ui.tab ? "active" : ""}" data-tab="${t.id}">
              <span class="bottom-nav-pill">${ICONS[t.id]}</span>
              <span>${t.short}</span>
            </button>`).join("")}
        </nav>
      </div>

      <div id="toast-host">${ui.toast ? `<div class="toast ${ui.toast.isError ? "error" : ""}">${escapeHtml(ui.toast.text)}</div>` : ""}</div>
    </div>`;

  bindDomEvents();
}

function toggleDevMode(): void {
  ui.devMode = !ui.devMode;
  localStorage.setItem("xm6_dev", String(ui.devMode));
  if (!ui.devMode && ui.tab === "monitor") {
    ui.tab = "noise";
  }
  render();
}

function bindDomEvents(): void {
  document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((btn) => {
    btn.onclick = () => {
      ui.tab = btn.dataset.tab as TabId;
      ui.quickOpen = false;
      render();
      if (ui.tab === "monitor") {
        void runAction("Actualizar monitor", async () => {
          ui.conn = await api.getConnectionInfo();
          if (ui.tab === "monitor") render();
        });
      }
    };
  });

  document.querySelectorAll<HTMLButtonElement>("button[data-seed]").forEach((btn) => {
    btn.onclick = () => {
      ui.seed = btn.dataset.seed as ColorSeed;
      localStorage.setItem("xm6_seed", ui.seed);
      render();
    };
  });

  document.querySelectorAll<HTMLButtonElement>("[data-theme-mode]").forEach((btn) => {
    btn.onclick = () => {
      ui.themeMode = btn.dataset.themeMode as ThemeMode;
      localStorage.setItem("xm6_theme", ui.themeMode);
      render();
    };
  });

  const devBtn = document.getElementById("btn-dev-toggle");
  if (devBtn) devBtn.onclick = toggleDevMode;

  const quickDevBtn = document.getElementById("btn-quick-dev");
  if (quickDevBtn) {
    quickDevBtn.onclick = () => {
      ui.quickOpen = false;
      toggleDevMode();
    };
  }

  const quickBtn = document.getElementById("btn-quick-popover");
  if (quickBtn) {
    quickBtn.onclick = () => {
      ui.quickOpen = !ui.quickOpen;
      render();
    };
  }

  document.querySelectorAll<HTMLButtonElement>("[data-quick-mode]").forEach((btn) => {
    btn.onclick = () => {
      ui.quickOpen = false;
      void applyNoiseMode(btn.dataset.quickMode as NoiseControlMode);
    };
  });

  document.querySelectorAll<HTMLButtonElement>("[data-quick-conn]").forEach((btn) => {
    btn.onclick = () => {
      const kind = btn.dataset.quickConn;
      ui.quickOpen = false;
      if (kind === "daemon") {
        void runAction("Conectar a xm6d", async () => {
          ui.deviceState = await api.connectDaemon();
          rememberAmbientLevel(ui.deviceState.noise_control);
          ui.conn = await api.getConnectionInfo();
          render();
          showToast("Conectado al daemon compartido xm6d");
        });
      } else if (kind === "direct") {
        void runAction("Conectar RFCOMM directo", async () => {
          ui.deviceState = await api.connectDirect();
          rememberAmbientLevel(ui.deviceState.noise_control);
          ui.conn = await api.getConnectionInfo();
          render();
          showToast("Conectado directamente por Bluetooth RFCOMM");
        });
      } else if (kind === "mock") {
        void runAction("Modo Simulador", async () => {
          ui.deviceState = await api.connectMock();
          rememberAmbientLevel(ui.deviceState.noise_control);
          ui.conn = await api.getConnectionInfo();
          render();
          showToast("Conectado al simulador WH-1000XM6");
        });
      }
    };
  });

  const bannerBt = document.getElementById("btn-banner-connect-bt");
  if (bannerBt) {
    bannerBt.onclick = () =>
      runAction("Conectar Bluetooth", async () => {
        ui.deviceState = await api.connectDirect();
        rememberAmbientLevel(ui.deviceState.noise_control);
        ui.conn = await api.getConnectionInfo();
        render();
        showToast("Conectado a tus WH-1000XM6 por Bluetooth");
      });
  }

  const bannerDaemon = document.getElementById("btn-banner-connect-daemon");
  if (bannerDaemon) {
    bannerDaemon.onclick = () =>
      runAction("Conectar a xm6d", async () => {
        ui.deviceState = await api.connectDaemon();
        rememberAmbientLevel(ui.deviceState.noise_control);
        ui.conn = await api.getConnectionInfo();
        render();
        showToast("Conectado al daemon compartido xm6d");
      });
  }

  // Control de ruido
  document.querySelectorAll<HTMLButtonElement>("[data-nc-mode]").forEach((btn) => {
    btn.onclick = () => {
      void applyNoiseMode(btn.dataset.ncMode as NoiseControlMode);
    };
  });

  const ambSlider = document.getElementById("ambient-slider") as HTMLInputElement | null;
  if (ambSlider) {
    ambSlider.oninput = () => {
      const readout = document.getElementById("ambient-readout");
      if (readout) readout.textContent = `${ambSlider.value} / 20`;
    };
    ambSlider.onchange = () =>
      runAction("Nivel Sonido Ambiente", async () => {
        const current = ui.deviceState?.noise_control ?? {
          mode: "ambient",
          ambient_level: ui.lastAmbientLevel,
          focus_on_voice: false,
          auto_ambient: false,
          adaptive_sensitivity: "standard",
        };
        const updated = await api.setNoiseControl({
          ...current,
          mode: "ambient",
          ambient_level: Number(ambSlider.value),
        });
        rememberAmbientLevel(updated);
        if (ui.deviceState) ui.deviceState.noise_control = updated;
        logEvent(`Sonido Ambiente → ${updated.ambient_level}/20`, updated);
        render();
      });
  }

  document.querySelectorAll<HTMLButtonElement>("[data-adapt-sens]").forEach((btn) => {
    btn.onclick = () =>
      runAction("Sensibilidad adaptativa", async () => {
        if (!ui.deviceState?.noise_control) return;
        const updated = await api.setNoiseControl({
          ...ui.deviceState.noise_control,
          mode: "ambient",
          ambient_level: Math.max(1, ui.deviceState.noise_control.ambient_level || ui.lastAmbientLevel),
          adaptive_sensitivity: btn.dataset.adaptSens as AdaptiveSensitivity,
        });
        rememberAmbientLevel(updated);
        ui.deviceState.noise_control = updated;
        logEvent(`Sensibilidad adaptativa → ${updated.adaptive_sensitivity}`, updated);
        render();
      });
  });

  // Switches M3
  document.querySelectorAll<HTMLButtonElement>("[data-switch]").forEach((btn) => {
    btn.onclick = () => {
      const id = btn.dataset.switch;
      const st = ui.deviceState;
      if (!st) return;

      if (id === "focus_on_voice" || id === "auto_ambient") {
        void runAction(id, async () => {
          const nc = st.noise_control ?? {
            mode: "ambient",
            ambient_level: ui.lastAmbientLevel,
            focus_on_voice: false,
            auto_ambient: false,
            adaptive_sensitivity: "standard",
          };
          const updated = await api.setNoiseControl({
            ...nc,
            mode: "ambient",
            ambient_level: Math.max(1, nc.ambient_level || ui.lastAmbientLevel),
            [id]: !nc[id],
          });
          rememberAmbientLevel(updated);
          st.noise_control = updated;
          logEvent(`${id} → ${updated[id]}`, updated);
          render();
        });
      } else if (id === "dsee") {
        void runAction("DSEE Extreme", async () => {
          const updated = await api.setDsee(st.dsee === "auto" ? "off" : "auto");
          st.dsee = updated;
          logEvent(`DSEE Extreme → ${updated}`, { dsee: updated });
          render();
        });
      } else if (id === "stc_enabled") {
        void runAction("Speak-to-Chat", async () => {
          const cur = st.speak_to_chat ?? { enabled: false, sensitivity: "auto", timeout: "standard" };
          const updated = await api.setSpeakToChat({ ...cur, enabled: !cur.enabled });
          st.speak_to_chat = updated;
          logEvent(`Speak-to-Chat → ${updated.enabled ? "activo" : "desactivado"}`, updated);
          render();
        });
      } else if (id === "wear_pause") {
        void runAction("Pausa al quitarse", async () => {
          st.system = await api.setPauseWhenTakenOff(!st.system?.pause_when_taken_off);
          logEvent("Pausa al quitarse actualizada", st.system);
          render();
        });
      } else if (id === "touch_panel") {
        void runAction("Panel táctil", async () => {
          st.system = await api.setTouchPanel(!st.system?.touch_panel_enabled);
          logEvent("Panel táctil actualizado", st.system);
          render();
        });
      } else if (id === "sidetone") {
        void runAction("Sidetone", async () => {
          st.system = await api.setSidetone(!st.system?.sidetone_enabled);
          logEvent("Sidetone actualizado", st.system);
          render();
        });
      } else if (id === "multipoint_enabled") {
        void runAction("Multipoint", async () => {
          st.multipoint = await api.setMultipointEnabled(!st.multipoint?.enabled);
          logEvent("Multipoint actualizado", st.multipoint);
          render();
        });
      }
    };
  });

  // Selects Speak-to-Chat y Auto-Off
  const stcSens = document.getElementById("stc-sens") as HTMLSelectElement | null;
  if (stcSens) {
    stcSens.onchange = () =>
      runAction("Sensibilidad Speak-to-Chat", async () => {
        const cur = ui.deviceState?.speak_to_chat ?? { enabled: false, sensitivity: "auto", timeout: "standard" };
        const updated = await api.setSpeakToChat({ ...cur, sensitivity: stcSens.value as SpeakToChatSensitivity });
        if (ui.deviceState) ui.deviceState.speak_to_chat = updated;
        logEvent(`Speak-to-Chat sensibilidad → ${updated.sensitivity}`, updated);
        render();
      });
  }

  const stcTimeout = document.getElementById("stc-timeout") as HTMLSelectElement | null;
  if (stcTimeout) {
    stcTimeout.onchange = () =>
      runAction("Cierre Speak-to-Chat", async () => {
        const cur = ui.deviceState?.speak_to_chat ?? { enabled: false, sensitivity: "auto", timeout: "standard" };
        const updated = await api.setSpeakToChat({ ...cur, timeout: stcTimeout.value as SpeakToChatTimeout });
        if (ui.deviceState) ui.deviceState.speak_to_chat = updated;
        logEvent(`Speak-to-Chat cierre → ${updated.timeout}`, updated);
        render();
      });
  }

  const apoSel = document.getElementById("auto-power-off") as HTMLSelectElement | null;
  if (apoSel) {
    apoSel.onchange = () =>
      runAction("Apagado automático", async () => {
        const updated = await api.setAutoPowerOff(apoSel.value as AutoPowerOffTimeout);
        if (ui.deviceState) ui.deviceState.system = updated;
        logEvent(`Apagado automático → ${updated.auto_power_off}`, updated);
        render();
      });
  }

  // Ecualizador 10 bandas
  document.querySelectorAll<HTMLButtonElement>("[data-eq-preset]").forEach((btn) => {
    btn.onclick = () =>
      runAction("Preset EQ", async () => {
        window.clearTimeout(eqSendTimer);
        const updated = await api.setEqPreset(btn.dataset.eqPreset as EqPresetId);
        if (ui.deviceState) ui.deviceState.eq = updated;
        logEvent(`EQ preset → ${formatEqPresetLabel(updated.preset)}`, updated);
        render();
      });
  });

  document.querySelectorAll<HTMLInputElement>("[data-eq-band]").forEach((input) => {
    input.oninput = () => {
      if (!ui.deviceState?.eq || !isEditablePreset(ui.deviceState.eq.preset)) return;
      const idx = Number(input.dataset.eqBand);
      const val = Number(input.value);
      const bands = ui.deviceState.eq.bands_db.length === 10 ? [...ui.deviceState.eq.bands_db] : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
      bands[idx] = val;
      ui.deviceState.eq.bands_db = bands;
      const lbl = document.getElementById(`eq-val-${idx}`);
      if (lbl) lbl.textContent = val > 0 ? `+${val}` : String(val);
      const svgHost = document.getElementById("eq-svg-host");
      if (svgHost) svgHost.innerHTML = buildEqCurveSvg(bands);

      const targetPreset = ui.deviceState.eq.preset;
      window.clearTimeout(eqSendTimer);
      eqSendTimer = window.setTimeout(() => {
        void runAction("Bandas EQ", async () => {
          if (!ui.deviceState?.eq || ui.deviceState.eq.preset !== targetPreset || !isEditablePreset(targetPreset)) {
            return;
          }
          const latestBands = ui.deviceState.eq.bands_db.length === 10 ? [...ui.deviceState.eq.bands_db] : bands;
          const updated = await api.setEqBands(targetPreset, latestBands);
          ui.deviceState.eq = updated;
          logEvent(`EQ bandas (${formatEqPresetLabel(updated.preset)})`, updated);
        });
      }, 140);
    };
  });

  const flatBtn = document.getElementById("eq-flat-btn");
  if (flatBtn) {
    flatBtn.onclick = () =>
      runAction("Restablecer EQ", async () => {
        window.clearTimeout(eqSendTimer);
        if (!ui.deviceState?.eq || !isEditablePreset(ui.deviceState.eq.preset)) return;
        const updated = await api.setEqBands(ui.deviceState.eq.preset, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        ui.deviceState.eq = updated;
        logEvent(`EQ ${formatEqPresetLabel(updated.preset)} → plano (0 dB)`, updated);
        render();
      });
  }

  // Perfiles JSON (también en barra rápida y popover)
  document.querySelectorAll<HTMLButtonElement>("[data-apply-profile]").forEach((btn) => {
    btn.onclick = () =>
      runAction("Aplicar perfil", async () => {
        const name = btn.dataset.applyProfile!;
        ui.quickOpen = false;
        ui.deviceState = await api.applyProfile(name);
        rememberAmbientLevel(ui.deviceState.noise_control);
        logEvent(`Perfil '${name}' aplicado`, { name });
        render();
        showToast(`Perfil '${name}' aplicado`);
      });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-delete-profile]").forEach((btn) => {
    btn.onclick = () =>
      runAction("Eliminar perfil", async () => {
        const name = btn.dataset.deleteProfile!;
        await api.deleteProfile(name);
        ui.profiles = await api.listProfiles();
        render();
        showToast(`Perfil '${name}' eliminado`);
      });
  });

  const saveProfBtn = document.getElementById("prof-save-btn");
  if (saveProfBtn) {
    saveProfBtn.onclick = () =>
      runAction("Guardar perfil", async () => {
        const nameEl = document.getElementById("prof-name") as HTMLInputElement;
        const descEl = document.getElementById("prof-desc") as HTMLInputElement;
        const name = nameEl.value.trim();
        if (!name) throw new Error("Indica un nombre válido (letras, números, '-' o '_')");
        const saved = await api.saveCurrentProfile(name, descEl.value.trim() || null);
        ui.profiles = await api.listProfiles();
        logEvent(`Perfil '${saved.name}' guardado`, saved);
        render();
        showToast(`Perfil '${saved.name}' guardado`);
      });
  }

  const importProfBtn = document.getElementById("prof-import-btn");
  if (importProfBtn) {
    importProfBtn.onclick = () =>
      runAction("Importar perfil", async () => {
        const area = document.getElementById("prof-import-json") as HTMLTextAreaElement;
        const imported = await api.importProfileJson(area.value);
        ui.profiles = await api.listProfiles();
        logEvent(`Perfil '${imported.name}' importado`, imported);
        render();
        showToast(`Perfil '${imported.name}' importado`);
      });
  }

  const copyProfBtn = document.getElementById("prof-copy-btn");
  if (copyProfBtn) {
    copyProfBtn.onclick = () =>
      runAction("Copiar JSON", async () => {
        if (!ui.deviceState) return;
        const json = JSON.stringify(
          {
            schema_version: 1,
            name: "estado_actual",
            noise_control: ui.deviceState.noise_control,
            eq: ui.deviceState.eq,
            dsee: ui.deviceState.dsee,
            speak_to_chat: ui.deviceState.speak_to_chat,
            system: ui.deviceState.system,
            multipoint_enabled: ui.deviceState.multipoint?.enabled ?? null,
          },
          null,
          2
        );
        if (navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(json);
        } else {
          const tmp = document.createElement("textarea");
          tmp.value = json;
          tmp.style.position = "fixed";
          tmp.style.opacity = "0";
          document.body.appendChild(tmp);
          tmp.select();
          const copied = document.execCommand("copy");
          document.body.removeChild(tmp);
          if (!copied) throw new Error("Portapapeles no disponible en este entorno");
        }
        showToast("JSON copiado al portapapeles");
      });
  }

  // Multipoint hosts
  document.querySelectorAll<HTMLButtonElement>("[data-mp-switch]").forEach((btn) => {
    btn.onclick = () =>
      runAction("Conmutar Multipoint", async () => {
        const addr = btn.dataset.mpSwitch!;
        if (!ui.deviceState) return;
        ui.deviceState.multipoint = await api.switchMultipointDevice(addr);
        logEvent(`Multipoint activo → ${addr}`, ui.deviceState.multipoint);
        render();
      });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-mp-disconnect]").forEach((btn) => {
    btn.onclick = () =>
      runAction("Desconectar Multipoint", async () => {
        const addr = btn.dataset.mpDisconnect!;
        if (!ui.deviceState) return;
        ui.deviceState.multipoint = await api.disconnectMultipointDevice(addr);
        logEvent(`Multipoint desconectado → ${addr}`, ui.deviceState.multipoint);
        render();
      });
  });

  // Monitor y conexiones
  const scanBtn = document.getElementById("btn-scan-bt");
  if (scanBtn) {
    scanBtn.onclick = () =>
      runAction("Escaneo Bluetooth", async () => {
        ui.discovered = await api.scanDevices();
        logEvent(`Escaneo: ${ui.discovered.length} dispositivos`, ui.discovered);
        render();
      });
  }

  document.querySelectorAll<HTMLButtonElement>("[data-connect-mac]").forEach((btn) => {
    btn.onclick = () =>
      runAction("Conectar RFCOMM", async () => {
        ui.deviceState = await api.connectDirect(btn.dataset.connectMac);
        rememberAmbientLevel(ui.deviceState.noise_control);
        ui.conn = await api.getConnectionInfo();
        render();
        showToast("Conectado vía RFCOMM");
      });
  });

  const connMock = document.getElementById("btn-conn-mock");
  if (connMock) {
    connMock.onclick = () =>
      runAction("Modo Simulador", async () => {
        ui.deviceState = await api.connectMock();
        rememberAmbientLevel(ui.deviceState.noise_control);
        ui.conn = await api.getConnectionInfo();
        render();
        showToast("Conectado al simulador WH-1000XM6");
      });
  }

  const connDaemon = document.getElementById("btn-conn-daemon");
  if (connDaemon) {
    connDaemon.onclick = () =>
      runAction("Conectar a xm6d", async () => {
        ui.deviceState = await api.connectDaemon();
        rememberAmbientLevel(ui.deviceState.noise_control);
        ui.conn = await api.getConnectionInfo();
        render();
        showToast("Conectado al daemon compartido xm6d");
      });
  }

  const connDirect = document.getElementById("btn-conn-direct");
  if (connDirect) {
    connDirect.onclick = () =>
      runAction("Conectar RFCOMM directo", async () => {
        ui.deviceState = await api.connectDirect();
        rememberAmbientLevel(ui.deviceState.noise_control);
        ui.conn = await api.getConnectionInfo();
        render();
        showToast("Conectado directamente por Bluetooth RFCOMM");
      });
  }

  const refreshBtn = document.getElementById("btn-refresh-state");
  if (refreshBtn) {
    refreshBtn.onclick = () =>
      runAction("Refrescar estado", async () => {
        await refreshAll(true);
        showToast("Estado actualizado");
      });
  }
}

async function bootstrap(): Promise<void> {
  render();
  await runAction("Inicialización", async () => {
    await refreshAll(false);
    logEvent("Sesión inicializada", { backend: ui.conn.backend_kind, target: ui.conn.target_label });
    await api.listenBackendEvents((nextState) => {
      ui.deviceState = nextState;
      rememberAmbientLevel(nextState.noise_control);
      logEvent("Estado sincronizado desde bandeja/backend", {
        mode: nextState.noise_control?.mode,
        battery: nextState.battery?.level,
      });
      render();
    });
  });
}

if (typeof window !== "undefined") {
  window.matchMedia?.("(prefers-color-scheme: light)").addEventListener("change", () => {
    if (ui.themeMode === "system") render();
  });

  // Atajos de teclado en escritorio: 1 = ANC, 2 = Sonido Ambiente, 3 = Apagado, Esc = cerrar popover
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && ui.quickOpen) {
      ui.quickOpen = false;
      render();
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey || e.repeat) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest("input, select, textarea")) return;
    const map: Record<string, NoiseControlMode> = {
      "1": "noise_cancelling",
      "2": "ambient",
      "3": "off",
    };
    const nextMode = map[e.key];
    if (nextMode && ui.deviceState) {
      void applyNoiseMode(nextMode);
    }
  });

  void bootstrap();
}
