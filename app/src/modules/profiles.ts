import { escapeHtml } from "../components/ui";
import type { AppStore } from "../state/store";
import type { DeviceState } from "../types";

function buildCurrentProfileJson(st: DeviceState): string {
  return JSON.stringify(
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
}

/** Renderiza la gestión de perfiles de sonido (tarjetas, guardado, importación y copia JSON). */
export function renderProfilesView(store: AppStore, st: DeviceState): string {
  const previewJson = buildCurrentProfileJson(st);
  const { profiles } = store.state;

  return `
    <div class="grid-profiles view-animate">
      <div style="display:flex; flex-direction:column; gap:12px;">
        ${profiles.length === 0
          ? `<section class="card card-compact"><p class="card-desc">Aún no hay perfiles guardados. Crea el primero desde el formulario para alternar ajustes en un toque.</p></section>`
          : profiles
              .map(
                (p) => `
            <section class="card card-compact">
              <div class="card-head" style="align-items:center;">
                <div style="min-width:0;">
                  <div class="card-title" style="font-size:15px;">${escapeHtml(p.name)}</div>
                  <p class="card-desc">${escapeHtml(p.description || "Perfil guardado")}</p>
                </div>
                <div style="display:flex; gap:8px; flex-wrap:wrap;">
                  <button type="button" class="btn btn-primary state-layer" data-apply-profile="${escapeHtml(p.name)}">Aplicar</button>
                  <button type="button" class="btn btn-danger state-layer" data-delete-profile="${escapeHtml(p.name)}">Eliminar</button>
                </div>
              </div>
            </section>`
              )
              .join("")}
      </div>

      <div style="display:flex; flex-direction:column; gap:14px;">
        <section class="card card-compact">
          <h3 class="card-title" style="font-size:15px;">Guardar estado actual</h3>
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
            <summary>Exportar estado actual (JSON)</summary>
            <div style="display:flex; flex-direction:column; gap:10px; padding-top:8px;">
              <button type="button" id="prof-copy-btn" class="btn btn-outlined state-layer" style="align-self:flex-start;">Copiar JSON</button>
              <pre class="log-pre mono">${escapeHtml(previewJson)}</pre>
            </div>
          </details>
        </section>
      </div>
    </div>`;
}

/** Vincula eventos de aplicar, eliminar, guardar, importar y copiar perfiles JSON. */
export function bindProfilesEvents(store: AppStore): void {
  document.querySelectorAll<HTMLButtonElement>("[data-apply-profile]").forEach((btn) => {
    btn.onclick = () =>
      store.runAction("Aplicar perfil", async () => {
        const name = btn.dataset.applyProfile!;
        store.state.quickOpen = false;
        store.state.deviceState = await store.api.applyProfile(name);
        store.rememberAmbientLevel(store.state.deviceState.noise_control);
        store.logEvent(`Perfil '${name}' aplicado`, { name });
        store.showToast(`Perfil '${name}' aplicado`);
      });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-delete-profile]").forEach((btn) => {
    btn.onclick = () =>
      store.runAction("Eliminar perfil", async () => {
        const name = btn.dataset.deleteProfile!;
        await store.api.deleteProfile(name);
        store.state.profiles = await store.api.listProfiles();
        store.showToast(`Perfil '${name}' eliminado`);
      });
  });

  const saveBtn = document.getElementById("prof-save-btn");
  if (saveBtn) {
    saveBtn.onclick = () =>
      store.runAction("Guardar perfil", async () => {
        const nameEl = document.getElementById("prof-name") as HTMLInputElement;
        const descEl = document.getElementById("prof-desc") as HTMLInputElement;
        const name = nameEl.value.trim();
        if (!name) throw new Error("Indica un nombre válido (letras, números, '-' o '_').");
        const saved = await store.api.saveCurrentProfile(name, descEl.value.trim() || null);
        store.state.profiles = await store.api.listProfiles();
        store.logEvent(`Perfil '${saved.name}' guardado`, saved);
        store.showToast(`Perfil '${saved.name}' guardado`);
      });
  }

  const importBtn = document.getElementById("prof-import-btn");
  if (importBtn) {
    importBtn.onclick = () =>
      store.runAction("Importar perfil", async () => {
        const area = document.getElementById("prof-import-json") as HTMLTextAreaElement;
        const imported = await store.api.importProfileJson(area.value);
        store.state.profiles = await store.api.listProfiles();
        store.logEvent(`Perfil '${imported.name}' importado`, imported);
        store.showToast(`Perfil '${imported.name}' importado`);
      });
  }

  const copyBtn = document.getElementById("prof-copy-btn");
  if (copyBtn) {
    copyBtn.onclick = () =>
      store.runAction("Copiar JSON", async () => {
        if (!store.state.deviceState) return;
        const json = buildCurrentProfileJson(store.state.deviceState);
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
          if (!copied) throw new Error("Portapapeles no disponible en este WebView.");
        }
        store.showToast("JSON copiado al portapapeles");
      });
  }
}
