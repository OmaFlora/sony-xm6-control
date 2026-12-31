import { motion } from "framer-motion";
import {
  BatteryCharging,
  Bluetooth,
  Headphones,
  Laptop,
  Palette,
  Power,
  Radio,
  Settings2,
  Smartphone,
  Zap,
} from "lucide-react";
import { TextMorph } from "torph/react";
import {
  BatteryRing,
  ColorSeedPicker,
  M3Switch,
  ThemeModeSegmented,
} from "../components/Primitives";
import { getBatteryTone } from "../lib/helpers";
import { ANIMATION_EASE_CSS, ANIMATION_MS, MOTION_TRANSITION } from "../lib/motion";
import type { AppStore } from "../state/store";
import type { ThemeController } from "../theme/theme";
import type { AutoPowerOffTimeout, DeviceState } from "../types";

const AUTO_POWER_OFF_OPTIONS: ReadonlyArray<{
  value: AutoPowerOffTimeout;
  label: string;
}> = [
  { value: "off", label: "Desactivado" },
  { value: "when_taken_off", label: "Al quitarse los auriculares" },
  { value: "after5_min", label: "5 minutos" },
  { value: "after30_min", label: "30 minutos" },
  { value: "after1_hour", label: "1 hora" },
  { value: "after3_hours", label: "3 horas" },
];

export function SystemView({
  store,
  state,
  theme,
}: {
  store: AppStore;
  state: DeviceState;
  theme: ThemeController;
}) {
  const bat = state.battery;
  const tone = getBatteryTone(bat);
  const pillClass =
    tone === "ok"
      ? "pill-ok"
      : tone === "warn"
        ? "pill-warn"
        : tone === "low"
          ? "pill-danger"
          : "pill-muted";
  const batteryStatusText = !bat
    ? "Sin telemetría de batería"
    : bat.charging
      ? "Cargando por USB-C"
      : bat.level <= 10
        ? "Batería crítica"
        : bat.level <= 20
          ? "Batería baja"
          : "Nivel óptimo";

  const sys = state.system ?? {
    pause_when_taken_off: null,
    auto_power_off: null,
    touch_panel_enabled: null,
    sidetone_enabled: null,
  };
  const mp = state.multipoint ?? { enabled: null, devices: [] };

  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={MOTION_TRANSITION}
      style={{ display: "flex", flexDirection: "column", gap: 16 }}
    >
      <section className="card-tinted card-compact" aria-label="Estado de batería">
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 18,
            flexWrap: "wrap",
          }}
        >
          <BatteryRing battery={bat} size={96} />

          <div style={{ flex: 1, minWidth: 220, display: "flex", flexDirection: "column", gap: 8 }}>
            <div className="meta-row" style={{ flexWrap: "wrap" }}>
              <h2 className="card-title">Batería del auricular</h2>
              <span className={`pill ${pillClass}`}>
                {bat?.charging ? (
                  <BatteryCharging size={13} aria-hidden="true" />
                ) : (
                  <Zap size={13} aria-hidden="true" />
                )}
                <TextMorph duration={ANIMATION_MS} ease={ANIMATION_EASE_CSS}>
                  {batteryStatusText}
                </TextMorph>
              </span>
            </div>

            <p className="card-desc" style={{ margin: 0 }}>
              Modelo de diadema (WH-1000XM6): batería única integrada, sin estuche con carga reportada.
            </p>

            <div className="meta-row" style={{ flexWrap: "wrap", paddingTop: 2 }}>
              <span
                className="muted"
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 6,
                  fontSize: 12,
                  fontWeight: 600,
                }}
              >
                <Headphones size={14} aria-hidden="true" />
                {bat?.charging ? "Alimentación USB-C activa" : "Uso inalámbrico"}
              </span>
              {state.info.firmware_version && (
                <span className="pill pill-muted mono" style={{ fontSize: 11 }}>
                  FW {state.info.firmware_version}
                </span>
              )}
            </div>
          </div>
        </div>
      </section>

      <div className="grid-2">
        <section className="card">
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            <span
              aria-hidden="true"
              style={{
                width: 38,
                height: 38,
                borderRadius: 13,
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                background: "var(--md-primary-container)",
                color: "var(--md-on-primary-container)",
                flexShrink: 0,
              }}
            >
              <Settings2 size={19} />
            </span>
            <div>
              <h2 className="card-title">Ajustes del Sistema</h2>
              <p className="card-desc">Sensores, controles táctiles y energía</p>
            </div>
          </div>

          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 600, fontSize: 13 }}>
                Pausa al quitarse los auriculares
              </div>
              <div className="muted" style={{ fontSize: 12 }}>
                Sensor de uso
              </div>
            </div>
            <M3Switch
              checked={Boolean(sys.pause_when_taken_off)}
              ariaLabel="Pausa al quitarse los auriculares"
              onChange={() => void store.toggleWearPause()}
            />
          </div>

          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 600, fontSize: 13 }}>
                Panel táctil derecho
              </div>
              <div className="muted" style={{ fontSize: 12 }}>
                Gestos y volumen
              </div>
            </div>
            <M3Switch
              checked={Boolean(sys.touch_panel_enabled)}
              ariaLabel="Panel táctil derecho"
              onChange={() => void store.toggleTouchPanel()}
            />
          </div>

          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 600, fontSize: 13 }}>
                Sidetone en llamadas
              </div>
              <div className="muted" style={{ fontSize: 12 }}>
                Retorno de tu propia voz
              </div>
            </div>
            <M3Switch
              checked={Boolean(sys.sidetone_enabled)}
              ariaLabel="Sidetone en llamadas"
              onChange={() => void store.toggleSidetone()}
            />
          </div>

          <div
            className="setting-row"
            style={{
              flexDirection: "column",
              alignItems: "stretch",
              gap: 8,
            }}
          >
            <label
              htmlFor="auto-power-off"
              style={{
                fontWeight: 600,
                fontSize: 13,
                display: "inline-flex",
                alignItems: "center",
                gap: 6,
              }}
            >
              <Power size={14} aria-hidden="true" />
              Apagado automático
            </label>
            <select
              id="auto-power-off"
              className="select"
              value={sys.auto_power_off ?? "off"}
              onChange={(e) =>
                void store.setAutoPowerOff(
                  e.target.value as AutoPowerOffTimeout
                )
              }
            >
              {AUTO_POWER_OFF_OPTIONS.map((opt) => (
                <option key={opt.value} value={opt.value}>
                  {opt.label}
                </option>
              ))}
            </select>
          </div>
        </section>

        <section className="card">
          <div className="card-head">
            <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
              <span
                aria-hidden="true"
                style={{
                  width: 38,
                  height: 38,
                  borderRadius: 13,
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  background: mp.enabled
                    ? "var(--md-tertiary-container)"
                    : "var(--md-surface-container-highest)",
                  color: mp.enabled
                    ? "var(--md-on-tertiary-container)"
                    : "var(--md-on-surface-variant)",
                  flexShrink: 0,
                  transition: "background-color 220ms ease, color 220ms ease",
                }}
              >
                <Radio size={19} />
              </span>
              <div>
                <h2 className="card-title">Multipoint</h2>
                <p className="card-desc">Conecta 2 dispositivos a la vez</p>
              </div>
            </div>
            <M3Switch
              checked={Boolean(mp.enabled)}
              ariaLabel="Multipoint"
              onChange={() => void store.toggleMultipoint()}
            />
          </div>

          <div
            style={{
              display: "flex",
              flexDirection: "column",
              gap: 10,
              opacity: mp.enabled ? 1 : 0.58,
              transition: "opacity 220ms ease",
            }}
          >
            {mp.devices.length === 0 ? (
              <p className="card-desc">
                Sin dispositivos Multipoint reportados por el auricular.
              </p>
            ) : (
              mp.devices.map((d) => {
                const looksMobile = /phone|pixel|iphone|galaxy|android|mobile/i.test(
                  d.name
                );
                const DeviceIcon = looksMobile ? Smartphone : Laptop;
                return (
                  <div
                    key={d.address}
                    className={`setting-row ${d.active_playback ? "active-host" : ""}`}
                    style={{ flexWrap: "wrap" }}
                  >
                    <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
                      <DeviceIcon size={17} aria-hidden="true" style={{ flexShrink: 0 }} />
                      <div style={{ minWidth: 0 }}>
                        <div
                          style={{
                            display: "flex",
                            alignItems: "center",
                            gap: 8,
                            flexWrap: "wrap",
                          }}
                        >
                          <span style={{ fontWeight: 600, fontSize: 13 }}>
                            {d.name}
                          </span>
                          {d.active_playback && (
                            <span className="pill pill-primary">Activo</span>
                          )}
                        </div>
                        <div
                          className="mono"
                          style={{
                            fontSize: 12,
                            opacity: 0.84,
                            marginTop: 2,
                          }}
                        >
                          {d.address} · {d.connected ? "Conectado" : "Emparejado"}
                        </div>
                      </div>
                    </div>

                    <div style={{ display: "flex", gap: 6 }}>
                      {!d.active_playback && (
                        <button
                          type="button"
                          className="btn btn-primary state-layer"
                          onClick={() => void store.switchMultipoint(d.address)}
                        >
                          Activar
                        </button>
                      )}
                      {d.connected && (
                        <button
                          type="button"
                          className="btn btn-outlined state-layer"
                          style={{ color: "inherit" }}
                          onClick={() =>
                            void store.disconnectMultipoint(d.address)
                          }
                        >
                          Desconectar
                        </button>
                      )}
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </section>
      </div>

      <section className="card card-compact">
        <div className="card-head">
          <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
            <span
              aria-hidden="true"
              style={{
                width: 38,
                height: 38,
                borderRadius: 13,
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                background: "var(--md-secondary-container)",
                color: "var(--md-on-secondary-container)",
                flexShrink: 0,
              }}
            >
              <Palette size={19} />
            </span>
            <div>
              <h3 className="card-title">Apariencia y Conexión</h3>
              <p className="card-desc">
                Tema oscuro/claro/sistema y acento de color (disponible en escritorio y Android).
              </p>
            </div>
          </div>
          <button
            type="button"
            className="btn btn-tonal state-layer"
            onClick={() => store.setConnectionModalOpen(true)}
          >
            <Bluetooth size={15} aria-hidden="true" />
            Gestionar Bluetooth
          </button>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <span className="muted" style={{ fontWeight: 600, fontSize: 13 }}>
            Paleta de color
          </span>
          <ColorSeedPicker theme={theme} />
        </div>

        <div className="meta-row" style={{ flexWrap: "wrap", paddingTop: 4 }}>
          <span className="muted" style={{ fontWeight: 600, fontSize: 13 }}>
            Tema
          </span>
          <ThemeModeSegmented theme={theme} />
        </div>
      </section>
    </motion.div>
  );
}
