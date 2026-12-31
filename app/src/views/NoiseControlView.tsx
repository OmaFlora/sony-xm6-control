import NumberFlow from "@number-flow/react";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AudioWaveform,
  Check,
  Ear,
  MessageSquare,
  Mic,
  RefreshCw,
  Shield,
  Sparkles,
  VolumeX,
  Wand2,
} from "lucide-react";
import { TextMorph } from "torph/react";
import { HeadphoneHeroStage, M3Switch } from "../components/Primitives";
import {
  ANIMATION_EASE_CSS,
  ANIMATION_MS,
  MOTION_TRANSITION,
  NUMBER_FLOW_OPACITY_TIMING,
  NUMBER_FLOW_TIMING,
} from "../lib/motion";
import { type AppStore, useAppStore } from "../state/store";
import type {
  AdaptiveSensitivity,
  DeviceState,
  NoiseControlMode,
  SpeakToChatSensitivity,
  SpeakToChatTimeout,
} from "../types";

const NOISE_MODES: ReadonlyArray<{
  id: NoiseControlMode;
  label: string;
  Icon: typeof Shield;
}> = [
  { id: "noise_cancelling", label: "ANC", Icon: Shield },
  { id: "ambient", label: "Sonido Ambiente", Icon: Ear },
  { id: "off", label: "Apagado", Icon: VolumeX },
];

const ADAPTIVE_OPTIONS: ReadonlyArray<{ id: AdaptiveSensitivity; label: string }> = [
  { id: "standard", label: "Estándar" },
  { id: "high", label: "Alta" },
  { id: "low", label: "Baja" },
];

export function NoiseControlView({
  store,
  state,
}: {
  store: AppStore;
  state: DeviceState;
}) {
  const appState = useAppStore(store);

  const nc = state.noise_control ?? {
    mode: "noise_cancelling" as NoiseControlMode,
    ambient_level: appState.lastAmbientLevel,
    focus_on_voice: false,
    auto_ambient: false,
    adaptive_sensitivity: "standard" as AdaptiveSensitivity,
  };
  const dsee = state.dsee ?? "off";
  const stc = state.speak_to_chat ?? {
    enabled: false,
    sensitivity: "auto" as SpeakToChatSensitivity,
    timeout: "standard" as SpeakToChatTimeout,
  };

  const isAmb = nc.mode === "ambient";
  const serverAmbient =
    nc.ambient_level >= 1 && nc.ambient_level <= 20
      ? nc.ambient_level
      : appState.lastAmbientLevel;

  const [localAmbient, setLocalAmbient] = useState<number>(serverAmbient);
  const draggingRef = useRef(false);
  const committedRef = useRef<number>(serverAmbient);

  useEffect(() => {
    if (!draggingRef.current) {
      setLocalAmbient(serverAmbient);
      committedRef.current = serverAmbient;
    }
  }, [serverAmbient]);

  const commitAmbient = (val: number): void => {
    const clamped = Math.max(1, Math.min(20, Math.round(val)));
    if (clamped === committedRef.current && nc.mode === "ambient") return;
    committedRef.current = clamped;
    void store.setAmbientLevel(clamped);
  };

  const handleRefresh = (): void => {
    void store.runAction("Refrescar estado", async () => {
      await store.refreshAll(true);
      store.showToast("Estado actualizado");
    });
  };

  const sliderPct = ((localAmbient - 1) / 19) * 100;
  const activeModeBadge =
    nc.mode === "noise_cancelling"
      ? {
          bg: "var(--md-primary-container)",
          fg: "var(--md-on-primary-container)",
          Icon: Shield,
        }
      : nc.mode === "ambient"
        ? {
            bg: "var(--md-tertiary-container)",
            fg: "var(--md-on-tertiary-container)",
            Icon: Ear,
          }
        : {
            bg: "var(--md-surface-container-highest)",
            fg: "var(--md-on-surface-variant)",
            Icon: VolumeX,
          };
  const ActiveModeIcon = activeModeBadge.Icon;

  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={MOTION_TRANSITION}
      style={{ display: "flex", flexDirection: "column", gap: 16 }}
    >
      <HeadphoneHeroStage
        state={state}
        conn={appState.conn}
        onOpenConnection={() => store.setConnectionModalOpen(true)}
        onRefresh={handleRefresh}
      />

      {appState.profiles.length > 0 && (
        <section aria-label="Perfiles rápidos" className="quick-profiles-bar">
          <span
            className="pill pill-primary"
            style={{
              display: "inline-flex",
              alignItems: "center",
              gap: 5,
              whiteSpace: "nowrap",
              flexShrink: 0,
            }}
          >
            <Sparkles size={13} aria-hidden="true" />
            Perfiles
          </span>
          {appState.profiles.map((p) => (
            <motion.button
              key={p.name}
              type="button"
              whileHover={{ y: -1 }}
              whileTap={{ scale: 0.96 }}
              className="quick-profile-pill state-layer"
              title={p.description || "Aplicar perfil"}
              onClick={() => void store.applyProfile(p.name)}
            >
              {p.name}
            </motion.button>
          ))}
        </section>
      )}

      <section className="card">
        <div className="card-head">
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            <span
              className="icon-badge"
              aria-hidden="true"
              style={{
                width: 40,
                height: 40,
                borderRadius: 14,
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                background: activeModeBadge.bg,
                color: activeModeBadge.fg,
                flexShrink: 0,
                transition: "background-color 400ms ease, color 400ms ease",
              }}
            >
              <ActiveModeIcon size={20} />
            </span>
            <div>
              <h2 className="card-title">Control de Ruido</h2>
              <p className="card-desc">
                Cambia de modo al instante · atajos de escritorio: 1, 2 y 3
              </p>
            </div>
          </div>
          <button
            type="button"
            className="btn btn-outlined state-layer"
            title="Leer estado actual"
            onClick={handleRefresh}
          >
            <RefreshCw size={15} aria-hidden="true" />
            Refrescar
          </button>
        </div>

        <div
          className="segmented"
          role="radiogroup"
          aria-label="Modo de control de ruido"
        >
          {NOISE_MODES.map(({ id, label, Icon }) => {
            const active = nc.mode === id;
            return (
              <button
                key={id}
                type="button"
                role="radio"
                aria-checked={active}
                className={`seg-btn ${active ? "active" : ""}`}
                onClick={() => void store.applyNoiseMode(id)}
              >
                {active && (
                  <motion.span
                    layoutId="nc-mode-pill"
                    className="seg-pill-bg"
                    transition={MOTION_TRANSITION}
                  />
                )}
                <Icon size={16} aria-hidden="true" />
                <span>{label}</span>
              </button>
            );
          })}
        </div>

        <AnimatePresence initial={false}>
          {isAmb && (
            <motion.div
              key="ambient-panel"
              initial={{ opacity: 0, height: 0 }}
              animate={{ opacity: 1, height: "auto" }}
              exit={{ opacity: 0, height: 0 }}
              transition={MOTION_TRANSITION}
              style={{ overflow: "hidden" }}
            >
              <div className="subcard">
                <div className="meta-row">
                  <div>
                    <div style={{ fontWeight: 700, fontSize: 14 }}>
                      Nivel de Sonido Ambiente
                    </div>
                    <div className="muted" style={{ fontSize: 13 }}>
                      Transparencia gradual del entorno (1–20)
                    </div>
                  </div>
                  <div
                    className="mono tabular metric-big"
                    style={{ color: "var(--md-primary)" }}
                  >
                    <NumberFlow
                      value={localAmbient}
                      transformTiming={NUMBER_FLOW_TIMING}
                      spinTiming={NUMBER_FLOW_TIMING}
                      opacityTiming={NUMBER_FLOW_OPACITY_TIMING}
                    />
                    <span className="metric-unit"> / 20</span>
                  </div>
                </div>

                <input
                  type="range"
                  min={1}
                  max={20}
                  step={1}
                  value={localAmbient}
                  aria-label="Nivel de sonido ambiente"
                  className="m3-slider"
                  style={
                    {
                      "--slider-pct": `${sliderPct.toFixed(1)}%`,
                    } as CSSProperties
                  }
                  onPointerDown={() => {
                    draggingRef.current = true;
                  }}
                  onChange={(e) => {
                    const nextVal = Number(e.target.value);
                    setLocalAmbient(nextVal);
                    if (!draggingRef.current) {
                      commitAmbient(nextVal);
                    }
                  }}
                  onPointerUp={(e) => {
                    draggingRef.current = false;
                    commitAmbient(Number(e.currentTarget.value));
                  }}
                  onPointerCancel={() => {
                    draggingRef.current = false;
                  }}
                  onKeyUp={(e) => {
                    if (
                      e.key === "ArrowLeft" ||
                      e.key === "ArrowRight" ||
                      e.key === "ArrowUp" ||
                      e.key === "ArrowDown" ||
                      e.key === "Home" ||
                      e.key === "End" ||
                      e.key === "PageUp" ||
                      e.key === "PageDown"
                    ) {
                      commitAmbient(Number(e.currentTarget.value));
                    }
                  }}
                />

                <div className="grid-2">
                  <div className="subrow">
                    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                      <span
                        aria-hidden="true"
                        style={{
                          width: 34,
                          height: 34,
                          borderRadius: 11,
                          display: "inline-flex",
                          alignItems: "center",
                          justifyContent: "center",
                          background: nc.focus_on_voice
                            ? "var(--md-primary-container)"
                            : "var(--md-surface-container-highest)",
                          color: nc.focus_on_voice
                            ? "var(--md-on-primary-container)"
                            : "var(--md-on-surface-variant)",
                          flexShrink: 0,
                        }}
                      >
                        <Mic size={16} />
                      </span>
                      <div>
                        <div style={{ fontWeight: 600, fontSize: 13 }}>
                          Enfoque en Voz
                        </div>
                        <div className="muted" style={{ fontSize: 12 }}>
                          Prioriza voces humanas
                        </div>
                      </div>
                    </div>
                    <M3Switch
                      checked={nc.focus_on_voice}
                      ariaLabel="Enfoque en Voz"
                      onChange={() => void store.toggleNoiseOption("focus_on_voice")}
                    />
                  </div>

                  <div className="subrow">
                    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                      <span
                        aria-hidden="true"
                        style={{
                          width: 34,
                          height: 34,
                          borderRadius: 11,
                          display: "inline-flex",
                          alignItems: "center",
                          justifyContent: "center",
                          background: nc.auto_ambient
                            ? "var(--md-tertiary-container)"
                            : "var(--md-surface-container-highest)",
                          color: nc.auto_ambient
                            ? "var(--md-on-tertiary-container)"
                            : "var(--md-on-surface-variant)",
                          flexShrink: 0,
                        }}
                      >
                        <Wand2 size={16} />
                      </span>
                      <div>
                        <div style={{ fontWeight: 600, fontSize: 13 }}>
                          Auto Ambient
                        </div>
                        <div className="muted" style={{ fontSize: 12 }}>
                          Ajuste adaptativo XM6
                        </div>
                      </div>
                    </div>
                    <M3Switch
                      checked={nc.auto_ambient}
                      ariaLabel="Auto Ambient"
                      onChange={() => void store.toggleNoiseOption("auto_ambient")}
                    />
                  </div>
                </div>

                <AnimatePresence initial={false}>
                  {nc.auto_ambient && (
                    <motion.div
                      key="adaptive-sensitivity"
                      initial={{ opacity: 0, height: 0 }}
                      animate={{ opacity: 1, height: "auto" }}
                      exit={{ opacity: 0, height: 0 }}
                      transition={{ duration: 0.2, ease: [0.2, 0, 0, 1] }}
                      style={{ overflow: "hidden" }}
                    >
                      <div
                        className="meta-row"
                        style={{ flexWrap: "wrap", paddingTop: 4 }}
                      >
                        <span
                          className="muted"
                          style={{ fontSize: 13, fontWeight: 600 }}
                        >
                          Sensibilidad adaptativa
                        </span>
                        <div
                          className="chips"
                          role="radiogroup"
                          aria-label="Sensibilidad adaptativa"
                        >
                          {ADAPTIVE_OPTIONS.map(({ id, label }) => {
                            const active = nc.adaptive_sensitivity === id;
                            return (
                              <motion.button
                                key={id}
                                type="button"
                                role="radio"
                                aria-checked={active}
                                whileTap={{ scale: 0.96 }}
                                className={`chip state-layer ${active ? "active" : ""}`}
                                onClick={() => void store.setAdaptiveSensitivity(id)}
                              >
                                {active && <Check size={14} aria-hidden="true" />}
                                {label}
                              </motion.button>
                            );
                          })}
                        </div>
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </section>

      <div className="grid-2">
        <section
          className="card"
          style={{ justifyContent: "space-between" }}
        >
          <div className="card-head" style={{ flexWrap: "nowrap" }}>
            <div style={{ display: "flex", alignItems: "flex-start", gap: 12, flex: 1, minWidth: 0 }}>
              <span
                className="icon-badge"
                aria-hidden="true"
                style={{
                  width: 40,
                  height: 40,
                  borderRadius: 14,
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  background:
                    dsee === "auto"
                      ? "var(--md-tertiary-container)"
                      : "var(--md-surface-container-highest)",
                  color:
                    dsee === "auto"
                      ? "var(--md-on-tertiary-container)"
                      : "var(--md-on-surface-variant)",
                  flexShrink: 0,
                  transition: "background-color 220ms ease, color 220ms ease",
                }}
              >
                <AudioWaveform size={20} />
              </span>
              <div style={{ minWidth: 0 }}>
                <h3 className="card-title">DSEE Extreme</h3>
                <p className="card-desc">
                  Escalado de audio comprimido en tiempo real.
                </p>
              </div>
            </div>
            <M3Switch
              checked={dsee === "auto"}
              ariaLabel="DSEE Extreme"
              onChange={() => void store.toggleDsee()}
            />
          </div>

          <div
            className="meta-row"
            style={{ flexWrap: "wrap", paddingTop: 4 }}
          >
            <span
              className={`pill ${dsee === "auto" ? "pill-tertiary" : "pill-muted"}`}
            >
              <AudioWaveform size={13} aria-hidden="true" />
              <TextMorph duration={ANIMATION_MS} ease={ANIMATION_EASE_CSS}>
                {dsee === "auto" ? "Auto (Activo)" : "Desactivado"}
              </TextMorph>
            </span>
            <span className="muted" style={{ fontSize: 12 }}>
              {dsee === "auto"
                ? "Restauración Hi-Res IA habilitada"
                : "Sin procesamiento adicional"}
            </span>
          </div>
        </section>

        <section className="card">
          <div className="card-head" style={{ flexWrap: "nowrap" }}>
            <div style={{ display: "flex", alignItems: "flex-start", gap: 12, flex: 1, minWidth: 0 }}>
              <span
                className="icon-badge"
                aria-hidden="true"
                style={{
                  width: 40,
                  height: 40,
                  borderRadius: 14,
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  background: stc.enabled
                    ? "var(--md-primary-container)"
                    : "var(--md-surface-container-highest)",
                  color: stc.enabled
                    ? "var(--md-on-primary-container)"
                    : "var(--md-on-surface-variant)",
                  flexShrink: 0,
                  transition: "background-color 220ms ease, color 220ms ease",
                }}
              >
                <MessageSquare size={20} />
              </span>
              <div style={{ minWidth: 0 }}>
                <h3 className="card-title">Speak-to-Chat</h3>
                <p className="card-desc">
                  Pausa la música y abre sonido ambiente al hablar.
                </p>
              </div>
            </div>
            <M3Switch
              checked={stc.enabled}
              ariaLabel="Speak-to-Chat"
              onChange={() =>
                void store.updateSpeakToChat({ enabled: !stc.enabled })
              }
            />
          </div>

          <div className="grid-2">
            <label
              className="muted"
              style={{
                display: "flex",
                flexDirection: "column",
                gap: 5,
                fontSize: 13,
                fontWeight: 500,
              }}
            >
              Sensibilidad
              <select
                className="select"
                value={stc.sensitivity}
                onChange={(e) =>
                  void store.updateSpeakToChat({
                    sensitivity: e.target.value as SpeakToChatSensitivity,
                  })
                }
              >
                <option value="auto">Auto</option>
                <option value="high">Alta</option>
                <option value="low">Baja</option>
              </select>
            </label>

            <label
              className="muted"
              style={{
                display: "flex",
                flexDirection: "column",
                gap: 5,
                fontSize: 13,
                fontWeight: 500,
              }}
            >
              Tiempo de cierre
              <select
                className="select"
                value={stc.timeout}
                onChange={(e) =>
                  void store.updateSpeakToChat({
                    timeout: e.target.value as SpeakToChatTimeout,
                  })
                }
              >
                <option value="short">Corto (~5s)</option>
                <option value="standard">Estándar (~15s)</option>
                <option value="long">Largo (~30s)</option>
                <option value="off">Manual</option>
              </select>
            </label>
          </div>
        </section>
      </div>
    </motion.div>
  );
}
