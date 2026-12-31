import NumberFlow from "@number-flow/react";
import { useMemo, useState } from "react";
import { motion } from "framer-motion";
import {
  Activity,
  Bluetooth,
  Check,
  Copy,
  FileText,
  RefreshCw,
  Terminal,
  Trash2,
} from "lucide-react";
import { M3Switch } from "../components/Primitives";
import { classifyLogLine, filterLogLines } from "../lib/helpers";
import {
  MOTION_TRANSITION,
  NUMBER_FLOW_OPACITY_TIMING,
  NUMBER_FLOW_TIMING,
} from "../lib/motion";
import { type AppStore, useAppStore } from "../state/store";
import type { LogFilterKind } from "../types";

const FILTER_CHIPS: ReadonlyArray<{ id: LogFilterKind; label: string }> = [
  { id: "all", label: "Todos" },
  { id: "cmd", label: "Comandos" },
  { id: "protocol", label: "Protocolo TX/RX" },
  { id: "error", label: "Errores" },
];

export function MonitorView({ store }: { store: AppStore }) {
  const appState = useAppStore(store);
  const {
    conn,
    events,
    debugLogsEnabled,
    debugLogPath,
    debugLogEntries,
    logFilter,
  } = appState;

  const [copiedLogs, setCopiedLogs] = useState(false);

  const allEntries = useMemo(
    () => (debugLogEntries.length > 0 ? debugLogEntries : conn.protocol_log_tail),
    [debugLogEntries, conn.protocol_log_tail]
  );

  const filteredEntries = useMemo(
    () => filterLogLines(allEntries, logFilter),
    [allEntries, logFilter]
  );

  const logFileLabel = debugLogPath || conn.log_file_path || "xm6-app.log";

  const handleCopyLogs = async (): Promise<void> => {
    if (filteredEntries.length === 0) {
      store.showToast("No hay líneas de log para copiar", true);
      return;
    }
    const text = filteredEntries.join("\n");
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      } else {
        const tmp = document.createElement("textarea");
        tmp.value = text;
        tmp.style.position = "fixed";
        tmp.style.opacity = "0";
        document.body.appendChild(tmp);
        tmp.select();
        const ok = document.execCommand("copy");
        document.body.removeChild(tmp);
        if (!ok) throw new Error("copy failed");
      }
      setCopiedLogs(true);
      window.setTimeout(() => setCopiedLogs(false), 1800);
      store.showToast(`${filteredEntries.length} líneas copiadas al portapapeles`);
    } catch {
      store.showToast(
        "No se pudo acceder al portapapeles; revisa xm6-app.log",
        true
      );
    }
  };

  const handleRefreshState = (): void => {
    void store.runAction("Refrescar estado", async () => {
      await store.refreshAll(true);
      store.showToast("Estado actualizado desde el backend");
    });
  };

  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={MOTION_TRANSITION}
      style={{ display: "flex", flexDirection: "column", gap: 16 }}
    >
      <section className="card">
        <div className="card-head">
          <div style={{ display: "flex", alignItems: "flex-start", gap: 12 }}>
            <span
              aria-hidden="true"
              style={{
                width: 40,
                height: 40,
                borderRadius: 14,
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                background: debugLogsEnabled
                  ? "var(--md-ok-container)"
                  : "var(--md-surface-container-highest)",
                color: debugLogsEnabled
                  ? "var(--md-on-ok-container)"
                  : "var(--md-on-surface-variant)",
                flexShrink: 0,
                transition: "background-color 400ms ease, color 400ms ease",
              }}
            >
              <FileText size={20} />
            </span>
            <div>
              <h2 className="card-title">Logs de la Aplicación (Modo Desarrollo)</h2>
              <p className="card-desc">
                Registra comandos de Tauri con latencia, errores y tramas MDR v2 en memoria (máx. 400 líneas) y en disco.
              </p>
            </div>
          </div>

          <span
            className={`pill ${debugLogsEnabled ? "pill-ok" : "pill-muted"} tabular`}
          >
            <span>{debugLogsEnabled ? "Activo ·" : "Inactivo ·"}</span>
            <NumberFlow
              value={allEntries.length}
              suffix=" líneas"
              transformTiming={NUMBER_FLOW_TIMING}
              spinTiming={NUMBER_FLOW_TIMING}
              opacityTiming={NUMBER_FLOW_OPACITY_TIMING}
            />
          </span>
        </div>

        <div className="setting-row">
          <div style={{ minWidth: 0 }}>
            <div style={{ fontWeight: 600, fontSize: 14 }}>
              Guardar logs detallados en archivo
            </div>
            <div
              className="card-desc mono"
              style={{ wordBreak: "break-all", fontSize: 12 }}
            >
              {logFileLabel}
            </div>
          </div>
          <M3Switch
            checked={debugLogsEnabled}
            ariaLabel="Activar logs detallados de la aplicación"
            onChange={() => void store.setDebugLogging(!debugLogsEnabled)}
          />
        </div>

        <div className="meta-row" style={{ flexWrap: "wrap", gap: 10 }}>
          <div className="chips" role="group" aria-label="Filtrar logs">
            {FILTER_CHIPS.map((chip) => {
              const active = logFilter === chip.id;
              return (
                <motion.button
                  key={chip.id}
                  type="button"
                  whileTap={{ scale: 0.96 }}
                  className={`chip state-layer ${active ? "active" : ""}`}
                  onClick={() => store.setLogFilter(chip.id)}
                >
                  {active && <Check size={14} aria-hidden="true" />}
                  {chip.label}
                </motion.button>
              );
            })}
          </div>

          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-tonal state-layer"
              onClick={() => void store.refreshDebugLogs(false)}
            >
              <RefreshCw size={15} aria-hidden="true" />
              Actualizar
            </button>
            <button
              type="button"
              className="btn btn-outlined state-layer"
              onClick={() => void handleCopyLogs()}
            >
              {copiedLogs ? (
                <>
                  <Check size={15} aria-hidden="true" />
                  Copiado
                </>
              ) : (
                <>
                  <Copy size={15} aria-hidden="true" />
                  Copiar logs
                </>
              )}
            </button>
            <button
              type="button"
              className="btn btn-danger state-layer"
              onClick={() => void store.clearDebugLogs()}
            >
              <Trash2 size={15} aria-hidden="true" />
              Limpiar
            </button>
          </div>
        </div>

        <div
          id="debug-log-viewer"
          className="log-viewer"
          role="log"
          aria-live="polite"
        >
          {filteredEntries.length === 0 ? (
            <div className="muted" style={{ padding: "8px 4px", display: "flex", alignItems: "center", gap: 8 }}>
              <Terminal size={14} aria-hidden="true" />
              <span>
                {debugLogsEnabled
                  ? "Sin entradas que coincidan con este filtro."
                  : "Activa el interruptor superior para registrar comandos y guardarlos en xm6-app.log."}
              </span>
            </div>
          ) : (
            filteredEntries.map((line, idx) => {
              const kind = classifyLogLine(line);
              return (
                <div
                  key={`${idx}-${line.slice(0, 24)}`}
                  className={`log-line log-line-${kind}`}
                >
                  {line}
                </div>
              );
            })
          )}
        </div>
      </section>

      <section className="card">
        <div className="card-head">
          <div style={{ display: "flex", alignItems: "flex-start", gap: 12 }}>
            <span
              aria-hidden="true"
              style={{
                width: 40,
                height: 40,
                borderRadius: 14,
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                background: "var(--md-tertiary-container)",
                color: "var(--md-on-tertiary-container)",
                flexShrink: 0,
              }}
            >
              <Activity size={20} />
            </span>
            <div>
              <h2 className="card-title">Eventos en Vivo (IPC / FFI)</h2>
              <p className="card-desc">
                Transporte: <strong className="mono">{conn.backend_kind}</strong> ·{" "}
                {conn.target_label}
              </p>
            </div>
          </div>

          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <button
              type="button"
              className="btn btn-outlined state-layer"
              onClick={() => store.setConnectionModalOpen(true)}
            >
              <Bluetooth size={15} aria-hidden="true" />
              Cambiar conexión
            </button>
            <button
              type="button"
              className="btn btn-tertiary state-layer"
              onClick={handleRefreshState}
            >
              <RefreshCw size={15} aria-hidden="true" />
              Refrescar
            </button>
          </div>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          {events.length === 0 ? (
            <p className="card-desc">
              Aún no se han registrado eventos en esta sesión.
            </p>
          ) : (
            events.slice(0, 14).map((ev, idx) => (
              <div
                key={`${ev.ts}-${idx}`}
                className="setting-row"
                style={{
                  flexDirection: "column",
                  alignItems: "stretch",
                  gap: 4,
                }}
              >
                <div className="meta-row" style={{ fontSize: 13 }}>
                  <strong>{ev.summary}</strong>
                  <span className="mono tabular muted" style={{ fontSize: 12 }}>
                    {ev.ts}
                  </span>
                </div>
                <div
                  className="mono muted"
                  style={{ fontSize: 12, wordBreak: "break-all" }}
                >
                  {ev.raw_json}
                </div>
              </div>
            ))
          )}
        </div>
      </section>
    </motion.div>
  );
}
