import { escapeHtml, ICONS, renderSwitch } from "../components/ui";
import type { AppStore } from "../state/store";
import type { LogFilterKind } from "../types";

/** Filtra las entradas del registro de desarrollo según categoría seleccionada. */
export function filterLogLines(entries: string[], filter: LogFilterKind): string[] {
  if (filter === "all") return entries;
  if (filter === "cmd") {
    return entries.filter((line) => line.includes("[CMD]") || line.includes("[APP]"));
  }
  if (filter === "protocol") {
    return entries.filter(
      (line) => line.includes("[TX]") || line.includes("[RX]") || line.includes("[NOTE]")
    );
  }
  return entries.filter(
    (line) => line.includes("[ERR]") || line.toLowerCase().includes("error")
  );
}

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

/** Vista técnica (solo visible en modo desarrollador): logs detallados de app, trazas hexadecimales y eventos. */
export function renderMonitorView(store: AppStore): string {
  const { conn, events, debugLogsEnabled, debugLogPath, debugLogEntries, logFilter } = store.state;
  const allEntries = debugLogEntries.length > 0 ? debugLogEntries : conn.protocol_log_tail;
  const filteredEntries = filterLogLines(allEntries, logFilter);
  const logFileLabel = debugLogPath || conn.log_file_path || "xm6-app.log";

  const filterChips: ReadonlyArray<{ id: LogFilterKind; label: string }> = [
    { id: "all", label: "Todos" },
    { id: "cmd", label: "Comandos" },
    { id: "protocol", label: "Protocolo TX/RX" },
    { id: "error", label: "Errores" },
  ];

  return `
    <div style="display:flex; flex-direction:column; gap:16px;" class="view-animate">
      <section class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">Logs de la Aplicación (Modo Desarrollo)</h2>
            <p class="card-desc">
              Registra comandos de Tauri con latencia, errores y tramas MDR v2 en memoria (máx. 400 líneas) y en disco.
            </p>
          </div>
          <span class="pill ${debugLogsEnabled ? "pill-ok" : "pill-muted"} tabular">
            ${debugLogsEnabled ? `Activo · ${allEntries.length} líneas` : `Inactivo · ${allEntries.length} líneas`}
          </span>
        </div>

        <div class="setting-row">
          <div style="min-width:0;">
            <div style="font-weight:600; font-size:14px;">Guardar logs detallados en archivo</div>
            <div class="card-desc mono" style="word-break:break-all; font-size:12px;">
              ${escapeHtml(logFileLabel)}
            </div>
          </div>
          ${renderSwitch("debug_logging", debugLogsEnabled, "Activar logs detallados de la aplicación")}
        </div>

        <div class="meta-row" style="flex-wrap:wrap; gap:10px;">
          <div class="chips" role="group" aria-label="Filtrar logs">
            ${filterChips
              .map(
                (chip) => `
              <button type="button" class="chip state-layer ${logFilter === chip.id ? "active" : ""}"
                      data-log-filter="${chip.id}">
                ${chip.label}
              </button>`
              )
              .join("")}
          </div>

          <div style="display:flex; gap:8px; flex-wrap:wrap;">
            <button type="button" id="btn-refresh-logs" class="btn btn-tonal state-layer">${ICONS.refresh} Actualizar</button>
            <button type="button" id="btn-copy-logs" class="btn btn-outlined state-layer">Copiar logs</button>
            <button type="button" id="btn-clear-logs" class="btn btn-danger state-layer">Limpiar</button>
          </div>
        </div>

        <pre id="debug-log-viewer" class="log-pre mono" style="max-height:320px;">${escapeHtml(
          filteredEntries.join("\n") ||
            (debugLogsEnabled
              ? "Sin entradas que coincidan con este filtro."
              : "Activa el interruptor superior para registrar comandos y guardarlos en xm6-app.log.")
        )}</pre>
      </section>

      <section class="card">
        <div class="card-head">
          <div>
            <h2 class="card-title">Eventos en Vivo (IPC / FFI)</h2>
            <p class="card-desc">Transporte: <strong class="mono">${escapeHtml(conn.backend_kind)}</strong> · ${escapeHtml(conn.target_label)}</p>
          </div>
          <div style="display:flex; gap:8px; flex-wrap:wrap;">
            <button type="button" data-open-connection class="btn btn-outlined state-layer">Cambiar conexión</button>
            <button type="button" id="btn-refresh-state" class="btn btn-tertiary state-layer">${ICONS.refresh} Refrescar</button>
          </div>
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
    </div>`;
}

/** Vincula los eventos de conexión, escaneo, reconexión y herramientas de logs. */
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

  document.querySelectorAll<HTMLButtonElement>("[data-log-filter]").forEach((btn) => {
    btn.onclick = () => {
      const filter = btn.dataset.logFilter as LogFilterKind | undefined;
      if (filter) store.setLogFilter(filter);
    };
  });

  const refreshLogsBtn = document.getElementById("btn-refresh-logs");
  if (refreshLogsBtn) {
    refreshLogsBtn.onclick = () => void store.refreshDebugLogs(false);
  }

  const clearLogsBtn = document.getElementById("btn-clear-logs");
  if (clearLogsBtn) {
    clearLogsBtn.onclick = () => void store.clearDebugLogs();
  }

  const copyLogsBtn = document.getElementById("btn-copy-logs");
  if (copyLogsBtn) {
    copyLogsBtn.onclick = async () => {
      const allEntries =
        store.state.debugLogEntries.length > 0
          ? store.state.debugLogEntries
          : store.state.conn.protocol_log_tail;
      const lines = filterLogLines(allEntries, store.state.logFilter);
      if (lines.length === 0) {
        store.showToast("No hay líneas de log para copiar", true);
        return;
      }
      try {
        await navigator.clipboard.writeText(lines.join("\n"));
        store.showToast(`${lines.length} líneas copiadas al portapapeles`);
      } catch {
        store.showToast("No se pudo acceder al portapapeles; revisa xm6-app.log", true);
      }
    };
  }
}
