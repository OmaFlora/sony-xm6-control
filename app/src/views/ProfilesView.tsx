import { type FormEvent, useMemo, useState } from "react";
import { motion } from "framer-motion";
import {
  AudioWaveform,
  Check,
  Copy,
  Download,
  Ear,
  MessageSquare,
  Play,
  Save,
  Shield,
  Sliders,
  Sparkles,
  Trash2,
  Upload,
  VolumeX,
} from "lucide-react";
import { type AppStore, useAppStore } from "../state/store";
import {
  formatEqPresetLabel,
  type DeviceState,
  type Profile,
} from "../types";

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

function ProfileSummaryPills({ profile }: { profile: Profile }) {
  const nc = profile.noise_control;
  const eq = profile.eq;
  const dsee = profile.dsee;
  const stc = profile.speak_to_chat;

  return (
    <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginTop: 8 }}>
      {nc && (
        <span
          className={`pill ${
            nc.mode === "noise_cancelling"
              ? "pill-primary"
              : nc.mode === "ambient"
                ? "pill-tertiary"
                : "pill-muted"
          }`}
        >
          {nc.mode === "noise_cancelling" ? (
            <>
              <Shield size={12} aria-hidden="true" />
              ANC
            </>
          ) : nc.mode === "ambient" ? (
            <>
              <Ear size={12} aria-hidden="true" />
              Ambiente {nc.ambient_level}/20
            </>
          ) : (
            <>
              <VolumeX size={12} aria-hidden="true" />
              Ruido Off
            </>
          )}
        </span>
      )}

      {eq && (
        <span className="pill pill-secondary">
          <Sliders size={12} aria-hidden="true" />
          EQ: {formatEqPresetLabel(eq.preset)}
        </span>
      )}

      {dsee && (
        <span className={`pill ${dsee === "auto" ? "pill-ok" : "pill-muted"}`}>
          <AudioWaveform size={12} aria-hidden="true" />
          DSEE {dsee === "auto" ? "Auto" : "Off"}
        </span>
      )}

      {stc?.enabled && (
        <span className="pill pill-warn">
          <MessageSquare size={12} aria-hidden="true" />
          Speak-to-Chat
        </span>
      )}
    </div>
  );
}

export function ProfilesView({
  store,
  state,
}: {
  store: AppStore;
  state: DeviceState;
}) {
  const appState = useAppStore(store);
  const { profiles } = appState;

  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [importJson, setImportJson] = useState("");
  const [copied, setCopied] = useState(false);

  const previewJson = useMemo(() => buildCurrentProfileJson(state), [state]);

  const handleSave = async (e: FormEvent<HTMLFormElement>): Promise<void> => {
    e.preventDefault();
    await store.saveProfile(name, description || null);
    if (!store.state.lastError) {
      setName("");
      setDescription("");
    }
  };

  const handleImport = async (): Promise<void> => {
    await store.importProfile(importJson);
    if (!store.state.lastError) {
      setImportJson("");
    }
  };

  const handleCopyJson = (): void => {
    void store.runAction("Copiar JSON", async () => {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(previewJson);
      } else {
        const tmp = document.createElement("textarea");
        tmp.value = previewJson;
        tmp.style.position = "fixed";
        tmp.style.opacity = "0";
        document.body.appendChild(tmp);
        tmp.select();
        const ok = document.execCommand("copy");
        document.body.removeChild(tmp);
        if (!ok) throw new Error("Portapapeles no disponible en este WebView.");
      }
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
      store.showToast("JSON copiado al portapapeles");
    });
  };

  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.24, ease: [0.2, 0, 0, 1] }}
      className="grid-profiles"
    >
      <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
        {profiles.length === 0 ? (
          <section className="card card-compact" style={{ alignItems: "flex-start" }}>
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
                <Sparkles size={19} />
              </span>
              <div>
                <h3 className="card-title" style={{ fontSize: 15 }}>
                  Sin perfiles guardados todavía
                </h3>
                <p className="card-desc">
                  Crea tu primer perfil desde el formulario para alternar ANC, EQ y DSEE en un solo toque.
                </p>
              </div>
            </div>
          </section>
        ) : (
          profiles.map((p, index) => (
            <motion.section
              key={p.name}
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.2, delay: Math.min(index * 0.04, 0.2) }}
              className="card card-compact"
            >
              <div className="card-head" style={{ alignItems: "flex-start" }}>
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                    <span
                      aria-hidden="true"
                      style={{
                        width: 28,
                        height: 28,
                        borderRadius: 10,
                        display: "inline-flex",
                        alignItems: "center",
                        justifyContent: "center",
                        background: "var(--md-primary-container)",
                        color: "var(--md-on-primary-container)",
                        flexShrink: 0,
                      }}
                    >
                      <Sparkles size={14} />
                    </span>
                    <div className="card-title" style={{ fontSize: 15 }}>
                      {p.name}
                    </div>
                  </div>
                  <p className="card-desc" style={{ marginTop: 4 }}>
                    {p.description || "Perfil guardado"}
                  </p>
                  <ProfileSummaryPills profile={p} />
                </div>

                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.96 }}
                    className="btn btn-primary state-layer"
                    onClick={() => void store.applyProfile(p.name)}
                  >
                    <Play size={14} aria-hidden="true" />
                    Aplicar
                  </motion.button>
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.96 }}
                    className="btn btn-danger state-layer"
                    aria-label={`Eliminar perfil ${p.name}`}
                    onClick={() => void store.deleteProfile(p.name)}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                    Eliminar
                  </motion.button>
                </div>
              </div>
            </motion.section>
          ))
        )}
      </div>

      <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <section className="card card-compact">
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <span
              aria-hidden="true"
              style={{
                width: 34,
                height: 34,
                borderRadius: 12,
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                background: "var(--md-primary-container)",
                color: "var(--md-on-primary-container)",
                flexShrink: 0,
              }}
            >
              <Save size={16} />
            </span>
            <div>
              <h3 className="card-title" style={{ fontSize: 15 }}>
                Guardar estado actual
              </h3>
              <p className="card-desc">Captura ANC, EQ, DSEE y Speak-to-Chat</p>
            </div>
          </div>

          <form
            onSubmit={(e) => void handleSave(e)}
            style={{ display: "flex", flexDirection: "column", gap: 10 }}
          >
            <input
              className="input"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Nombre (ej. lectura_noche)"
              aria-label="Nombre del perfil"
            />
            <input
              className="input"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Descripción opcional"
              aria-label="Descripción opcional"
            />
            <motion.button
              type="submit"
              whileTap={{ scale: 0.98 }}
              className="btn btn-fab state-layer"
            >
              <Save size={15} aria-hidden="true" />
              Guardar perfil
            </motion.button>
          </form>
        </section>

        <section className="card card-compact" style={{ gap: 8 }}>
          <details className="m3-details">
            <summary>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
                <Upload size={15} aria-hidden="true" />
                Importar perfil desde JSON
              </span>
            </summary>
            <div style={{ display: "flex", flexDirection: "column", gap: 10, paddingTop: 8 }}>
              <textarea
                className="input mono"
                rows={4}
                value={importJson}
                onChange={(e) => setImportJson(e.target.value)}
                placeholder='{"schema_version":1,"name":"viaje","dsee":"auto"}'
                aria-label="JSON del perfil a importar"
              />
              <button
                type="button"
                className="btn btn-tonal state-layer"
                onClick={() => void handleImport()}
              >
                <Upload size={15} aria-hidden="true" />
                Validar e importar
              </button>
            </div>
          </details>
        </section>

        <section className="card card-compact" style={{ gap: 8 }}>
          <details className="m3-details">
            <summary>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
                <Download size={15} aria-hidden="true" />
                Exportar estado actual (JSON)
              </span>
            </summary>
            <div style={{ display: "flex", flexDirection: "column", gap: 10, paddingTop: 8 }}>
              <button
                type="button"
                className="btn btn-outlined state-layer"
                style={{ alignSelf: "flex-start" }}
                onClick={handleCopyJson}
              >
                {copied ? (
                  <>
                    <Check size={15} aria-hidden="true" />
                    Copiado
                  </>
                ) : (
                  <>
                    <Copy size={15} aria-hidden="true" />
                    Copiar JSON
                  </>
                )}
              </button>
              <pre className="log-pre mono">{previewJson}</pre>
            </div>
          </details>
        </section>
      </div>
    </motion.div>
  );
}
