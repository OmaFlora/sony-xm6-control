import NumberFlow from "@number-flow/react";
import { type CSSProperties, useEffect, useMemo, useRef } from "react";
import { motion } from "framer-motion";
import { Check, Pencil, RotateCcw, Sliders } from "lucide-react";
import { TextMorph } from "torph/react";
import { buildEqCurveSvg } from "../eq_svg";
import {
  ANIMATION_EASE_CSS,
  ANIMATION_MS,
  MOTION_TRANSITION,
  NUMBER_FLOW_OPACITY_TIMING,
  NUMBER_FLOW_TIMING,
} from "../lib/motion";
import type { AppStore } from "../state/store";
import {
  EQ_BAND_LABELS,
  EQ_PRESET_CATALOG,
  formatEqPresetLabel,
  isEditablePreset,
  type DeviceState,
  type EqPresetId,
} from "../types";

const XM6_DEFAULT_PRESETS: readonly EqPresetId[] = [
  "off",
  "heavy",
  "clear",
  "hard",
  "soft",
  "custom",
  "custom1",
  "custom2",
];

function eqPresetKey(id: EqPresetId): string {
  return typeof id === "string" ? id : `unknown:${id.unknown}`;
}

function resolveSupportedPresets(
  st: DeviceState,
  activePreset: EqPresetId
): Array<{
  id: EqPresetId;
  label: string;
  editable: boolean;
}> {
  const reported = st.eq_capabilities?.presets;
  const source: readonly EqPresetId[] =
    reported && reported.length > 0 ? reported : XM6_DEFAULT_PRESETS;

  const byKey = new Map(EQ_PRESET_CATALOG.map((p) => [eqPresetKey(p.id), p]));
  const seen = new Set<string>();
  const list: Array<{ id: EqPresetId; label: string; editable: boolean }> = [];

  for (const id of [...source, activePreset]) {
    const key = eqPresetKey(id);
    if (seen.has(key)) continue;
    seen.add(key);
    const known = byKey.get(key);
    if (known) {
      list.push(known);
    } else if (typeof id === "string") {
      list.push({
        id,
        label: formatEqPresetLabel(id),
        editable: isEditablePreset(id),
      });
    } else {
      list.push({
        id,
        label: formatEqPresetLabel(id),
        editable: false,
      });
    }
  }
  return list;
}

export function EqualizerView({
  store,
  state,
}: {
  store: AppStore;
  state: DeviceState;
}) {
  const eq = state.eq ?? {
    preset: "custom" as EqPresetId,
    bands_db: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  };
  const bands =
    eq.bands_db.length === 10
      ? eq.bands_db
      : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
  const editable = isEditablePreset(eq.preset);
  const presets = useMemo(
    () => resolveSupportedPresets(state, eq.preset),
    [state, eq.preset]
  );
  const curveSvg = useMemo(() => buildEqCurveSvg(bands), [bands]);

  const debounceRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    return () => {
      window.clearTimeout(debounceRef.current);
    };
  }, []);

  const handlePresetClick = (presetId: EqPresetId): void => {
    window.clearTimeout(debounceRef.current);
    void store.setEqPreset(presetId);
  };

  const handleBandChange = (index: number, value: number): void => {
    if (!editable) return;
    const nextBands = [...bands];
    nextBands[index] = value;
    store.setLocalEqBands(nextBands);

    const targetPreset = eq.preset;
    window.clearTimeout(debounceRef.current);
    debounceRef.current = window.setTimeout(() => {
      const currentEq = store.state.deviceState?.eq;
      if (
        !currentEq ||
        eqPresetKey(currentEq.preset) !== eqPresetKey(targetPreset) ||
        !isEditablePreset(targetPreset)
      ) {
        return;
      }
      const latest =
        currentEq.bands_db.length === 10 ? [...currentEq.bands_db] : nextBands;
      void store.setEqBands(targetPreset, latest);
    }, 160);
  };

  const handleResetFlat = (): void => {
    window.clearTimeout(debounceRef.current);
    void store.resetEqFlat();
  };

  return (
    <motion.section
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={MOTION_TRANSITION}
      className="card"
    >
      <div className="card-head">
        <div style={{ display: "flex", alignItems: "flex-start", gap: 12 }}>
          <span
            className="icon-badge"
            aria-hidden="true"
            style={{
              width: 42,
              height: 42,
              borderRadius: 14,
              display: "inline-flex",
              alignItems: "center",
              justifyContent: "center",
              background: editable
                ? "var(--md-primary-container)"
                : "var(--md-secondary-container)",
              color: editable
                ? "var(--md-on-primary-container)"
                : "var(--md-on-secondary-container)",
              flexShrink: 0,
            }}
          >
            <Sliders size={20} />
          </span>
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
              <h2 className="card-title">
                <TextMorph duration={ANIMATION_MS} ease={ANIMATION_EASE_CSS}>
                  {formatEqPresetLabel(eq.preset)}
                </TextMorph>
              </h2>
              <span className={`pill ${editable ? "pill-primary" : "pill-muted"}`}>
                {editable ? (
                  <>
                    <Pencil size={12} aria-hidden="true" />
                    Editable
                  </>
                ) : (
                  "De fábrica"
                )}
              </span>
            </div>
            <p className="card-desc">
              {editable
                ? "Preset editable · ajusta las 10 bandas (-6 a +6 dB) en tiempo real."
                : "Preset de fábrica · elige Custom, Custom 1 o Custom 2 para editar bandas."}
            </p>
          </div>
        </div>

        {editable && (
          <motion.button
            type="button"
            whileTap={{ scale: 0.96 }}
            className="btn btn-tonal state-layer"
            onClick={handleResetFlat}
          >
            <RotateCcw size={15} aria-hidden="true" />
            Restablecer 0 dB
          </motion.button>
        )}
      </div>

      <div
        className="eq-svg-box"
        style={{
          background:
            "linear-gradient(180deg, var(--md-surface-container-high) 0%, var(--md-surface-container-low) 100%)",
          borderColor:
            "color-mix(in srgb, var(--md-primary) 26%, var(--md-outline-variant))",
        }}
        dangerouslySetInnerHTML={{ __html: curveSvg }}
      />

      <div className="eq-faders-scroll">
        <div className="eq-faders-grid">
          {bands.map((db, i) => {
            const pct = ((db + 6) / 12) * 100;
            const bandAccent =
              i <= 2
                ? "var(--md-primary)"
                : i <= 6
                  ? "var(--md-secondary, var(--md-primary))"
                  : "var(--md-tertiary, var(--md-ok))";
            const valueColor = !editable
              ? "var(--md-on-surface-variant)"
              : db === 0
                ? "var(--md-on-surface)"
                : bandAccent;

            return (
              <div key={EQ_BAND_LABELS[i]} className="eq-band-col">
                <span
                  className="mono tabular"
                  style={{
                    fontSize: 13,
                    fontWeight: 700,
                    color: valueColor,
                  }}
                >
                  <NumberFlow
                    value={db}
                    format={{ signDisplay: "exceptZero" }}
                    transformTiming={NUMBER_FLOW_TIMING}
                    spinTiming={NUMBER_FLOW_TIMING}
                    opacityTiming={NUMBER_FLOW_OPACITY_TIMING}
                  />
                </span>
                <div className="eq-fader-wrap">
                  <input
                    type="range"
                    min={-6}
                    max={6}
                    step={1}
                    value={db}
                    disabled={!editable}
                    aria-label={`Banda ${EQ_BAND_LABELS[i]} Hz`}
                    className="eq-vertical"
                    style={
                      {
                        "--slider-pct": `${pct.toFixed(1)}%`,
                      } as CSSProperties
                    }
                    onChange={(e) => handleBandChange(i, Number(e.target.value))}
                  />
                </div>
                <span className="mono muted" style={{ fontSize: 12, fontWeight: 600 }}>
                  {EQ_BAND_LABELS[i]}
                </span>
              </div>
            );
          })}
        </div>
      </div>

      <div style={{ display: "flex", flexDirection: "column", gap: 10, paddingTop: 4 }}>
        <div
          className="muted"
          style={{
            display: "flex",
            alignItems: "center",
            gap: 6,
            fontSize: 13,
            fontWeight: 600,
          }}
        >
          <Sliders size={14} aria-hidden="true" />
          <span>Presets soportados por el auricular</span>
        </div>

        <div className="chips" role="radiogroup" aria-label="Presets de ecualizador">
          {presets.map((p) => {
            const key = eqPresetKey(p.id);
            const active = key === eqPresetKey(eq.preset);
            return (
              <motion.button
                key={key}
                type="button"
                role="radio"
                aria-checked={active}
                whileHover={{ y: -1 }}
                whileTap={{ scale: 0.96 }}
                className={`chip state-layer ${active ? "active" : ""}`}
                style={
                  active
                    ? {
                        background: p.editable
                          ? "var(--md-primary-container)"
                          : "var(--md-secondary-container)",
                        color: p.editable
                          ? "var(--md-on-primary-container)"
                          : "var(--md-on-secondary-container)",
                        borderColor: p.editable
                          ? "var(--md-primary)"
                          : "transparent",
                      }
                    : undefined
                }
                onClick={() => handlePresetClick(p.id)}
              >
                {active ? (
                  <Check size={14} aria-hidden="true" />
                ) : p.editable ? (
                  <Pencil size={13} aria-hidden="true" />
                ) : (
                  <Sliders size={13} aria-hidden="true" />
                )}
                <span>{p.label}</span>
              </motion.button>
            );
          })}
        </div>
      </div>
    </motion.section>
  );
}
