import "./styles.css";
import { Xm6ApiClient } from "./api";
import { escapeHtml, ICONS, TABS } from "./components/ui";
import { renderBatteryChip } from "./modules/battery";
import {
  bindConnectionEvents,
  describeConnection,
  renderConnectionModal,
  renderMonitorView,
  renderStatusBanners,
} from "./modules/connection";
import { bindEqEvents, renderEqView } from "./modules/equalizer";
import { bindNoiseEvents, renderNoiseView } from "./modules/noise_control";
import { bindProfilesEvents, renderProfilesView } from "./modules/profiles";
import { bindSystemEvents, renderSystemView } from "./modules/system_multipoint";
import { AppStore } from "./state/store";
import { renderAppearanceControls, ThemeController } from "./theme/theme";
import type { ColorSeed, NoiseControlMode, TabId, ThemeMode } from "./types";

const api = new Xm6ApiClient();
const store = new AppStore(api);
const theme = new ThemeController();

function visibleTabs() {
  return TABS.filter((t) => store.state.devMode || t.id !== "monitor");
}

function renderModePill(): string {
  const nc = store.state.deviceState?.noise_control;
  if (!nc) return `<span class="pill pill-muted">Sin datos</span>`;
  if (nc.mode === "noise_cancelling") return `<span class="pill pill-primary">ANC</span>`;
  if (nc.mode === "ambient") return `<span class="pill pill-tertiary tabular">Ambiente ${nc.ambient_level}/20</span>`;
  return `<span class="pill pill-muted">Ruido Off</span>`;
}

function renderApp(): void {
  const root = document.getElementById("root");
  if (!root) return;

  const tabs = visibleTabs();
  if (!tabs.some((t) => t.id === store.state.tab)) store.state.tab = "noise";

  const activeTab = tabs.find((t) => t.id === store.state.tab) ?? tabs[0];
  const st = store.state.deviceState;
  const connUi = describeConnection(store);
  const firstProfile = store.state.profiles[0];

  let bodyHtml = `<section class="card"><p class="card-desc">Cargando estado de tus Sony WH-1000XM6...</p></section>`;
  if (st) {
    if (store.state.tab === "noise") bodyHtml = renderNoiseView(store, st);
    else if (store.state.tab === "eq") bodyHtml = renderEqView(st);
    else if (store.state.tab === "profiles") bodyHtml = renderProfilesView(store, st);
    else if (store.state.tab === "system") bodyHtml = renderSystemView(st, theme);
    else bodyHtml = renderMonitorView(store);
  }

  root.innerHTML = `
    <div class="xm6-app" data-theme="${theme.getResolvedTheme()}" data-seed="${theme.getSeed()}">
      <div class="busy-bar ${store.state.loading || store.state.busyAction ? "active" : ""}" aria-hidden="true"></div>

      <aside class="sidebar">
        <div>
          <button type="button" class="brand-card state-layer" data-open-connection title="Gestionar conexión Bluetooth">
            <div class="brand-icon">${ICONS.headset}</div>
            <div style="min-width:0;">
              <div class="brand-title">${escapeHtml(st?.info.model_name ?? "WH-1000XM6")}</div>
              <div class="brand-sub">
                <span class="dot ${connUi.dotClass}"></span>
                <span>${connUi.label}</span>
              </div>
            </div>
          </button>

          <nav class="nav-list" aria-label="Secciones">
            ${tabs
              .map(
                (t) => `
              <button type="button" class="nav-item state-layer ${t.id === store.state.tab ? "active" : ""}" data-tab="${t.id}">
                ${ICONS[t.id]} <span>${t.label}</span>
              </button>`
              )
              .join("")}
          </nav>
        </div>

        <div class="sidebar-bottom">
          <div class="sidebar-card">${renderAppearanceControls(theme)}</div>
          <button type="button" id="btn-dev-toggle" class="dev-toggle-btn state-layer" aria-pressed="${store.state.devMode}">
            ${store.state.devMode ? "Ocultar" : "Mostrar"} opciones de desarrollador
          </button>
          <div class="sidebar-card ${store.state.devMode ? "" : "hidden"}">
            <div class="meta-row"><span>Firmware</span><span class="mono tabular">${escapeHtml(st?.info.firmware_version ?? "N/D")}</span></div>
            <div class="meta-row"><span>Transporte</span><span class="mono" style="color:var(--md-primary);">${escapeHtml(store.state.conn.backend_kind.toUpperCase())}</span></div>
            <div class="meta-row"><span>Guardia</span><span style="color:var(--md-ok); font-weight:700;">Activa</span></div>
            <div class="meta-row" style="margin-top:4px; padding-top:8px; border-top:1px solid var(--md-outline-variant);">
              <span>Logs en archivo</span>
              <button type="button"
                      class="btn ${store.state.debugLogsEnabled ? "btn-primary" : "btn-outlined"} state-layer"
                      data-switch="debug_logging"
                      aria-pressed="${store.state.debugLogsEnabled}"
                      style="min-height:28px; padding:0 10px; font-size:11px;">
                ${store.state.debugLogsEnabled ? "ON" : "OFF"}
              </button>
            </div>
          </div>
        </div>
      </aside>

      <div class="main-col">
        <header class="top-bar">
          <div style="min-width:0;">
            <div class="top-title-group">
              <h1 class="top-title">${activeTab.title}</h1>
              ${renderModePill()}
            </div>
            <p class="top-sub">${activeTab.subtitle}</p>
          </div>

          <div class="top-actions">
            ${renderBatteryChip(st?.battery)}
            <button type="button" id="btn-quick-popover" class="quick-btn state-layer" aria-expanded="${store.state.quickOpen}">
              <span class="dot ${connUi.dotClass}"></span>
              <span>Acceso rápido</span>
            </button>
          </div>
        </header>

        <div id="quick-popover" class="quick-popover ${store.state.quickOpen ? "" : "hidden"}">
          <div class="meta-row">
            <div>
              <div style="font-weight:700; font-size:14px;">${escapeHtml(st?.info.model_name ?? "WH-1000XM6")}</div>
              <div class="muted" style="font-size:12px;">${connUi.label}</div>
            </div>
            <button type="button" data-open-connection class="btn btn-outlined state-layer" style="padding:0 10px;">Dispositivo</button>
          </div>

          <div class="quick-grid-3">
            <button type="button" class="btn btn-tonal state-layer" style="padding:0 8px;" data-quick-mode="noise_cancelling">ANC</button>
            <button type="button" class="btn btn-tonal state-layer" style="padding:0 8px;" data-quick-mode="ambient">Ambiente</button>
            <button type="button" class="btn btn-outlined state-layer" style="padding:0 8px;" data-quick-mode="off">Off</button>
          </div>

          ${firstProfile ? `
            <button type="button" class="btn btn-fab state-layer" style="justify-content:flex-start; padding:0 14px;"
                    data-apply-profile="${escapeHtml(firstProfile.name)}">
              Aplicar perfil: ${escapeHtml(firstProfile.name)}
            </button>` : ""}

          <button type="button" id="btn-quick-dev" class="dev-toggle-btn state-layer" style="padding:4px 8px;">
            ${store.state.devMode ? "Ocultar" : "Mostrar"} opciones de desarrollador
          </button>
        </div>

        <main class="content">
          ${renderStatusBanners(store)}
          ${bodyHtml}
        </main>

        <nav class="bottom-nav" aria-label="Navegación móvil" style="grid-template-columns: repeat(${tabs.length}, minmax(0, 1fr));">
          ${tabs
            .map(
              (t) => `
            <button type="button" class="bottom-nav-btn ${t.id === store.state.tab ? "active" : ""}" data-tab="${t.id}">
              <span class="bottom-nav-pill">${ICONS[t.id]}</span>
              <span>${t.short}</span>
            </button>`
            )
            .join("")}
        </nav>
      </div>

      ${renderConnectionModal(store)}

      <div id="toast-host" aria-live="polite">
        ${store.state.toast ? `<div class="toast ${store.state.toast.isError ? "error" : ""}">${escapeHtml(store.state.toast.text)}</div>` : ""}
      </div>
    </div>`;

  bindGlobalEvents();
  bindConnectionEvents(store);
  bindNoiseEvents(store);
  bindEqEvents(store);
  bindProfilesEvents(store);
  bindSystemEvents(store);
}

/** Vincula navegación, tema, popover rápido e interruptores compartidos. */
function bindGlobalEvents(): void {
  document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((btn) => {
    btn.onclick = () => {
      store.state.tab = btn.dataset.tab as TabId;
      store.state.quickOpen = false;
      store.notify();
      if (store.state.tab === "monitor") {
        void store.runAction(
          "Actualizar monitor",
          async () => {
            const [conn, logs] = await Promise.all([
              store.api.getConnectionInfo(),
              store.api.getDebugLogs(),
            ]);
            store.state.conn = conn;
            store.applyDebugLogStatus(logs);
          },
          true
        );
      }
    };
  });

  document.querySelectorAll<HTMLButtonElement>("button[data-seed]").forEach((btn) => {
    btn.onclick = () => {
      theme.setSeed(btn.dataset.seed as ColorSeed);
      store.notify();
    };
  });

  document.querySelectorAll<HTMLButtonElement>("[data-theme-mode]").forEach((btn) => {
    btn.onclick = () => {
      theme.setMode(btn.dataset.themeMode as ThemeMode);
      store.notify();
    };
  });

  const devBtn = document.getElementById("btn-dev-toggle");
  if (devBtn) devBtn.onclick = () => store.toggleDevMode();

  const quickDev = document.getElementById("btn-quick-dev");
  if (quickDev) {
    quickDev.onclick = () => {
      store.state.quickOpen = false;
      store.toggleDevMode();
    };
  }

  const quickBtn = document.getElementById("btn-quick-popover");
  if (quickBtn) {
    quickBtn.onclick = () => {
      store.state.quickOpen = !store.state.quickOpen;
      store.notify();
    };
  }

  document.querySelectorAll<HTMLButtonElement>("[data-quick-mode]").forEach((btn) => {
    btn.onclick = () => {
      store.state.quickOpen = false;
      void store.applyNoiseMode(btn.dataset.quickMode as NoiseControlMode);
    };
  });

  // Interruptores M3 centralizados
  document.querySelectorAll<HTMLButtonElement>("[data-switch]").forEach((btn) => {
    btn.onclick = () => {
      const id = btn.dataset.switch;
      if (id === "debug_logging") {
        void store.setDebugLogging(!store.state.debugLogsEnabled);
        return;
      }

      const st = store.state.deviceState;
      if (!st) return;

      if (id === "focus_on_voice" || id === "auto_ambient") {
        void store.runAction(id === "focus_on_voice" ? "Enfoque en Voz" : "Auto Ambient", async () => {
          const nc = st.noise_control ?? {
            mode: "ambient",
            ambient_level: store.state.lastAmbientLevel,
            focus_on_voice: false,
            auto_ambient: false,
            adaptive_sensitivity: "standard",
          };
          const updated = await store.api.setNoiseControl({
            ...nc,
            mode: "ambient",
            ambient_level: Math.max(1, nc.ambient_level || store.state.lastAmbientLevel),
            [id]: !nc[id],
          });
          store.rememberAmbientLevel(updated);
          st.noise_control = updated;
          store.logEvent(`${id} → ${updated[id]}`, updated);
        });
      } else if (id === "dsee") {
        void store.runAction("DSEE Extreme", async () => {
          const updated = await store.api.setDsee(st.dsee === "auto" ? "off" : "auto");
          st.dsee = updated;
          store.logEvent(`DSEE Extreme → ${updated}`, { dsee: updated });
        });
      } else if (id === "stc_enabled") {
        void store.runAction("Speak-to-Chat", async () => {
          const cur = st.speak_to_chat ?? { enabled: false, sensitivity: "auto", timeout: "standard" };
          st.speak_to_chat = await store.api.setSpeakToChat({ ...cur, enabled: !cur.enabled });
          store.logEvent(`Speak-to-Chat → ${st.speak_to_chat.enabled ? "activo" : "inactivo"}`, st.speak_to_chat);
        });
      } else if (id === "wear_pause") {
        void store.runAction("Pausa al quitarse", async () => {
          st.system = await store.api.setPauseWhenTakenOff(!st.system?.pause_when_taken_off);
          store.logEvent("Pausa al quitarse actualizada", st.system);
        });
      } else if (id === "touch_panel") {
        void store.runAction("Panel táctil", async () => {
          st.system = await store.api.setTouchPanel(!st.system?.touch_panel_enabled);
          store.logEvent("Panel táctil actualizado", st.system);
        });
      } else if (id === "sidetone") {
        void store.runAction("Sidetone", async () => {
          st.system = await store.api.setSidetone(!st.system?.sidetone_enabled);
          store.logEvent("Sidetone actualizado", st.system);
        });
      } else if (id === "multipoint_enabled") {
        void store.runAction("Multipoint", async () => {
          st.multipoint = await store.api.setMultipointEnabled(!st.multipoint?.enabled);
          store.logEvent("Multipoint actualizado", st.multipoint);
        });
      }
    };
  });
}

async function bootstrap(): Promise<void> {
  store.subscribe(renderApp);
  renderApp();

  await store.runAction("Inicialización", async () => {
    if (store.state.debugLogsEnabled) {
      const logStatus = await store.api.setDebugLogging(true);
      store.applyDebugLogStatus(logStatus);
    }
    await store.refreshAll(false);
    store.logEvent("Sesión inicializada", {
      backend: store.state.conn.backend_kind,
      target: store.state.conn.target_label,
    });
    await api.listenBackendEvents((nextState) => {
      store.state.deviceState = nextState;
      store.rememberAmbientLevel(nextState.noise_control);
      store.logEvent("Estado sincronizado desde bandeja/backend", {
        mode: nextState.noise_control?.mode,
        battery: nextState.battery?.level,
      });
      store.notify();
    });
  });
}

if (typeof window !== "undefined") {
  theme.watchSystemPreference(() => store.notify());

  // Atajos de teclado en escritorio: 1 = ANC, 2 = Ambiente, 3 = Apagado, Esc = cerrar overlays
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && (store.state.quickOpen || store.state.connectionModalOpen)) {
      store.state.quickOpen = false;
      store.state.connectionModalOpen = false;
      store.notify();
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
    if (nextMode && store.state.deviceState) {
      void store.applyNoiseMode(nextMode);
    }
  });

  void bootstrap();
}
