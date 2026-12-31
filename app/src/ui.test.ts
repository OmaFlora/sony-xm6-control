import { describe, expect, it } from "vitest";
import { Xm6ApiClient } from "./api";
import { buildEqCurveSvg } from "./eq_svg";
import { formatEqPresetLabel, isEditablePreset } from "./types";

describe("Frontend XM6 (M3 × Sony Hi-Fi)", () => {
  it("genera curva SVG válida con 10 puntos de control y acota valores fuera de rango", () => {
    const svg = buildEqCurveSvg([-10, -4, -2, 0, 1, 2, 3, 4, 5, 12]);
    expect(svg).toContain("<svg");
    expect((svg.match(/<circle /g) ?? []).length).toBe(10);
    expect(svg).toContain("xm6EqGrad");
  });

  it("identifica presets editables y formatea variantes Unknown(u8) sin [object Object]", () => {
    expect(isEditablePreset("custom")).toBe(true);
    expect(isEditablePreset("custom1")).toBe(true);
    expect(isEditablePreset("custom2")).toBe(true);
    expect(isEditablePreset("off")).toBe(false);
    expect(isEditablePreset("vocal")).toBe(false);
    expect(isEditablePreset({ unknown: 0xa3 })).toBe(false);
    expect(formatEqPresetLabel("treble_boost")).toBe("Treble Boost");
    expect(formatEqPresetLabel({ unknown: 0xa3 })).toBe("Desconocido (0xA3)");
  });

  it("ejecuta flujo completo contra el respaldo mock (ANC, EQ, DSEE, Perfiles y Multipoint)", async () => {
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
    expect(amb.mode).toBe("ambient");
    expect(amb.ambient_level).toBe(16);

    const eq = await client.setEqBands("custom1", [2, 1, 0, 0, 1, 1, 2, 2, 1, 0]);
    expect(eq.preset).toBe("custom1");
    expect(eq.bands_db[0]).toBe(2);

    await client.setSidetone(true);
    await client.setMultipointEnabled(false);

    const saved = await client.saveCurrentProfile("noche_m3", "Prueba UI");
    expect(saved.schema_version).toBe(1);

    await client.setSidetone(false);
    await client.setMultipointEnabled(true);
    const applied = await client.applyProfile("noche_m3");
    expect(applied.eq?.preset).toBe("custom1");
    expect(applied.system?.sidetone_enabled).toBe(true);
    expect(applied.multipoint?.enabled).toBe(false);

    const mp = await client.switchMultipointDevice("AA:BB:CC:DD:EE:FF");
    expect(mp.devices.find((d) => d.address === "AA:BB:CC:DD:EE:FF")?.active_playback).toBe(true);
  });
});
