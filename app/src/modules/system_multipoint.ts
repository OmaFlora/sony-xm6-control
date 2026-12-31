import { escapeHtml, renderSwitch } from "../components/ui";
import type { AppStore } from "../state/store";
import { renderAppearanceControls, type ThemeController } from "../theme/theme";
import type { AutoPowerOffTimeout, DeviceState } from "../types";
import { renderBatteryCard } from "./battery";

/** Renderiza ajustes del auricular, energía, Multipoint y apariencia (accesible también en Android). */
export function renderSystemView(st: DeviceState, theme: ThemeController): string {
  const sys = st.system ?? {
    pause_when_taken_off: null,
    auto_power_off: null,
    touch_panel_enabled: null,
    sidetone_enabled: null,
  };
  const mp = st.multipoint ?? { enabled: null, devices: [] };

  return `
    <div class="view-animate" style="display:flex; flex-direction:column; gap:16px;">
      ${renderBatteryCard(st.battery)}

      <div class="grid-2">
        <section class="card">
          <h2 class="card-title">Ajustes del Sistema</h2>
          <div class="setting-row">
            <div>
              <div style="font-weight:600; font-size:13px;">Pausa al quitarse los auriculares</div>
              <div class="muted" style="font-size:12px;">Sensor de uso</div>
            </div>
            ${renderSwitch("wear_pause", Boolean(sys.pause_when_taken_off), "Pausa al quitarse los auriculares")}
          </div>

          <div class="setting-row">
            <div>
              <div style="font-weight:600; font-size:13px;">Panel táctil derecho</div>
              <div class="muted" style="font-size:12px;">Gestos y volumen</div>
            </div>
            ${renderSwitch("touch_panel", Boolean(sys.touch_panel_enabled), "Panel táctil derecho")}
          </div>

          <div class="setting-row">
            <div>
              <div style="font-weight:600; font-size:13px;">Sidetone en llamadas</div>
              <div class="muted" style="font-size:12px;">Retorno de tu propia voz</div>
            </div>
            ${renderSwitch("sidetone", Boolean(sys.sidetone_enabled), "Sidetone en llamadas")}
          </div>

          <div class="setting-row" style="flex-direction:column; align-items:stretch; gap:8px;">
            <label for="auto-power-off" style="font-weight:600; font-size:13px;">Apagado automático</label>
            <select id="auto-power-off" class="select">
              ${(
                [
                  ["off", "Desactivado"],
                  ["when_taken_off", "Al quitarse los auriculares"],
                  ["after5_min", "5 minutos"],
                  ["after30_min", "30 minutos"],
                  ["after1_hour", "1 hora"],
                  ["after3_hours", "3 horas"],
                ] as const
              )
                .map(([v, l]) => `<option value="${v}" ${sys.auto_power_off === v ? "selected" : ""}>${l}</option>`)
                .join("")}
            </select>
          </div>
        </section>

        <section class="card">
          <div class="card-head">
            <div>
              <h2 class="card-title">Multipoint</h2>
              <p class="card-desc">Conecta 2 dispositivos a la vez</p>
            </div>
            ${renderSwitch("multipoint_enabled", Boolean(mp.enabled), "Multipoint")}
          </div>

          <div style="display:flex; flex-direction:column; gap:10px; opacity:${mp.enabled ? 1 : 0.55};">
            ${mp.devices.length === 0
              ? `<p class="card-desc">Sin dispositivos Multipoint reportados por el auricular.</p>`
              : mp.devices
                  .map(
                    (d) => `
                <div class="setting-row ${d.active_playback ? "active-host" : ""}" style="flex-wrap:wrap;">
                  <div style="min-width:0;">
                    <div style="display:flex; align-items:center; gap:8px; flex-wrap:wrap;">
                      <span style="font-weight:600; font-size:13px;">${escapeHtml(d.name)}</span>
                      ${d.active_playback ? `<span class="pill pill-primary">Activo</span>` : ""}
                    </div>
                    <div class="mono" style="font-size:12px; opacity:0.84; margin-top:2px;">
                      ${escapeHtml(d.address)} · ${d.connected ? "Conectado" : "Emparejado"}
                    </div>
                  </div>
                  <div style="display:flex; gap:6px;">
                    ${!d.active_playback ? `<button type="button" class="btn btn-primary state-layer" data-mp-switch="${escapeHtml(d.address)}">Activar</button>` : ""}
                    ${d.connected ? `<button type="button" class="btn btn-outlined state-layer" style="color:inherit;" data-mp-disconnect="${escapeHtml(d.address)}">Desconectar</button>` : ""}
                  </div>
                </div>`
                  )
                  .join("")}
          </div>
        </section>
      </div>

      <section class="card card-compact">
        <div class="card-head">
          <div>
            <h3 class="card-title">Apariencia y Conexión</h3>
            <p class="card-desc">Tema oscuro/claro/sistema y acento de color (disponible en escritorio y Android).</p>
          </div>
          <button type="button" data-open-connection class="btn btn-tonal state-layer">Gestionar Bluetooth</button>
        </div>
        ${renderAppearanceControls(theme)}
      </section>
    </div>`;
}

/** Vincula eventos de apagado automático y acciones sobre hosts Multipoint. */
export function bindSystemEvents(store: AppStore): void {
  const apoSel = document.getElementById("auto-power-off") as HTMLSelectElement | null;
  if (apoSel) {
    apoSel.onchange = () =>
      store.runAction("Apagado automático", async () => {
        const updated = await store.api.setAutoPowerOff(apoSel.value as AutoPowerOffTimeout);
        if (store.state.deviceState) store.state.deviceState.system = updated;
        store.logEvent(`Apagado automático → ${updated.auto_power_off}`, updated);
      });
  }

  document.querySelectorAll<HTMLButtonElement>("[data-mp-switch]").forEach((btn) => {
    btn.onclick = () =>
      store.runAction("Conmutar Multipoint", async () => {
        const addr = btn.dataset.mpSwitch!;
        if (!store.state.deviceState) return;
        store.state.deviceState.multipoint = await store.api.switchMultipointDevice(addr);
        store.logEvent(`Multipoint activo → ${addr}`, store.state.deviceState.multipoint);
      });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-mp-disconnect]").forEach((btn) => {
    btn.onclick = () =>
      store.runAction("Desconectar Multipoint", async () => {
        const addr = btn.dataset.mpDisconnect!;
        if (!store.state.deviceState) return;
        store.state.deviceState.multipoint = await store.api.disconnectMultipointDevice(addr);
        store.logEvent(`Multipoint desconectado → ${addr}`, store.state.deviceState.multipoint);
      });
  });
}
