import { AnimatePresence, motion } from "framer-motion";
import {
  AudioLines,
  Bookmark,
  Headphones,
  Settings2,
  SlidersHorizontal,
  Sparkles,
  Terminal,
  Wrench,
} from "lucide-react";
import { useEffect } from "react";
import { TextMorph } from "torph/react";
import {
  BatteryChip,
  ColorSeedPicker,
  StatusBanners,
  ThemeModeSegmented,
  ToastHost,
} from "./components/Primitives";
import { describeConnection, TABS } from "./lib/helpers";
import { ANIMATION_EASE_CSS, ANIMATION_MS, MOTION_TRANSITION } from "./lib/motion";
import { useAppStore, type AppStore } from "./state/store";
import { useTheme, type ThemeController } from "./theme/theme";
import type { NoiseControlMode, TabId } from "./types";
import { ConnectionModal } from "./views/ConnectionModal";
import { EqualizerView } from "./views/EqualizerView";
import { MonitorView } from "./views/MonitorView";
import { NoiseControlView } from "./views/NoiseControlView";
import { ProfilesView } from "./views/ProfilesView";
import { SystemView } from "./views/SystemView";

const TAB_ICONS: Record<TabId, typeof AudioLines> = {
  noise: AudioLines,
  eq: SlidersHorizontal,
  profiles: Bookmark,
  system: Settings2,
  monitor: Terminal,
};

/** Aplicación principal React para controlar Sony WH-1000XM6 (Escritorio y Android). */
export function App({ store, theme }: { store: AppStore; theme: ThemeController }) {
  const state = useAppStore(store);
  const { seed, resolved } = useTheme(theme);

  // Sincronización inicial con el backend Tauri y eventos desde la bandeja del sistema.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let active = true;

    const init = async () => {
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
        const stop = await store.api.listenBackendEvents((nextState) => {
          if (!active) return;
          store.state.deviceState = nextState;
          store.rememberAmbientLevel(nextState.noise_control);
          store.logEvent("Estado sincronizado desde bandeja/backend", {
            mode: nextState.noise_control?.mode,
            battery: nextState.battery?.level,
          });
          store.notify();
        });
        if (active) {
          unlisten = stop;
        } else {
          stop();
        }
      });
    };

    void init();

    const stopWatchTheme = theme.watchSystemPreference(() => {});

    // Atajos de teclado en escritorio: 1 = ANC, 2 = Ambiente, 3 = Apagado, Esc = cerrar overlays.
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && (store.state.quickOpen || store.state.connectionModalOpen)) {
        store.setQuickOpen(false);
        store.setConnectionModalOpen(false);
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
    };

    document.addEventListener("keydown", onKeyDown);
    return () => {
      active = false;
      unlisten?.();
      stopWatchTheme();
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [store, theme]);

  const visibleTabs = TABS.filter((t) => state.devMode || t.id !== "monitor");
  const currentTabId: TabId = visibleTabs.some((t) => t.id === state.tab) ? state.tab : "noise";
  const activeTab = visibleTabs.find((t) => t.id === currentTabId) ?? visibleTabs[0];
  const st = state.deviceState;
  const connUi = describeConnection(state.conn, state.loading);
  const firstProfile = state.profiles[0];

  const renderModePill = () => {
    const nc = st?.noise_control;
    if (!nc) return <span className="pill pill-muted">Sin datos</span>;
    if (nc.mode === "noise_cancelling") return <span className="pill pill-primary">ANC</span>;
    if (nc.mode === "ambient") {
      return <span className="pill pill-tertiary tabular">Ambiente {nc.ambient_level}/20</span>;
    }
    return <span className="pill pill-muted">Ruido Off</span>;
  };

  return (
    <div className="xm6-app" data-theme={resolved} data-seed={seed}>
      <div
        className={`busy-bar ${state.loading || state.busyAction ? "active" : ""}`}
        aria-hidden="true"
      />

      <aside className="sidebar" aria-label="Menú principal">
        <div className="sidebar-top">
          <button
            type="button"
            className="brand-card state-layer"
            onClick={() => store.setConnectionModalOpen(true)}
            title="Gestionar conexión Bluetooth"
          >
            <div className="brand-icon">
              <Headphones size={22} strokeWidth={2.2} aria-hidden="true" />
            </div>
            <div style={{ minWidth: 0 }}>
              <div className="brand-title">{st?.info.model_name ?? "WH-1000XM6"}</div>
              <div className="brand-sub">
                <span className={`dot ${connUi.dotClass}`} />
                <span>{connUi.label}</span>
              </div>
            </div>
          </button>

          <nav className="nav-list" aria-label="Secciones">
            {visibleTabs.map((t) => {
              const Icon = TAB_ICONS[t.id];
              const isActive = t.id === currentTabId;
              return (
                <button
                  key={t.id}
                  type="button"
                  className={`nav-item state-layer ${isActive ? "active" : ""}`}
                  aria-current={isActive ? "page" : undefined}
                  onClick={() => store.setTab(t.id)}
                >
                  {isActive && (
                    <motion.span
                      layoutId="sidebar-active-pill"
                      className="nav-active-bg"
                      transition={MOTION_TRANSITION}
                      aria-hidden="true"
                    />
                  )}
                  <Icon size={19} strokeWidth={2.1} aria-hidden="true" />
                  <span>{t.label}</span>
                </button>
              );
            })}
          </nav>
        </div>

        <div className="sidebar-bottom">
          <div className="sidebar-card">
            <div className="sidebar-section-label">Paleta de color</div>
            <ColorSeedPicker theme={theme} compact />
            <div className="sidebar-section-label" style={{ marginTop: 6 }}>
              Tema
            </div>
            <ThemeModeSegmented theme={theme} />
          </div>

          <button
            type="button"
            id="btn-dev-toggle"
            className="dev-toggle-btn state-layer"
            aria-pressed={state.devMode}
            onClick={() => store.toggleDevMode()}
          >
            <Wrench size={14} aria-hidden="true" />
            <span>{state.devMode ? "Ocultar" : "Mostrar"} opciones de desarrollador</span>
          </button>

          <AnimatePresence initial={false}>
            {state.devMode && (
              <motion.div
                key="sidebar-dev-card"
                className="sidebar-card"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: 6 }}
                transition={MOTION_TRANSITION}
              >
                <div className="meta-row">
                  <span>Firmware</span>
                  <span className="mono tabular">{st?.info.firmware_version ?? "N/D"}</span>
                </div>
                <div className="meta-row">
                  <span>Transporte</span>
                  <span className="mono" style={{ color: "var(--md-primary)", fontWeight: 700 }}>
                    {state.conn.backend_kind.toUpperCase()}
                  </span>
                </div>
                <div className="meta-row">
                  <span>Guardia</span>
                  <span style={{ color: "var(--md-ok)", fontWeight: 700 }}>Activa</span>
                </div>
                <div
                  className="meta-row"
                  style={{
                    marginTop: 4,
                    paddingTop: 8,
                    borderTop: "1px solid var(--md-outline-variant)",
                  }}
                >
                  <span>Logs en archivo</span>
                  <button
                    type="button"
                    className={`btn btn-sm ${state.debugLogsEnabled ? "btn-primary" : "btn-outlined"} state-layer`}
                    aria-pressed={state.debugLogsEnabled}
                    onClick={() => void store.setDebugLogging(!state.debugLogsEnabled)}
                  >
                    {state.debugLogsEnabled ? "ON" : "OFF"}
                  </button>
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      </aside>

      <div className="main-col">
        <header className="top-bar">
          <div style={{ minWidth: 0 }}>
            <div className="top-title-group">
              <h1 className="top-title">
                <TextMorph duration={ANIMATION_MS} ease={ANIMATION_EASE_CSS}>
                  {activeTab.title}
                </TextMorph>
              </h1>
              {renderModePill()}
            </div>
            <p className="top-sub">{activeTab.subtitle}</p>
          </div>

          <div className="top-actions">
            <BatteryChip battery={st?.battery} />
            <button
              type="button"
              id="btn-quick-popover"
              className="quick-btn state-layer"
              aria-expanded={state.quickOpen}
              onClick={() => store.setQuickOpen(!state.quickOpen)}
            >
              <span className={`dot ${connUi.dotClass}`} />
              <span>Acceso rápido</span>
            </button>
          </div>
        </header>

        <AnimatePresence>
          {state.quickOpen && (
            <motion.div
              key="quick-popover"
              id="quick-popover"
              className="quick-popover"
              initial={{ opacity: 0, y: -10, scale: 0.96 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -8, scale: 0.96 }}
              transition={MOTION_TRANSITION}
            >
              <div className="meta-row">
                <div>
                  <div style={{ fontWeight: 700, fontSize: 14 }}>
                    {st?.info.model_name ?? "WH-1000XM6"}
                  </div>
                  <div className="muted" style={{ fontSize: 12 }}>
                    {connUi.label}
                  </div>
                </div>
                <button
                  type="button"
                  className="btn btn-sm btn-outlined state-layer"
                  onClick={() => store.setConnectionModalOpen(true)}
                >
                  Dispositivo
                </button>
              </div>

              <div className="quick-grid-3">
                <button
                  type="button"
                  className={`btn btn-sm ${st?.noise_control?.mode === "noise_cancelling" ? "btn-primary" : "btn-tonal"} state-layer`}
                  onClick={() => {
                    store.setQuickOpen(false);
                    void store.applyNoiseMode("noise_cancelling");
                  }}
                >
                  ANC
                </button>
                <button
                  type="button"
                  className={`btn btn-sm ${st?.noise_control?.mode === "ambient" ? "btn-primary" : "btn-tonal"} state-layer`}
                  onClick={() => {
                    store.setQuickOpen(false);
                    void store.applyNoiseMode("ambient");
                  }}
                >
                  Ambiente
                </button>
                <button
                  type="button"
                  className={`btn btn-sm ${st?.noise_control?.mode === "off" ? "btn-primary" : "btn-outlined"} state-layer`}
                  onClick={() => {
                    store.setQuickOpen(false);
                    void store.applyNoiseMode("off");
                  }}
                >
                  Off
                </button>
              </div>

              {firstProfile && (
                <button
                  type="button"
                  className="btn btn-fab state-layer"
                  style={{ justifyContent: "flex-start" }}
                  onClick={() => void store.applyProfile(firstProfile.name)}
                >
                  <Sparkles size={15} aria-hidden="true" />
                  <span>Aplicar perfil: {firstProfile.name}</span>
                </button>
              )}

              <button
                type="button"
                id="btn-quick-dev"
                className="dev-toggle-btn state-layer"
                onClick={() => {
                  store.setQuickOpen(false);
                  store.toggleDevMode();
                }}
              >
                <Wrench size={14} aria-hidden="true" />
                <span>{state.devMode ? "Ocultar" : "Mostrar"} opciones de desarrollador</span>
              </button>
            </motion.div>
          )}
        </AnimatePresence>

        <main className="content">
          <StatusBanners store={store} />

          {!st ? (
            <section className="card">
              <p className="card-desc">Cargando estado de tus Sony WH-1000XM6...</p>
            </section>
          ) : (
            <AnimatePresence mode="wait">
              <motion.div
                key={currentTabId}
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={MOTION_TRANSITION}
              >
                {currentTabId === "noise" && <NoiseControlView store={store} state={st} />}
                {currentTabId === "eq" && <EqualizerView store={store} state={st} />}
                {currentTabId === "profiles" && <ProfilesView store={store} state={st} />}
                {currentTabId === "system" && <SystemView store={store} state={st} theme={theme} />}
                {currentTabId === "monitor" && <MonitorView store={store} />}
              </motion.div>
            </AnimatePresence>
          )}
        </main>

        <nav
          className="bottom-nav"
          aria-label="Navegación móvil"
          style={{ gridTemplateColumns: `repeat(${visibleTabs.length}, minmax(0, 1fr))` }}
        >
          {visibleTabs.map((t) => {
            const Icon = TAB_ICONS[t.id];
            const isActive = t.id === currentTabId;
            return (
              <button
                key={t.id}
                type="button"
                className={`bottom-nav-btn ${isActive ? "active" : ""}`}
                aria-current={isActive ? "page" : undefined}
                onClick={() => store.setTab(t.id)}
              >
                <span className="bottom-nav-pill">
                  {isActive && (
                    <motion.span
                      layoutId="bottom-nav-pill"
                      className="bottom-nav-pill-bg"
                      transition={MOTION_TRANSITION}
                      aria-hidden="true"
                    />
                  )}
                  <Icon size={19} strokeWidth={2.1} aria-hidden="true" style={{ position: "relative", zIndex: 1 }} />
                </span>
                <span>{t.short}</span>
              </button>
            );
          })}
        </nav>
      </div>

      <ConnectionModal store={store} />
      <ToastHost toast={state.toast} />
    </div>
  );
}
