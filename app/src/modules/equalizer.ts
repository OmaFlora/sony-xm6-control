import { escapeHtml, ICONS } from "../components/ui";
import { buildEqCurveSvg } from "../eq_svg";
import type { AppStore } from "../state/store";
import {
  EQ_BAND_LABELS,
  EQ_PRESET_CATALOG,
  formatEqPresetLabel,
  isEditablePreset,
  type DeviceState,
  type EqPresetId,
} from "../types";

let eqSendTimer: number | undefined;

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

/** Devuelve los presets reportados por el auricular (o los 8 presets oficiales del WH-1000XM6). */
function resolveSupportedPresets(st: DeviceState, activePreset: EqPresetId): Array<{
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
      list.push({ id, label: formatEqPresetLabel(id), editable: isEditablePreset(id) });
    }
  }
  return list;
}

/** Renderiza la vista del ecualizador de 10 bandas con curva SVG y presets. */
export function renderEqView(st: DeviceState): string {
  const eq = st.eq ?? { preset: "custom" as EqPresetId, bands_db: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] };
  const bands = eq.bands_db.length === 10 ? eq.bands_db : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
  const editable = isEditablePreset(eq.preset);
  const presets = resolveSupportedPresets(st, eq.preset);

  return `
    <section class="card view-animate">
      <div class="card-head">
        <div>
          <h2 class="card-title">${escapeHtml(formatEqPresetLabel(eq.preset))}</h2>
          <p class="card-desc">
            ${editable
              ? "Preset editable · ajusta las 10 bandas (-6 a +6 dB) en tiempo real."
              : "Preset de fábrica · elige Custom, Custom 1 o Custom 2 para editar bandas."}
          </p>
        </div>
        ${editable ? `<button type="button" id="eq-flat-btn" class="btn btn-tonal state-layer">Restablecer 0 dB</button>` : ""}
      </div>

      <div id="eq-svg-host" class="eq-svg-box">${buildEqCurveSvg(bands)}</div>

      <div class="eq-faders-scroll">
        <div class="eq-faders-grid">
          ${bands
            .map(
              (db, i) => `
            <div class="eq-band-col">
              <span id="eq-val-${i}" class="mono tabular" style="font-size:13px; font-weight:700; color:${
                editable ? "var(--md-primary)" : "var(--md-on-surface-variant)"
              };">
                ${db > 0 ? `+${db}` : db}
              </span>
              <div class="eq-fader-wrap">
                <input type="range" min="-6" max="6" step="1" value="${db}"
                       aria-label="Banda ${EQ_BAND_LABELS[i]} Hz"
                       data-eq-band="${i}" ${editable ? "" : "disabled"} class="eq-vertical" />
              </div>
              <span class="mono muted" style="font-size:12px;">${EQ_BAND_LABELS[i]}</span>
            </div>`
            )
            .join("")}
        </div>
      </div>

      <div style="display:flex; flex-direction:column; gap:8px; padding-top:4px;">
        <span class="muted" style="font-size:13px; font-weight:600;">Presets soportados por el auricular</span>
        <div class="chips">
          ${presets
            .map(
              (p) => `
            <button type="button" class="chip state-layer ${eqPresetKey(p.id) === eqPresetKey(eq.preset) ? "active" : ""}" data-eq-preset="${typeof p.id === "string" ? p.id : ""}">
              ${eqPresetKey(p.id) === eqPresetKey(eq.preset) ? ICONS.check : ""} ${escapeHtml(p.label)}${p.editable ? " ✎" : ""}
            </button>`
            )
            .join("")}
        </div>
      </div>
    </section>`;
}

/** Vincula eventos de presets, faders de 10 bandas (con debounce) y restablecimiento plano. */
export function bindEqEvents(store: AppStore): void {
  document.querySelectorAll<HTMLButtonElement>("[data-eq-preset]").forEach((btn) => {
    btn.onclick = () =>
      store.runAction("Preset EQ", async () => {
        window.clearTimeout(eqSendTimer);
        const updated = await store.api.setEqPreset(btn.dataset.eqPreset as EqPresetId);
        if (store.state.deviceState) store.state.deviceState.eq = updated;
        store.logEvent(`EQ preset → ${formatEqPresetLabel(updated.preset)}`, updated);
      });
  });

  document.querySelectorAll<HTMLInputElement>("[data-eq-band]").forEach((input) => {
    input.oninput = () => {
      const st = store.state.deviceState;
      if (!st?.eq || !isEditablePreset(st.eq.preset)) return;

      const idx = Number(input.dataset.eqBand);
      const val = Number(input.value);
      const bands = st.eq.bands_db.length === 10 ? [...st.eq.bands_db] : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
      bands[idx] = val;
      st.eq.bands_db = bands;

      // Actualización inmediata sin reconstruir el DOM para no interrumpir el arrastre táctil.
      const lbl = document.getElementById(`eq-val-${idx}`);
      if (lbl) lbl.textContent = val > 0 ? `+${val}` : String(val);
      const svgHost = document.getElementById("eq-svg-host");
      if (svgHost) svgHost.innerHTML = buildEqCurveSvg(bands);

      const targetPreset = st.eq.preset;
      window.clearTimeout(eqSendTimer);
      eqSendTimer = window.setTimeout(() => {
        void store.runAction("Bandas EQ", async () => {
          const cur = store.state.deviceState?.eq;
          if (!cur || cur.preset !== targetPreset || !isEditablePreset(targetPreset)) return;
          const latest = cur.bands_db.length === 10 ? [...cur.bands_db] : bands;
          const updated = await store.api.setEqBands(targetPreset, latest);
          if (store.state.deviceState) store.state.deviceState.eq = updated;
          store.logEvent(`EQ bandas (${formatEqPresetLabel(updated.preset)})`, updated);
        });
      }, 160);
    };
  });

  const flatBtn = document.getElementById("eq-flat-btn");
  if (flatBtn) {
    flatBtn.onclick = () =>
      store.runAction("Restablecer EQ", async () => {
        window.clearTimeout(eqSendTimer);
        const eq = store.state.deviceState?.eq;
        if (!eq || !isEditablePreset(eq.preset)) return;
        const updated = await store.api.setEqBands(eq.preset, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        if (store.state.deviceState) store.state.deviceState.eq = updated;
        store.logEvent(`EQ ${formatEqPresetLabel(updated.preset)} → plano (0 dB)`, updated);
        store.showToast("Ecualizador restablecido a 0 dB");
      });
  }
}
