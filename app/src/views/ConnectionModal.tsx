import { useEffect } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Bluetooth,
  BluetoothSearching,
  FlaskConical,
  Headphones,
  Server,
  X,
} from "lucide-react";
import { MOTION_TRANSITION } from "../lib/motion";
import { type AppStore, useAppStore } from "../state/store";

export function ConnectionModal({ store }: { store: AppStore }) {
  const appState = useAppStore(store);
  const { connectionModalOpen, conn, discovered } = appState;

  useEffect(() => {
    if (!connectionModalOpen) return;
    const onKeyDown = (e: KeyboardEvent): void => {
      if (e.key === "Escape") {
        store.setConnectionModalOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [connectionModalOpen, store]);

  return (
    <AnimatePresence>
      {connectionModalOpen && (
        <motion.div
          key="connection-backdrop"
          className="modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-label="Conexión de dispositivo"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={MOTION_TRANSITION}
          onClick={(e) => {
            if (e.target === e.currentTarget) {
              store.setConnectionModalOpen(false);
            }
          }}
        >
          <motion.div
            className="modal-card"
            initial={{ opacity: 0, scale: 0.94, y: 12 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.95, y: 10 }}
            transition={MOTION_TRANSITION}
          >
            <div className="card-head" style={{ alignItems: "center" }}>
              <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                <span
                  aria-hidden="true"
                  style={{
                    width: 40,
                    height: 40,
                    borderRadius: 14,
                    display: "inline-flex",
                    alignItems: "center",
                    justifyContent: "center",
                    background: "var(--md-primary-container)",
                    color: "var(--md-on-primary-container)",
                    flexShrink: 0,
                  }}
                >
                  <Bluetooth size={20} />
                </span>
                <div>
                  <h2 className="card-title">Conexión Bluetooth y Dispositivos</h2>
                  <p className="card-desc">
                    Destino actual:{" "}
                    <strong className="mono">{conn.target_label}</strong>
                  </p>
                </div>
              </div>

              <button
                type="button"
                className="btn btn-outlined state-layer"
                aria-label="Cerrar diálogo"
                onClick={() => store.setConnectionModalOpen(false)}
              >
                <X size={16} aria-hidden="true" />
              </button>
            </div>

            <div className="quick-grid-3">
              <motion.button
                type="button"
                whileTap={{ scale: 0.97 }}
                className={`btn ${conn.backend_kind === "daemon" ? "btn-primary" : "btn-tonal"} state-layer`}
                onClick={() => void store.connectBackend("daemon")}
              >
                <Server size={15} aria-hidden="true" />
                Daemon xm6d
              </motion.button>

              <motion.button
                type="button"
                whileTap={{ scale: 0.97 }}
                className={`btn ${conn.backend_kind === "direct" ? "btn-primary" : "btn-tonal"} state-layer`}
                onClick={() => void store.connectBackend("direct")}
              >
                <Bluetooth size={15} aria-hidden="true" />
                RFCOMM Directo
              </motion.button>

              <motion.button
                type="button"
                whileTap={{ scale: 0.97 }}
                className={`btn ${conn.backend_kind === "mock" ? "btn-primary" : "btn-outlined"} state-layer`}
                onClick={() => void store.connectBackend("mock")}
              >
                <FlaskConical size={15} aria-hidden="true" />
                Simulador
              </motion.button>
            </div>

            <div className="meta-row" style={{ paddingTop: 4 }}>
              <span className="muted" style={{ fontSize: 13, fontWeight: 600 }}>
                Dispositivos emparejados
              </span>
              <motion.button
                type="button"
                whileTap={{ scale: 0.96 }}
                className="btn btn-outlined state-layer"
                onClick={() => void store.scanBluetoothDevices()}
              >
                <BluetoothSearching size={15} aria-hidden="true" />
                Escanear
              </motion.button>
            </div>

            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              {discovered.length === 0 ? (
                <p className="card-desc">
                  Pulsa <strong>Escanear</strong> para detectar Sony WH-1000XM6
                  emparejados (MDR v2).
                </p>
              ) : (
                discovered.map((d) => (
                  <motion.div
                    key={d.address}
                    initial={{ opacity: 0, y: 4 }}
                    animate={{ opacity: 1, y: 0 }}
                    className="setting-row"
                    style={{ flexWrap: "wrap" }}
                  >
                    <div
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: 10,
                        minWidth: 0,
                      }}
                    >
                      <span
                        aria-hidden="true"
                        style={{
                          width: 34,
                          height: 34,
                          borderRadius: 11,
                          display: "inline-flex",
                          alignItems: "center",
                          justifyContent: "center",
                          background: d.supports_mdr_v2
                            ? "var(--md-tertiary-container)"
                            : "var(--md-surface-container-highest)",
                          color: d.supports_mdr_v2
                            ? "var(--md-on-tertiary-container)"
                            : "var(--md-on-surface-variant)",
                          flexShrink: 0,
                        }}
                      >
                        <Headphones size={17} />
                      </span>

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
                          {d.supports_mdr_v2 ? (
                            <span className="pill pill-tertiary">
                              MDR v2 (XM6)
                            </span>
                          ) : d.supports_mdr_v1 ? (
                            <span className="pill pill-muted">MDR v1</span>
                          ) : null}
                          {d.connected && (
                            <span className="pill pill-ok">Conectado</span>
                          )}
                        </div>
                        <div className="mono muted" style={{ fontSize: 12, marginTop: 2 }}>
                          {d.address}
                          {d.rfcomm_channel !== null
                            ? ` · canal ${d.rfcomm_channel}`
                            : ""}
                        </div>
                      </div>
                    </div>

                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.96 }}
                      className="btn btn-primary state-layer"
                      onClick={() =>
                        void store.connectBackend("direct", d.address)
                      }
                    >
                      Conectar
                    </motion.button>
                  </motion.div>
                ))
              )}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
