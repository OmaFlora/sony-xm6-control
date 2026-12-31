import type { ColorSeed, ThemeMode } from "../types";

export interface ThemeSeedMeta {
  id: ColorSeed;
  hex: string;
  label: string;
}

/** Catálogo reutilizable de semillas de color disponibles en escritorio y Android. */
export const COLOR_SEEDS: readonly ThemeSeedMeta[] = [
  { id: "champagne", hex: "#d8a86c", label: "Sony Champagne" },
  { id: "indigo", hex: "#5b73b8", label: "Indigo Pixel" },
  { id: "teal", hex: "#26a69a", label: "Teal Audio" },
  { id: "sage", hex: "#6fa363", label: "Sage Green" },
];

const THEME_STORAGE_KEY = "xm6_theme";
const SEED_STORAGE_KEY = "xm6_seed";

/** Resuelve `system` al esquema actual del SO (por defecto oscuro si no hay soporte). */
export function resolveThemeMode(mode: ThemeMode): "dark" | "light" {
  if (mode === "system") {
    const prefersLight =
      typeof window !== "undefined" &&
      typeof window.matchMedia === "function" &&
      window.matchMedia("(prefers-color-scheme: light)").matches;
    return prefersLight ? "light" : "dark";
  }
  return mode;
}

/** Controlador de tema y acento con persistencia en `localStorage` y aplicación directa al DOM. */
export class ThemeController {
  private mode: ThemeMode;
  private seed: ColorSeed;

  constructor() {
    this.mode = this.readTheme();
    this.seed = this.readSeed();
  }

  private readTheme(): ThemeMode {
    if (typeof localStorage === "undefined") return "dark";
    const saved = localStorage.getItem(THEME_STORAGE_KEY);
    return saved === "dark" || saved === "light" || saved === "system" ? saved : "dark";
  }

  private readSeed(): ColorSeed {
    if (typeof localStorage === "undefined") return "champagne";
    const saved = localStorage.getItem(SEED_STORAGE_KEY);
    return COLOR_SEEDS.some((s) => s.id === saved) ? (saved as ColorSeed) : "champagne";
  }

  getMode(): ThemeMode {
    return this.mode;
  }

  getSeed(): ColorSeed {
    return this.seed;
  }

  getResolvedTheme(): "dark" | "light" {
    return resolveThemeMode(this.mode);
  }

  setMode(mode: ThemeMode): void {
    this.mode = mode;
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(THEME_STORAGE_KEY, mode);
    }
    this.applyToDom();
  }

  setSeed(seed: ColorSeed): void {
    this.seed = seed;
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(SEED_STORAGE_KEY, seed);
    }
    this.applyToDom();
  }

  /** Actualiza atributos `data-theme` y `data-seed` sin reconstruir la página entera. */
  applyToDom(): void {
    if (typeof document === "undefined") return;
    const appEl = document.querySelector<HTMLElement>(".xm6-app");
    if (!appEl) return;
    appEl.dataset.theme = this.getResolvedTheme();
    appEl.dataset.seed = this.seed;
  }

  /** Escucha cambios de tema del sistema operativo cuando está seleccionado `system`. */
  watchSystemPreference(onChange: () => void): () => void {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
      return () => {};
    }
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const handler = (): void => {
      if (this.mode === "system") {
        this.applyToDom();
        onChange();
      }
    };
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  }
}

/** Renderiza los controles de tema y color reutilizables (barra lateral en escritorio y vista Sistema en Android). */
export function renderAppearanceControls(theme: ThemeController): string {
  const currentMode = theme.getMode();
  const currentSeed = theme.getSeed();
  return `
    <div class="meta-row">
      <span>Color</span>
      <div class="seed-row" role="radiogroup" aria-label="Color de acento">
        ${COLOR_SEEDS.map(
          (s) => `
          <button type="button" class="seed-dot ${currentSeed === s.id ? "active" : ""}"
                  data-seed="${s.id}" title="${s.label}" aria-label="${s.label}"
                  aria-checked="${currentSeed === s.id}" role="radio"
                  style="background:${s.hex};"></button>`
        ).join("")}
      </div>
    </div>
    <div class="meta-row">
      <span>Tema</span>
      <div class="theme-pill-group" role="radiogroup" aria-label="Tema de la interfaz">
        ${(
          [
            ["dark", "Oscuro"],
            ["light", "Claro"],
            ["system", "Sistema"],
          ] as const
        )
          .map(
            ([m, lbl]) => `
          <button type="button" class="theme-pill-btn ${currentMode === m ? "active" : ""}"
                  data-theme-mode="${m}" role="radio" aria-checked="${currentMode === m}">${lbl}</button>`
          )
          .join("")}
      </div>
    </div>`;
}
