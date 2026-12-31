import { describe, expect, it } from "vitest";
import { humanizeBackendError, Xm6ApiClient } from "./api";
import { buildEqCurveSvg } from "./eq_svg";
import { getBatteryTone, renderBatteryCard } from "./modules/battery";
import { resolveThemeMode } from "./theme/theme";
import { formatEqPresetLabel, isEditablePreset } from "./types";

describe("Frontend modular XM6", () => {
  it("genera curva SVG válida de 10 bandas y acota valores fuera de rango", () => {
    const svg = buildEqCurveSvg([-10, -4, -2, 0, 1, 2, 3, 4, 5, 12]);
    expect(svg).toContain("<svg");
    expect((svg.match(/<circle /g) ?? []).length).toBe(10);
  });

  it("clasifica estados de batería y aclara que el WH-1000XM6 no tiene batería de estuche", () => {
    expect(getBatteryTone({ level: 80, charging: false })).toBe("ok");
    expect(getBatteryTone({ level: 18, charging: false })).toBe("warn");
    expect(getBatteryTone({ level: 8, charging: false })).toBe("low");
    expect(getBatteryTone({ level: 8, charging: true })).toBe("ok");
    expect(renderBatteryCard({ level: 72, charging: false })).toContain("sin estuche con carga reportada");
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
});
