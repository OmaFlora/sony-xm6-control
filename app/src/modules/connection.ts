import { escapeHtml, ICONS } from "../components/ui";
import type { AppStore } from "../state/store";

/** Devuelve texto y clase de indicador para el estado actual del transporte. */
export function describeConnection(store: AppStore): { dotClass: string; label: string } {
  const { conn, loading } = store.state;
  if (loading) return { dotClass: "dot-sim", label: "Inicializando..." };
  if (!conn.connected) return { dotClass: "dot-off", label: "Desconectado" };
  if (conn.backend_kind === "mock") return { dotClass: "dot-sim", label: "Modo simulador" };
  if (conn.backend_kind === "direct") return { dotClass: "dot-ok", label: "Bluetooth directo" };
  return { dotClass: "dot-ok", label: "Conectado · xm6d" };
}

/** Banners contextuales claros para error, desconexión o modo simulador. */
export function renderStatusBanners(store: AppStore): string {
  const { conn, lastError, loading } = store.state;
  const blocks: string[] = [];

  if (lastError) {
    blocks.push(`
      <div class="status-banner banner-error" role="alert">
        <div class="status-banner-text"><strong>Error:</strong> <span>${escapeHtml(lastError)}</span></div>
        <div class="status-banner-actions">
          <button type="button" id="btn-retry-refresh" class="btn btn-outlined state-layer" style="color:inherit; border-color:currentColor;">Reintentar</button>
          <button type="button" id="btn-dismiss-error" class="btn btn-outlined state-layer" style="color:inherit; border-color:currentColor;">Cerrar</button>
        </div>
      </div>`);
  }

  if (!loading && !conn.connected) {
    blocks.push(`
      <div class="status-banner banner-warn" role="status">
        <div class="status-banner-text">
          <span class="dot dot-off"></span>
          <span><strong>Auriculares desconectados:</strong> selecciona un dispositivo emparejado o reconecta a <code>xm6d</code>.</span>
        </div>
        <div class="status-banner-actions">
          <button type="button" data-open-connection class="btn btn-primary state-layer">Gestionar conexión</button>
        </div>
      </div>`);
  } else if (!loading && conn.backend_kind === "mock") {
    blocks.push(`
      <div class="status-banner banner-warn" role="status">
        <div class="status-banner-text">
          <span class="dot dot-sim"></span>
          <span><strong>Modo simulador activo:</strong> los ajustes se prueban localmente y no se envían aún al auricular físico.</span>
        </div>
        <div class="status-banner-actions">
          <button type="button" data-open-connection class="btn btn-primary state-layer">Conectar auriculares</button>
          <button type="button" data-quick-conn="daemon" class="btn btn-outlined state-layer">Usar xm6d</button>
        </div>
      </div>`);
  }

  return blocks.join("");
}

/** Modal de conexión y selección de dispositivo Bluetooth accesible sin modo desarrollador. */
export function renderConnectionModal(store: AppStore): string {
  const { connectionModalOpen, conn, discovered } = store.state;
  if (!connectionModalOpen) return "";

  return `
    <div id="connection-backdrop" class="modal-backdrop" role="dialog" aria-modal="true" aria-label="Conexión de dispositivo">
      <div class="modal-card view-animate">
        <div class="card-head" style="align-items:center;">
          <div>
            <h2 class="card-title">Conexión Bluetooth y Dispositivos</h2>
            <p class="card-desc">Destino actual: <strong class="mono">${escapeHtml(conn.target_label)}</strong></p>
          </div>
          <button type="button" id="btn-close-connection" class="btn btn-outlined state-layer" aria-label="Cerrar diálogo">
            ${ICONS.close}
          </button>
        </div>

        <div class="quick-grid-3">
          <button type="button" class="btn ${conn.backend_kind === "daemon" ? "btn-primary" : "btn-tonal"} state-layer" data-quick-conn="daemon">Daemon xm6d</button>
          <button type="button" class="btn ${conn.backend_kind === "direct" ? "btn-primary" : "btn-tonal"} state-layer" data-quick-conn="direct">RFCOMM Directo</button>
          <button type="button" class="btn ${conn.backend_kind === "mock" ? "btn-primary" : "btn-outlined"} state-layer" data-quick-conn="mock">Simulador</button>
        </div>

        <div class="meta-row" style="padding-top:4px;">
          <span class="muted" style="font-size:13px; font-weight:600;">Dispositivos emparejados</span>
          <button type="button" id="btn-scan-bt" class="btn btn-outlined state-layer">${ICONS.bluetooth} Escanear</button>
        </div>

        <div style="display:flex; flex-direction:column; gap:8px;">
          ${discovered.length === 0
            ? `<p class="card-desc">Pulsa <strong>Escanear</strong> para detectar Sony WH-1000XM6 emparejados (MDR v2).</p>`
            : discovered
                .map(
                  (d) => `
              <div class="setting-row" style="flex-wrap:wrap;">
                <div>
                  <div style="font-weight:600; font-size:13px;">${escapeHtml(d.name)}</div>
                  <div class="mono muted" style="font-size:12px;">
                    ${escapeHtml(d.address)} · ${d.supports_mdr_v2 ? "MDR v2 (XM6)" : d.supports_mdr_v1 ? "MDR v1" : "Otro"}
                    ${d.connected ? " · Conectado" : ""}
                  </div>
                </div>
                <button type="button" class="btn btn-primary state-layer" data-connect-mac="${escapeHtml(d.address)}">Conectar</button>
              </div>`
                )
                .join("")}
        </div>
      </div>
    </div>`;
}

/** Vista técnica (solo visible en modo desarrollador): eventos en vivo y trazas hexadecimales. */
export function renderMonitorView(store: AppStore): string {
  const { conn, events } = store.state;
  return `
    <div class="grid-2 view-animate">
      <section class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">Eventos en Vivo (IPC / FFI)</h2>
            <p class="card-desc">Transporte: <strong class="mono">${escapeHtml(conn.backend_kind)}</strong> · ${escapeHtml(conn.target_label)}</p>
          </div>
          <button type="button" id="btn-refresh-state" class="btn btn-tertiary state-layer">${ICONS.refresh} Refrescar</button>
        </div>
        <div style="display:flex; flex-direction:column; gap:8px;">
          ${events.length === 0
            ? `<p class="card-desc">Aún no se han registrado eventos en esta sesión.</p>`
            : events
                .slice(0, 14)
                .map(
                  (ev) => `
              <div class="setting-row" style="flex-direction:column; align-items:stretch; gap:4px;">
                <div class="meta-row" style="font-size:13px;">
                  <strong>${escapeHtml(ev.summary)}</strong>
                  <span class="mono tabular muted" style="font-size:12px;">${ev.ts}</span>
                </div>
                <div class="mono muted" style="font-size:12px; word-break:break-all;">${escapeHtml(ev.raw_json)}</div>
              </div>`
                )
                .join("")}
        </div>
      </section>

      <section class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">Registro de Protocolo (Hex)</h2>
            <p class="card-desc">Últimas tramas capturadas por RingHexLogger (guardia segura activa).</p>
          </div>
          <button type="button" data-open-connection class="btn btn-outlined state-layer">Cambiar conexión</button>
        </div>
        <pre class="log-pre mono">${escapeHtml(conn.protocol_log_tail.join("\n") || "Sin tramas registradas.")}</pre>
      </section>
    </div>`;
}

/** Vincula los eventos de conexión, escaneo y reconexión. */
export function bindConnectionEvents(store: AppStore): void {
  document.querySelectorAll<HTMLElement>("[data-open-connection]").forEach((el) => {
    el.onclick = () => {
      store.state.quickOpen = false;
      store.state.connectionModalOpen = true;
      store.notify();
    };
  });

  const closeBtn = document.getElementById("btn-close-connection");
  if (closeBtn) {
    closeBtn.onclick = () => {
      store.state.connectionModalOpen = false;
      store.notify();
    };
  }

  const backdrop = document.getElementById("connection-backdrop");
  if (backdrop) {
    backdrop.onclick = (e) => {
      if (e.target === backdrop) {
        store.state.connectionModalOpen = false;
        store.notify();
      }
    };
  }

  const retryBtn = document.getElementById("btn-retry-refresh");
  if (retryBtn) {
    retryBtn.onclick = () =>
      store.runAction("Reintentar conexión", async () => {
        await store.refreshAll(true);
        store.showToast("Estado sincronizado");
      });
  }

  const dismissBtn = document.getElementById("btn-dismiss-error");
  if (dismissBtn) dismissBtn.onclick = () => store.clearError();

  const scanBtn = document.getElementById("btn-scan-bt");
  if (scanBtn) {
    scanBtn.onclick = () =>
      store.runAction("Escaneo Bluetooth", async () => {
        store.state.discovered = await store.api.scanDevices();
        store.logEvent(`Escaneo: ${store.state.discovered.length} dispositivos`, store.state.discovered);
      });
  }

  document.querySelectorAll<HTMLButtonElement>("[data-connect-mac]").forEach((btn) => {
    btn.onclick = () =>
      store.runAction("Conectar RFCOMM", async () => {
        const mac = btn.dataset.connectMac;
        store.state.deviceState = await store.api.connectDirect(mac);
        store.rememberAmbientLevel(store.state.deviceState.noise_control);
        store.state.conn = await store.api.getConnectionInfo();
        store.state.connectionModalOpen = false;
        store.showToast(`Conectado a ${mac ?? "WH-1000XM6"}`);
      });
  });

  document.querySelectorAll<HTMLButtonElement>("[data-quick-conn]").forEach((btn) => {
    btn.onclick = () => {
      const kind = btn.dataset.quickConn;
      store.state.quickOpen = false;
      if (kind === "daemon") {
        void store.runAction("Conectar a xm6d", async () => {
          store.state.deviceState = await store.api.connectDaemon();
          store.rememberAmbientLevel(store.state.deviceState.noise_control);
          store.state.conn = await store.api.getConnectionInfo();
          store.state.connectionModalOpen = false;
          store.showToast("Conectado al daemon compartido xm6d");
        });
      } else if (kind === "direct") {
        void store.runAction("Conectar RFCOMM directo", async () => {
          store.state.deviceState = await store.api.connectDirect();
          store.rememberAmbientLevel(store.state.deviceState.noise_control);
          store.state.conn = await store.api.getConnectionInfo();
          store.state.connectionModalOpen = false;
          store.showToast("Conectado por Bluetooth RFCOMM");
        });
      } else if (kind === "mock") {
        void store.runAction("Modo Simulador", async () => {
          store.state.deviceState = await store.api.connectMock();
          store.rememberAmbientLevel(store.state.deviceState.noise_control);
          store.state.conn = await store.api.getConnectionInfo();
          store.state.connectionModalOpen = false;
          store.showToast("Simulador WH-1000XM6 activo");
        });
      }
    };
  });

  const refreshBtn = document.getElementById("btn-refresh-state");
  if (refreshBtn) {
    refreshBtn.onclick = () =>
      store.runAction("Refrescar estado", async () => {
        await store.refreshAll(true);
        store.showToast("Estado actualizado desde el backend");
      });
  }
}
