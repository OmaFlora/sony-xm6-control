import type {
  BackendConnectionInfo,
  BatteryState,
  LogFilterKind,
  TabId,
} from "../types";

export type BatteryVisualTone = "ok" | "warn" | "low" | "none";
export type LogLineKind = "cmd" | "app" | "tx" | "rx" | "note" | "err" | "other";

export const TABS: ReadonlyArray<{
  id: TabId;
  label: string;
  short: string;
  title: string;
  subtitle: string;
}> = [
  {
    id: "noise",
    label: "Ruido y Audio",
    short: "Audio",
    title: "Ruido y Audio",
    subtitle: "ANC, Sonido Ambiente 1–20 y mejoras Hi-Fi",
  },
  {
    id: "eq",
    label: "Ecualizador",
    short: "EQ",
    title: "Ecualizador 10 Bandas",
    subtitle: "Curva WH-1000XM6 (31 Hz – 16 kHz)",
  },
  {
    id: "profiles",
    label: "Perfiles",
    short: "Perfiles",
    title: "Perfiles de Sonido",
    subtitle: "Guarda, aplica e importa configuraciones JSON",
  },
  {
    id: "system",
    label: "Sistema",
    short: "Sistema",
    title: "Sistema y Multipoint",
    subtitle: "Batería, sensores, dispositivos y apariencia",
  },
  {
    id: "monitor",
    label: "Monitor IPC",
    short: "Monitor",
    title: "Monitor Técnico",
    subtitle: "Logs de la aplicación, trazas IPC y protocolo MDR v2",
  },
];

/** Clasifica el nivel de batería en tono visual semántico. */
export function getBatteryTone(bat: BatteryState | null | undefined): BatteryVisualTone {
  if (!bat) return "none";
  if (bat.charging || bat.level > 20) return "ok";
  if (bat.level > 10) return "warn";
  return "low";
}

/** Devuelve texto y estado visual para el enlace activo con los auriculares. */
export function describeConnection(
  conn: BackendConnectionInfo,
  loading: boolean
): { dotClass: string; label: string } {
  if (loading) return { dotClass: "dot-sim", label: "Inicializando..." };
  if (!conn.connected) return { dotClass: "dot-off", label: "Desconectado" };
  if (conn.backend_kind === "mock") return { dotClass: "dot-sim", label: "Modo simulador" };
  if (conn.backend_kind === "direct") return { dotClass: "dot-ok", label: "Bluetooth directo" };
  return { dotClass: "dot-ok", label: "Conectado · xm6d" };
}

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

/** Clasifica una línea de log para resaltado cromático en Monitor IPC. */
export function classifyLogLine(line: string): LogLineKind {
  if (line.includes("[ERR]")) return "err";
  if (line.includes("[CMD]")) return "cmd";
  if (line.includes("[APP]")) return "app";
  if (line.includes("[TX]")) return "tx";
  if (line.includes("[RX]")) return "rx";
  if (line.includes("[NOTE]")) return "note";
  return "other";
}
