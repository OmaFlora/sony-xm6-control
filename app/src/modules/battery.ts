import type { BatteryState } from "../types";

export type BatteryVisualTone = "ok" | "warn" | "low" | "none";

/** Clasifica el nivel de batería en tono visual semántico. */
export function getBatteryTone(bat: BatteryState | null | undefined): BatteryVisualTone {
  if (!bat) return "none";
  if (bat.charging || bat.level > 20) return "ok";
  if (bat.level > 10) return "warn";
  return "low";
}

/** Chip compacto de batería para la barra superior (escritorio y Android). */
export function renderBatteryChip(bat: BatteryState | null | undefined): string {
  const tone = getBatteryTone(bat);
  const fillWidth = bat ? Math.max(1, Math.round((bat.level / 100) * 14)) : 0;
  const label = !bat ? "Sin lectura" : bat.charging ? "Cargando" : "Batería";

  return `
    <div class="battery-chip bat-${tone}" title="Batería del auricular Sony WH-1000XM6">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
        <rect x="2" y="7" width="18" height="10" rx="2" fill="none" stroke="currentColor" stroke-width="2"/>
        <rect x="4" y="9" width="${fillWidth}" height="6" rx="1"/>
        <rect x="20" y="10" width="2" height="4" rx="1"/>
      </svg>
      <span class="mono tabular">${bat ? `${bat.level}%` : "--"}</span>
      <span>· ${label}</span>
    </div>`;
}

/** Tarjeta detallada de energía mostrada en la vista Sistema. */
export function renderBatteryCard(bat: BatteryState | null | undefined): string {
  const tone = getBatteryTone(bat);
  const pillClass =
    tone === "ok" ? "pill-ok" : tone === "warn" ? "pill-warn" : tone === "low" ? "pill-danger" : "pill-muted";
  const statusText = !bat
    ? "Sin telemetría de batería"
    : bat.charging
      ? "Cargando por USB-C"
      : bat.level <= 10
        ? "Batería crítica"
        : bat.level <= 20
          ? "Batería baja"
          : "Nivel óptimo";

  return `
    <section class="card card-compact" aria-label="Estado de batería">
      <div class="meta-row">
        <div>
          <h3 class="card-title">Batería del auricular</h3>
          <p class="card-desc">Modelo de diadema (WH-1000XM6): batería única integrada, sin estuche con carga reportada.</p>
        </div>
        <span class="pill ${pillClass}">${statusText}</span>
      </div>
      <div class="meta-row">
        <div class="mono tabular metric-big">${bat ? `${bat.level}` : "--"}<span class="metric-unit">%</span></div>
        <div class="muted" style="font-size:12px;">${bat?.charging ? "Alimentación USB-C activa" : "Uso inalámbrico"}</div>
      </div>
    </section>`;
}
