import { useSyncExternalStore } from "react";
import type { ColorSeed, ThemeMode } from "../types";

export interface ThemeSeedMeta {
  id: ColorSeed;
  hex: string;
  secondaryHex: string;
  label: string;
  subtitle: string;
}

/** Catálogo de 6 paletas cromáticas duales diseñadas para Sony WH-1000XM6 Control. */
export const COLOR_SEEDS: readonly ThemeSeedMeta[] = [
  {
    id: "champagne",
    hex: "#F5B971",
    secondaryHex: "#E87A5D",
    label: "Sony Amber Gold",
    subtitle: "Dorado cálido Hi-Fi",
  },
  {
    id: "cobalt",
    hex: "#4DA3FF",
    secondaryHex: "#2DD4BF",
    label: "Ocean Cobalt",
    subtitle: "Azul zafiro estudio",
  },
  {
    id: "emerald",
    hex: "#34D399",
    secondaryHex: "#B8E986",
    label: "Emerald Studio",
    subtitle: "Verde acústico vivo",
  },
  {
    id: "coral",
    hex: "#FF7A59",
    secondaryHex: "#FFC266",
    label: "Sunset Coral",
    subtitle: "Coral energético",
  },
  {
    id: "teal",
    hex: "#2DD4BF",
    secondaryHex: "#60A5FA",
    label: "Arctic Teal",
    subtitle: "Turquesa cristalino",
  },
  {
    id: "crimson",
    hex: "#F45B69",
    secondaryHex: "#F6AE70",
    label: "Crimson Hi-Fi",
    subtitle: "Rojo Sony clásico",
  },
];

const THEME_STORAGE_KEY = "xm6_theme";
const SEED_STORAGE_KEY = "xm6_seed";

type ThemeListener = () => void;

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

/**
 * Controlador reactivo de tema y paleta cromática con persistencia en `localStorage`,
 * aplicación directa al DOM y soporte nativo para `useSyncExternalStore`.
 */
export class ThemeController {
  private mode: ThemeMode;
  private seed: ColorSeed;
  private listeners = new Set<ThemeListener>();
  private version = 0;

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

  private notify(): void {
    this.version += 1;
    this.listeners.forEach((fn) => fn());
  }

  subscribe = (listener: ThemeListener): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  getVersion = (): number => this.version;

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
    if (this.mode === mode) return;
    this.mode = mode;
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(THEME_STORAGE_KEY, mode);
    }
    this.applyToDom();
    this.notify();
  }

  setSeed(seed: ColorSeed): void {
    if (!COLOR_SEEDS.some((s) => s.id === seed)) {
      seed = "champagne";
    }
    if (this.seed === seed) return;
    this.seed = seed;
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(SEED_STORAGE_KEY, seed);
    }
    this.applyToDom();
    this.notify();
  }

  /** Actualiza atributos `data-theme` y `data-seed` en el documento y en `.xm6-app`. */
  applyToDom(): void {
    if (typeof document === "undefined") return;
    const resolved = this.getResolvedTheme();
    document.documentElement.dataset.theme = resolved;
    document.documentElement.dataset.seed = this.seed;
    const appEl = document.querySelector<HTMLElement>(".xm6-app");
    if (appEl) {
      appEl.dataset.theme = resolved;
      appEl.dataset.seed = this.seed;
    }
  }

  /** Escucha cambios de preferencia del sistema operativo cuando está seleccionado `system`. */
  watchSystemPreference(onChange?: () => void): () => void {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
      return () => {};
    }
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const handler = (): void => {
      if (this.mode === "system") {
        this.applyToDom();
        this.notify();
        onChange?.();
      }
    };
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  }
}

/** Hook de React que suscribe cualquier componente al `ThemeController`. */
export function useTheme(theme: ThemeController): {
  mode: ThemeMode;
  seed: ColorSeed;
  resolved: "dark" | "light";
} {
  useSyncExternalStore(theme.subscribe, theme.getVersion, theme.getVersion);
  return {
    mode: theme.getMode(),
    seed: theme.getSeed(),
    resolved: theme.getResolvedTheme(),
  };
}
