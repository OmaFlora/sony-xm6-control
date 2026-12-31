import NumberFlow from "@number-flow/react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertCircle,
  AlertTriangle,
  BatteryCharging,
  BatteryFull,
  BatteryLow,
  BatteryMedium,
  Bluetooth,
  BluetoothOff,
  Check,
  CheckCircle2,
  Cpu,
  Monitor,
  Moon,
  RefreshCw,
  Sun,
  Volume2,
  Zap,
} from "lucide-react";
import { TextMorph } from "torph/react";
import { describeConnection, getBatteryTone } from "../lib/helpers";
import {
  ANIMATION_EASE_CSS,
  ANIMATION_MS,
  MOTION_TRANSITION,
  NUMBER_FLOW_OPACITY_TIMING,
  NUMBER_FLOW_TIMING,
} from "../lib/motion";
import { useAppStore, type AppStore, type ToastMessage } from "../state/store";
import { COLOR_SEEDS, useTheme, type ThemeController } from "../theme/theme";
import type {
  BackendConnectionInfo,
  BatteryState,
  DeviceState,
  NoiseControlMode,
  ThemeMode,
} from "../types";

/** Interruptor táctil Material 3 con animación de 400ms y marca de verificación Lucide. */
export function M3Switch({
  checked,
  onChange,
  ariaLabel,
  disabled = false,
}: {
  checked: boolean;
  onChange: () => void;
  ariaLabel: string;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      className="m3-switch"
      onClick={onChange}
    >
      <motion.span
        className="m3-switch-thumb"
        initial={false}
        animate={{
          x: checked ? 23 : 5,
          y: "-50%",
          width: checked ? 24 : 16,
          height: checked ? 24 : 16,
          backgroundColor: checked ? "var(--md-on-primary)" : "var(--md-outline)",
        }}
        transition={MOTION_TRANSITION}
      >
        <AnimatePresence initial={false}>
          {checked && (
            <motion.span
              key="check"
              initial={{ opacity: 0, scale: 0.5 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.5 }}
              transition={MOTION_TRANSITION}
              style={{ display: "inline-flex" }}
            >
              <Check size={14} strokeWidth={3} aria-hidden="true" />
            </motion.span>
          )}
        </AnimatePresence>
      </motion.span>
    </button>
  );
}

/** Insignia compacta de batería con tono semántico, icono Lucide y número animado con NumberFlow (400ms). */
export function BatteryChip({ battery }: { battery: BatteryState | null | undefined }) {
  const tone = getBatteryTone(battery);
  const level = battery ? Math.max(0, Math.min(100, Math.round(battery.level))) : null;

  const renderIcon = () => {
    if (!battery || level === null) {
      return <BatteryLow size={16} aria-hidden="true" />;
    }
    if (battery.charging) {
      return <BatteryCharging size={16} aria-hidden="true" />;
    }
    if (level >= 65) {
      return <BatteryFull size={16} aria-hidden="true" />;
    }
    if (level > 20) {
      return <BatteryMedium size={16} aria-hidden="true" />;
    }
    return <BatteryLow size={16} aria-hidden="true" />;
  };

  return (
    <span
      className={`battery-chip bat-${tone} tabular`}
      aria-label={
        battery && level !== null
          ? `Batería ${level}%${battery.charging ? ", cargando" : ""}`
          : "Batería desconocida"
      }
    >
      {renderIcon()}
      {level !== null ? (
        <NumberFlow
          value={level}
          suffix="%"
          transformTiming={NUMBER_FLOW_TIMING}
          spinTiming={NUMBER_FLOW_TIMING}
          opacityTiming={NUMBER_FLOW_OPACITY_TIMING}
        />
      ) : (
        <span>--%</span>
      )}
    </span>
  );
}

/** Medidor circular SVG animado de batería (400ms) con porcentaje tabular NumberFlow e indicador de carga. */
export function BatteryRing({
  battery,
  size = 86,
}: {
  battery: BatteryState | null | undefined;
  size?: number;
}) {
  const tone = getBatteryTone(battery);
  const level = battery ? Math.max(0, Math.min(100, Math.round(battery.level))) : null;
  const strokeWidth = Math.max(6, Math.round(size * 0.09));
  const radius = (size - strokeWidth) / 2;
  const circumference = 2 * Math.PI * radius;
  const progress = level !== null ? level / 100 : 0;
  const dashOffset = circumference * (1 - progress);

  const strokeColor =
    tone === "ok"
      ? "var(--md-ok)"
      : tone === "warn"
        ? "var(--md-warn)"
        : tone === "low"
          ? "var(--md-danger)"
          : "var(--md-outline-variant)";

  return (
    <div
      className="battery-ring-wrap"
      style={{ width: size, height: size }}
      role="img"
      aria-label={
        battery && level !== null
          ? `Nivel de batería ${level}%${battery.charging ? ", cargando" : ""}`
          : "Nivel de batería no disponible"
      }
    >
      <svg className="battery-ring-svg" width={size} height={size} viewBox={`0 0 ${size} ${size}`}>
        <circle
          className="battery-ring-track"
          cx={size / 2}
          cy={size / 2}
          r={radius}
          strokeWidth={strokeWidth}
        />
        <motion.circle
          className="battery-ring-arc"
          cx={size / 2}
          cy={size / 2}
          r={radius}
          strokeWidth={strokeWidth}
          stroke={strokeColor}
          strokeDasharray={circumference}
          initial={false}
          animate={{ strokeDashoffset: dashOffset }}
          transition={MOTION_TRANSITION}
        />
      </svg>
      <div className="battery-ring-center">
        <span
          className="battery-ring-value tabular"
          style={{ fontSize: size < 76 ? 14 : 17 }}
        >
          {level !== null ? (
            <NumberFlow
              value={level}
              suffix="%"
              transformTiming={NUMBER_FLOW_TIMING}
              spinTiming={NUMBER_FLOW_TIMING}
              opacityTiming={NUMBER_FLOW_OPACITY_TIMING}
            />
          ) : (
            "--"
          )}
        </span>
        <span className="battery-ring-sub">
          {battery?.charging ? (
            <>
              <Zap size={11} strokeWidth={2.5} aria-hidden="true" />
              <span>Carga</span>
            </>
          ) : (
            <span>Batería</span>
          )}
        </span>
      </div>
    </div>
  );
}

/** Selector de 6 paletas cromáticas duales (compacto en sidebar o detallado en Sistema). */
export function ColorSeedPicker({
  theme,
  compact = false,
}: {
  theme: ThemeController;
  compact?: boolean;
}) {
  const { seed } = useTheme(theme);

  return (
    <div
      className={`seed-grid${compact ? " compact" : ""}`}
      role="radiogroup"
      aria-label="Paleta de color"
    >
      {COLOR_SEEDS.map((palette) => {
        const active = seed === palette.id;
        const swatchGradient = `linear-gradient(135deg, ${palette.hex} 0%, ${palette.hex} 52%, ${palette.secondaryHex} 52%, ${palette.secondaryHex} 100%)`;

        return (
          <button
            key={palette.id}
            type="button"
            role="radio"
            aria-checked={active}
            aria-label={`${palette.label}: ${palette.subtitle}`}
            title={`${palette.label} — ${palette.subtitle}`}
            className={`seed-swatch${active ? " active" : ""}`}
            onClick={() => theme.setSeed(palette.id)}
          >
            <span className="seed-swatch-orb" style={{ background: swatchGradient }}>
              {active && (
                <span className="seed-swatch-check">
                  <Check size={11} strokeWidth={3} aria-hidden="true" />
                </span>
              )}
            </span>
            {!compact && (
              <span className="seed-swatch-info">
                <span className="seed-swatch-label">{palette.label}</span>
                <span className="seed-swatch-sub">{palette.subtitle}</span>
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}

/** Selector segmentado de 3 estados para el esquema visual: Oscuro, Claro o Sistema. */
export function ThemeModeSegmented({ theme }: { theme: ThemeController }) {
  const { mode } = useTheme(theme);
  const options: ReadonlyArray<{ id: ThemeMode; label: string; icon: typeof Moon }> = [
    { id: "dark", label: "Oscuro", icon: Moon },
    { id: "light", label: "Claro", icon: Sun },
    { id: "system", label: "Sistema", icon: Monitor },
  ];

  return (
    <div className="theme-pill-group" role="radiogroup" aria-label="Modo de tema">
      {options.map(({ id, label, icon: Icon }) => {
        const active = mode === id;
        return (
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={active}
            className={`theme-pill-btn${active ? " active" : ""}`}
            onClick={() => theme.setMode(id)}
          >
            <Icon size={13} strokeWidth={2.2} aria-hidden="true" />
            <span>{label}</span>
          </button>
        );
      })}
    </div>
  );
}

/** Banners contextuales de error, desconexión y modo simulador vinculados al `AppStore`. */
export function StatusBanners({ store }: { store: AppStore }) {
  const state = useAppStore(store);
  const showDisconnected = !state.loading && !state.conn.connected;
  const showSimulator =
    !state.loading && state.conn.connected && state.conn.backend_kind === "mock";

  return (
    <div className="status-banners-stack" aria-live="polite">
      <AnimatePresence initial={false}>
        {state.lastError && (
          <motion.div
            key="banner-error"
            className="status-banner banner-error"
            role="alert"
            initial={{ opacity: 0, y: -6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -6 }}
            transition={MOTION_TRANSITION}
          >
            <div className="status-banner-text">
              <AlertTriangle size={18} strokeWidth={2.2} aria-hidden="true" style={{ flexShrink: 0 }} />
              <span>{state.lastError}</span>
            </div>
            <div className="status-banner-actions">
              <button
                type="button"
                className="btn btn-sm btn-outlined state-layer"
                onClick={() => {
                  void store.runAction("Reintentar sincronización", () => store.refreshAll(true));
                }}
              >
                <RefreshCw size={13} aria-hidden="true" />
                <span>Reintentar</span>
              </button>
              <button
                type="button"
                className="btn btn-sm btn-danger state-layer"
                onClick={() => store.clearError()}
              >
                Cerrar
              </button>
            </div>
          </motion.div>
        )}

        {showDisconnected && (
          <motion.div
            key="banner-disconnected"
            className="status-banner banner-warn"
            initial={{ opacity: 0, y: -6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -6 }}
            transition={MOTION_TRANSITION}
          >
            <div className="status-banner-text">
              <BluetoothOff size={18} strokeWidth={2.2} aria-hidden="true" style={{ flexShrink: 0 }} />
              <span>
                No hay ningún Sony WH-1000XM6 conectado actualmente. Conecta por daemon xm6d,
                Bluetooth directo o inicia el simulador.
              </span>
            </div>
            <div className="status-banner-actions">
              <button
                type="button"
                className="btn btn-sm btn-primary state-layer"
                onClick={() => store.setConnectionModalOpen(true)}
              >
                <Bluetooth size={14} aria-hidden="true" />
                <span>Conectar</span>
              </button>
            </div>
          </motion.div>
        )}

        {showSimulator && (
          <motion.div
            key="banner-sim"
            className="status-banner"
            initial={{ opacity: 0, y: -6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -6 }}
            transition={MOTION_TRANSITION}
          >
            <div className="status-banner-text">
              <Cpu size={18} strokeWidth={2.1} aria-hidden="true" style={{ flexShrink: 0, color: "var(--md-primary)" }} />
              <span>
                <strong>Modo simulador activo</strong> — estás probando controles sobre un
                WH-1000XM6 virtual sin hardware Bluetooth conectado.
              </span>
            </div>
            <div className="status-banner-actions">
              <button
                type="button"
                className="btn btn-sm btn-tonal state-layer"
                onClick={() => store.setConnectionModalOpen(true)}
              >
                <Bluetooth size={14} aria-hidden="true" />
                <span>Cambiar dispositivo</span>
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

/** Emblema vectorial exclusivo de audífonos Sony WH-1000XM6. */
function HeadphoneEmblemSvg() {
  return (
    <svg
      width="38"
      height="38"
      viewBox="0 0 40 40"
      fill="none"
      aria-hidden="true"
    >
      <path
        d="M8 22V19C8 12.3726 13.3726 7 20 7C26.6274 7 32 12.3726 32 19V22"
        stroke="currentColor"
        strokeWidth="2.8"
        strokeLinecap="round"
      />
      <rect
        x="5.5"
        y="20.5"
        width="6.5"
        height="12.5"
        rx="3.25"
        fill="currentColor"
      />
      <rect
        x="28"
        y="20.5"
        width="6.5"
        height="12.5"
        rx="3.25"
        fill="currentColor"
      />
      <path
        d="M15 26C16.4 27.6 18.1 28.4 20 28.4C21.9 28.4 23.6 27.6 25 26"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        opacity="0.72"
      />
    </svg>
  );
}

const HERO_MODE_COPY: Record<NoiseControlMode, { title: string; description: string }> = {
  noise_cancelling: {
    title: "Cancelación Activa (ANC)",
    description:
      "Aislamiento acústico de doble procesador optimizado para cabina, oficina y trayectos diarios.",
  },
  ambient: {
    title: "Sonido Ambiente Activo",
    description:
      "Transparencia controlada por micrófonos externos para escuchar tu entorno sin quitarte los audífonos.",
  },
  off: {
    title: "Modo Acústico Directo",
    description:
      "Procesamiento ambiental desactivado para reproducción pasiva pura y máxima autonomía.",
  },
};

/** Tarjeta Hero atmosférica principal de Sony WH-1000XM6 con estado acústico, ondas y batería. */
export function HeadphoneHeroStage({
  state,
  conn,
  onOpenConnection,
  onRefresh,
}: {
  state: DeviceState;
  conn: BackendConnectionInfo;
  onOpenConnection: () => void;
  onRefresh: () => void;
}) {
  const nc = state.noise_control;
  const mode: NoiseControlMode = nc?.mode ?? "off";
  const copy = HERO_MODE_COPY[mode];
  const connInfo = describeConnection(conn, false);
  const waveActive = mode !== "off";
  const waveModeClass =
    mode === "noise_cancelling"
      ? "mode-anc"
      : mode === "ambient"
        ? "mode-ambient"
        : "mode-off";

  const connPillClass = !conn.connected
    ? "pill-danger"
    : conn.backend_kind === "mock"
      ? "pill-warn"
      : "pill-ok";

  return (
    <motion.section
      className="hero-stage"
      data-mode={mode}
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={MOTION_TRANSITION}
      aria-label="Resumen del audífono Sony WH-1000XM6"
    >
      <div className="hero-grid">
        <div className="hero-copy">
          <div className="hero-meta-row">
            <span className="hero-model-tag">
              {state.info.model_name || "Sony WH-1000XM6"}
            </span>
            {state.info.firmware_version && (
              <span className="pill pill-muted mono">
                FW {state.info.firmware_version}
              </span>
            )}
            <span className={`pill ${connPillClass}`}>
              <TextMorph duration={ANIMATION_MS} ease={ANIMATION_EASE_CSS}>
                {connInfo.label}
              </TextMorph>
            </span>
          </div>

          <h2 className="hero-title">
            <TextMorph duration={ANIMATION_MS} ease={ANIMATION_EASE_CSS}>
              {copy.title}
            </TextMorph>
          </h2>
          <p className="hero-subtitle">{copy.description}</p>

          {mode === "ambient" && nc && (
            <div className="hero-ambient-readout">
              <span className="pill pill-secondary tabular">
                <Volume2 size={13} aria-hidden="true" />
                <span>Nivel Ambiente</span>
                <NumberFlow
                  value={nc.ambient_level}
                  suffix=" / 20"
                  transformTiming={NUMBER_FLOW_TIMING}
                  spinTiming={NUMBER_FLOW_TIMING}
                  opacityTiming={NUMBER_FLOW_OPACITY_TIMING}
                />
              </span>
              {nc.focus_on_voice && (
                <span className="pill pill-primary">Enfoque en Voz</span>
              )}
              {nc.auto_ambient && (
                <span className="pill pill-tertiary">Auto Ambient</span>
              )}
            </div>
          )}

          <div className="hero-actions">
            <button
              type="button"
              className="btn btn-primary state-layer"
              onClick={onRefresh}
            >
              <RefreshCw size={15} aria-hidden="true" />
              <span>Actualizar</span>
            </button>
            <button
              type="button"
              className="btn btn-tonal state-layer"
              onClick={onOpenConnection}
            >
              <Bluetooth size={15} aria-hidden="true" />
              <span>Dispositivo</span>
            </button>
          </div>
        </div>

        <div className="hero-visual">
          <div className="hero-emblem-stack">
            <div className="hero-emblem">
              <HeadphoneEmblemSvg />
            </div>
            <div
              className={`wave-bars ${waveModeClass}${waveActive ? " is-active" : ""}`}
              aria-hidden="true"
            >
              <span className="wave-bar" />
              <span className="wave-bar" />
              <span className="wave-bar" />
              <span className="wave-bar" />
              <span className="wave-bar" />
              <span className="wave-bar" />
              <span className="wave-bar" />
            </div>
          </div>

          <BatteryRing battery={state.battery} size={88} />
        </div>
      </div>
    </motion.section>
  );
}

/** Superposición animada (400ms) de notificaciones breves (éxito o error). */
export function ToastHost({ toast }: { toast: ToastMessage | null }) {
  return (
    <AnimatePresence>
      {toast && (
        <motion.div
          key={toast.text}
          className={`toast${toast.isError ? " error" : ""}`}
          role="status"
          aria-live="polite"
          initial={{ opacity: 0, y: 18, scale: 0.96 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: 14, scale: 0.96 }}
          transition={MOTION_TRANSITION}
        >
          {toast.isError ? (
            <AlertCircle size={17} strokeWidth={2.2} aria-hidden="true" style={{ flexShrink: 0 }} />
          ) : (
            <CheckCircle2
              size={17}
              strokeWidth={2.2}
              aria-hidden="true"
              style={{ flexShrink: 0, color: "var(--md-ok)" }}
            />
          )}
          <span>{toast.text}</span>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
