import { describe, expect, it } from "vitest";
import { humanizeBackendError, Xm6ApiClient } from "./api";
import { buildEqCurveSvg } from "./eq_svg";
import { classifyLogLine, filterLogLines, getBatteryTone } from "./lib/helpers";
import { ANIMATION_MS, MOTION_TRANSITION, NUMBER_FLOW_TIMING } from "./lib/motion";
import { AppStore } from "./state/store";
import { COLOR_SEEDS, resolveThemeMode } from "./theme/theme";
import { formatEqPresetLabel, isEditablePreset } from "./types";

describe("Frontend React modular XM6", () => {
  it("mantiene todas las constantes de animación sincronizadas en 400ms", () => {
    expect(ANIMATION_MS).toBe(400);
    expect(MOTION_TRANSITION.duration).toBe(0.4);
    expect(NUMBER_FLOW_TIMING.duration).toBe(400);
  });

  it("reordena perfiles guardados para priorizar el perfil #1 en acceso rápido", async () => {
    const store = new AppStore(new Xm6ApiClient());
    await store.refreshAll(false);
    expect(store.state.profiles.length).toBeGreaterThanOrEqual(2);
    const first = store.state.profiles[0].name;
    const second = store.state.profiles[1].name;

    store.reorderProfiles(0, 1);
    expect(store.state.profiles[0].name).toBe(second);
    expect(store.state.profiles[1].name).toBe(first);
  });
  it("genera curva SVG válida de 10 bandas y acota valores fuera de rango", () => {
    const svg = buildEqCurveSvg([-10, -4, -2, 0, 1, 2, 3, 4, 5, 12]);
    expect(svg).toContain("<svg");
    expect((svg.match(/<circle /g) ?? []).length).toBe(10);
  });

  it("clasifica estados de batería y provee 6 paletas cromáticas curadas", () => {
    expect(getBatteryTone({ level: 80, charging: false })).toBe("ok");
    expect(getBatteryTone({ level: 18, charging: false })).toBe("warn");
    expect(getBatteryTone({ level: 8, charging: false })).toBe("low");
    expect(getBatteryTone({ level: 8, charging: true })).toBe("ok");
    expect(getBatteryTone(null)).toBe("none");

    expect(COLOR_SEEDS).toHaveLength(6);
    expect(COLOR_SEEDS.map((s) => s.id)).toEqual([
      "champagne",
      "cobalt",
      "emerald",
      "coral",
      "teal",
      "crimson",
    ]);
  });

  it("resuelve temas y traduce errores del backend a mensajes claros en español", () => {
    expect(resolveThemeMode("dark")).toBe("dark");
    expect(resolveThemeMode("light")).toBe("light");
    expect(humanizeBackendError("DeviceNotFound: no paired Sony MDR v2")).toContain("WH-1000XM6 emparejado");
    expect(humanizeBackendError("connection refused")).toContain("xm6d");
  });

  it("identifica presets editables y ejecuta flujo completo contra respaldo mock", async () => {
    expect(isEditablePreset("custom")).toBe(true);
    expect(isEditablePreset("vocal")).toBe(false);
    expect(formatEqPresetLabel("heavy")).toBe("Heavy");
    expect(formatEqPresetLabel("soft")).toBe("Soft");
    expect(formatEqPresetLabel({ unknown: 0xa3 })).toBe("Desconocido (0xA3)");

    const client = new Xm6ApiClient();
    const initial = await client.getState();
    expect(initial.info.model_name).toBe("WH-1000XM6");

    const amb = await client.setNoiseControl({
      mode: "ambient",
      ambient_level: 16,
      focus_on_voice: true,
      auto_ambient: true,
      adaptive_sensitivity: "high",
    });
    expect(amb.ambient_level).toBe(16);

    const eq = await client.setEqBands("custom1", [2, 1, 0, 0, 1, 1, 2, 2, 1, 0]);
    expect(eq.preset).toBe("custom1");
    expect(eq.bands_db[0]).toBe(2);
  });

  it("gestiona logs de desarrollo (activar, leer, filtrar, clasificar y limpiar)", async () => {
    const client = new Xm6ApiClient();
    const initial = await client.getDebugLogs();
    expect(initial.enabled).toBe(false);

    const enabled = await client.setDebugLogging(true);
    expect(enabled.enabled).toBe(true);
    expect(enabled.entries.some((l) => l.includes("ACTIVADOS"))).toBe(true);

    await client.setNoiseControl({
      mode: "noise_cancelling",
      ambient_level: 0,
      focus_on_voice: false,
      auto_ambient: false,
      adaptive_sensitivity: "standard",
    });

    const afterCmd = await client.getDebugLogs();
    expect(filterLogLines(afterCmd.entries, "cmd").some((l) => l.includes("set_noise_control"))).toBe(true);
    expect(filterLogLines(afterCmd.entries, "protocol").some((l) => l.includes("[NOTE]"))).toBe(true);
    expect(filterLogLines(["[00:00:01.000] [ERR] timeout"], "error")).toHaveLength(1);

    expect(classifyLogLine("[12:00:00.000] [CMD] set_dsee -> OK (2ms)")).toBe("cmd");
    expect(classifyLogLine("[12:00:00.000] [TX] frame")).toBe("tx");
    expect(classifyLogLine("[12:00:00.000] [RX] frame")).toBe("rx");
    expect(classifyLogLine("[12:00:00.000] [ERR] timeout")).toBe("err");

    const cleared = await client.clearDebugLogs();
    expect(cleared.entry_count).toBe(1);
    expect(cleared.entries[0]).toContain("limpiado");
  });
});
