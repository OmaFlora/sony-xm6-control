import { escapeHtml, ICONS, renderSwitch } from "../components/ui";
import type { AppStore } from "../state/store";
import type {
  AdaptiveSensitivity,
  DeviceState,
  NoiseControlMode,
  SpeakToChatSensitivity,
  SpeakToChatTimeout,
} from "../types";

/** Renderiza controles de ANC, Sonido Ambiente 1–20, DSEE Extreme y Speak-to-Chat. */
export function renderNoiseView(store: AppStore, st: DeviceState): string {
  const nc = st.noise_control ?? {
    mode: "noise_cancelling" as NoiseControlMode,
    ambient_level: store.state.lastAmbientLevel,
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
  const displayAmb =
    nc.ambient_level >= 1 && nc.ambient_level <= 20 ? nc.ambient_level : store.state.lastAmbientLevel;

  return `
    <div class="view-animate" style="display:flex; flex-direction:column; gap:16px;">
      ${store.state.profiles.length > 0 ? `
        <section aria-label="Perfiles rápidos" class="quick-profiles-bar">
          <span class="muted" style="font-size:12px; font-weight:600; white-space:nowrap;">Perfiles:</span>
          ${store.state.profiles
            .map(
              (p) => `
            <button type="button" class="quick-profile-pill state-layer"
                    data-apply-profile="${escapeHtml(p.name)}"
                    title="${escapeHtml(p.description || "Aplicar perfil")}">
              ${escapeHtml(p.name)}
            </button>`
            )
            .join("")}
        </section>` : ""}

      <section class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">Control de Ruido</h2>
            <p class="card-desc">Cambia de modo al instante · atajos de escritorio: 1, 2 y 3</p>
          </div>
          <button type="button" id="btn-quick-refresh" class="btn btn-outlined state-layer" title="Leer estado actual">
            ${ICONS.refresh} Refrescar
          </button>
        </div>

        <div class="segmented" role="radiogroup" aria-label="Modo de control de ruido">
          <button type="button" class="seg-btn state-layer ${nc.mode === "noise_cancelling" ? "active" : ""}"
                  role="radio" aria-checked="${nc.mode === "noise_cancelling"}" data-nc-mode="noise_cancelling">
            ${nc.mode === "noise_cancelling" ? ICONS.check : ""} <span>ANC</span>
          </button>
          <button type="button" class="seg-btn state-layer ${nc.mode === "ambient" ? "active" : ""}"
                  role="radio" aria-checked="${nc.mode === "ambient"}" data-nc-mode="ambient">
            ${nc.mode === "ambient" ? ICONS.check : ""} <span>Sonido Ambiente</span>
          </button>
          <button type="button" class="seg-btn state-layer ${nc.mode === "off" ? "active" : ""}"
                  role="radio" aria-checked="${nc.mode === "off"}" data-nc-mode="off">
            ${nc.mode === "off" ? ICONS.check : ""} <span>Apagado</span>
          </button>
        </div>

        <div class="subcard ${isAmb ? "" : "hidden"}">
          <div class="meta-row">
            <div>
              <div style="font-weight:700; font-size:14px;">Nivel de Sonido Ambiente</div>
              <div class="muted" style="font-size:13px;">Transparencia gradual del entorno (1–20)</div>
            </div>
            <div class="mono tabular metric-big" id="ambient-readout">${displayAmb}<span class="metric-unit"> / 20</span></div>
          </div>

          <input id="ambient-slider" type="range" min="1" max="20" value="${displayAmb}"
                 aria-label="Nivel de sonido ambiente" class="m3-slider" />

          <div class="grid-2">
            <div class="subrow">
              <div>
                <div style="font-weight:600; font-size:13px;">Enfoque en Voz</div>
                <div class="muted" style="font-size:12px;">Prioriza voces humanas</div>
              </div>
              ${renderSwitch("focus_on_voice", nc.focus_on_voice, "Enfoque en Voz")}
            </div>
            <div class="subrow">
              <div>
                <div style="font-weight:600; font-size:13px;">Auto Ambient</div>
                <div class="muted" style="font-size:12px;">Ajuste adaptativo XM6</div>
              </div>
              ${renderSwitch("auto_ambient", nc.auto_ambient, "Auto Ambient")}
            </div>
          </div>

          ${nc.auto_ambient ? `
            <div class="meta-row" style="flex-wrap:wrap; padding-top:4px;">
              <span class="muted" style="font-size:13px; font-weight:600;">Sensibilidad adaptativa</span>
              <div class="chips" role="radiogroup" aria-label="Sensibilidad adaptativa">
                ${(
                  [
                    ["standard", "Estándar"],
                    ["high", "Alta"],
                    ["low", "Baja"],
                  ] as const
                )
                  .map(
                    ([v, lbl]) => `
                  <button type="button" class="chip state-layer ${nc.adaptive_sensitivity === v ? "active" : ""}"
                          role="radio" aria-checked="${nc.adaptive_sensitivity === v}" data-adapt-sens="${v}">
                    ${nc.adaptive_sensitivity === v ? ICONS.check : ""} ${lbl}
                  </button>`
                  )
                  .join("")}
              </div>
            </div>` : ""}
        </div>
      </section>

      <div class="grid-2">
        <section class="card" style="justify-content:space-between;">
          <div class="card-head">
            <div>
              <h3 class="card-title">DSEE Extreme</h3>
              <p class="card-desc">Escalado de audio comprimido en tiempo real.</p>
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
              <p class="card-desc">Pausa la música y abre sonido ambiente al hablar.</p>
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
              Tiempo de cierre
              <select id="stc-timeout" class="select">
                <option value="short" ${stc.timeout === "short" ? "selected" : ""}>Corto (~5s)</option>
                <option value="standard" ${stc.timeout === "standard" ? "selected" : ""}>Estándar (~15s)</option>
                <option value="long" ${stc.timeout === "long" ? "selected" : ""}>Largo (~30s)</option>
                <option value="off" ${stc.timeout === "off" ? "selected" : ""}>Manual</option>
              </select>
            </label>
          </div>
        </section>
      </div>
    </div>`;
}

/** Vincula eventos de control de ruido, DSEE y Speak-to-Chat. */
export function bindNoiseEvents(store: AppStore): void {
  const quickRefresh = document.getElementById("btn-quick-refresh");
  if (quickRefresh) {
    quickRefresh.onclick = () =>
      store.runAction("Refrescar estado", async () => {
        await store.refreshAll(true);
        store.showToast("Estado actualizado");
      });
  }

  document.querySelectorAll<HTMLButtonElement>("[data-nc-mode]").forEach((btn) => {
    btn.onclick = () => void store.applyNoiseMode(btn.dataset.ncMode as NoiseControlMode);
  });

  const ambSlider = document.getElementById("ambient-slider") as HTMLInputElement | null;
  if (ambSlider) {
    ambSlider.oninput = () => {
      const readout = document.getElementById("ambient-readout");
      if (readout) readout.innerHTML = `${ambSlider.value}<span class="metric-unit"> / 20</span>`;
    };
    ambSlider.onchange = () =>
      store.runAction("Nivel Sonido Ambiente", async () => {
        const current = store.state.deviceState?.noise_control ?? {
          mode: "ambient",
          ambient_level: store.state.lastAmbientLevel,
          focus_on_voice: false,
          auto_ambient: false,
          adaptive_sensitivity: "standard",
        };
        const updated = await store.api.setNoiseControl({
          ...current,
          mode: "ambient",
          ambient_level: Number(ambSlider.value),
        });
        store.rememberAmbientLevel(updated);
        if (store.state.deviceState) store.state.deviceState.noise_control = updated;
        store.logEvent(`Sonido Ambiente → ${updated.ambient_level}/20`, updated);
      });
  }

  document.querySelectorAll<HTMLButtonElement>("[data-adapt-sens]").forEach((btn) => {
    btn.onclick = () =>
      store.runAction("Sensibilidad adaptativa", async () => {
        const nc = store.state.deviceState?.noise_control;
        if (!nc || !store.state.deviceState) return;
        const updated = await store.api.setNoiseControl({
          ...nc,
          mode: "ambient",
          ambient_level: Math.max(1, nc.ambient_level || store.state.lastAmbientLevel),
          adaptive_sensitivity: btn.dataset.adaptSens as AdaptiveSensitivity,
        });
        store.rememberAmbientLevel(updated);
        store.state.deviceState.noise_control = updated;
        store.logEvent(`Sensibilidad adaptativa → ${updated.adaptive_sensitivity}`, updated);
      });
  });

  const stcSens = document.getElementById("stc-sens") as HTMLSelectElement | null;
  if (stcSens) {
    stcSens.onchange = () =>
      store.runAction("Sensibilidad Speak-to-Chat", async () => {
        const cur = store.state.deviceState?.speak_to_chat ?? {
          enabled: false,
          sensitivity: "auto",
          timeout: "standard",
        };
        const updated = await store.api.setSpeakToChat({
          ...cur,
          sensitivity: stcSens.value as SpeakToChatSensitivity,
        });
        if (store.state.deviceState) store.state.deviceState.speak_to_chat = updated;
        store.logEvent(`Speak-to-Chat sensibilidad → ${updated.sensitivity}`, updated);
      });
  }

  const stcTimeout = document.getElementById("stc-timeout") as HTMLSelectElement | null;
  if (stcTimeout) {
    stcTimeout.onchange = () =>
      store.runAction("Cierre Speak-to-Chat", async () => {
        const cur = store.state.deviceState?.speak_to_chat ?? {
          enabled: false,
          sensitivity: "auto",
          timeout: "standard",
        };
        const updated = await store.api.setSpeakToChat({
          ...cur,
          timeout: stcTimeout.value as SpeakToChatTimeout,
        });
        if (store.state.deviceState) store.state.deviceState.speak_to_chat = updated;
        store.logEvent(`Speak-to-Chat cierre → ${updated.timeout}`, updated);
      });
  }
}
