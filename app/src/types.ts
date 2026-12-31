/**
 * Tipos de dominio espejo 1:1 del contrato IPC/FFI v1 definido en `crates/xm6-core`.
 */

export const EQ_BAND_FREQUENCIES_HZ = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000] as const;
export const EQ_BAND_LABELS = ["31", "63", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"] as const;

export type NoiseControlMode = "off" | "noise_cancelling" | "ambient";
export type AdaptiveSensitivity = "standard" | "high" | "low";
export type DseeMode = "off" | "auto";
export type SpeakToChatSensitivity = "auto" | "high" | "low";
export type SpeakToChatTimeout = "short" | "standard" | "long" | "off";
export type AutoPowerOffTimeout =
  | "off"
  | "when_taken_off"
  | "after5_min"
  | "after30_min"
  | "after1_hour"
  | "after3_hours";

export type EqPresetId =
  | "off"
  | "bright"
  | "excited"
  | "mellow"
  | "relaxed"
  | "vocal"
  | "treble_boost"
  | "bass_boost"
  | "speech"
  | "heavy"
  | "clear"
  | "hard"
  | "soft"
  | "custom"
  | "custom1"
  | "custom2"
  | { unknown: number };

export interface BatteryState {
  level: number;
  charging: boolean;
}

export interface NoiseControlState {
  mode: NoiseControlMode;
  ambient_level: number;
  focus_on_voice: boolean;
  auto_ambient: boolean;
  adaptive_sensitivity: AdaptiveSensitivity;
}

export interface EqCapabilities {
  band_count: number;
  step_count: number;
  presets: EqPresetId[];
}

export interface EqState {
  preset: EqPresetId;
  bands_db: number[];
}

export interface SpeakToChatState {
  enabled: boolean;
  sensitivity: SpeakToChatSensitivity;
  timeout: SpeakToChatTimeout;
}

export interface SystemSettings {
  pause_when_taken_off: boolean | null;
  auto_power_off: AutoPowerOffTimeout | null;
  touch_panel_enabled: boolean | null;
  sidetone_enabled: boolean | null;
}

export interface MultipointDevice {
  address: string;
  name: string;
  connected: boolean;
  active_playback: boolean;
}

export interface MultipointState {
  enabled: boolean | null;
  devices: MultipointDevice[];
}

export interface DeviceInfo {
  model_name: string | null;
  firmware_version: string | null;
  protocol_version: string | null;
}

export interface DeviceState {
  info: DeviceInfo;
  battery: BatteryState | null;
  noise_control: NoiseControlState | null;
  eq: EqState | null;
  eq_capabilities: EqCapabilities | null;
  dsee: DseeMode | null;
  speak_to_chat: SpeakToChatState | null;
  system: SystemSettings | null;
  multipoint: MultipointState | null;
}

export interface Profile {
  schema_version: number;
  name: string;
  description?: string | null;
  noise_control?: NoiseControlState | null;
  eq?: EqState | null;
  dsee?: DseeMode | null;
  speak_to_chat?: SpeakToChatState | null;
  system?: SystemSettings | null;
  multipoint_enabled?: boolean | null;
}

export interface BluetoothDeviceInfo {
  name: string;
  address: string;
  connected: boolean;
  supports_mdr_v2: boolean;
  supports_mdr_v1: boolean;
  rfcomm_channel: number | null;
}

export interface BackendConnectionInfo {
  backend_kind: "mock" | "daemon" | "direct";
  connected: boolean;
  target_label: string;
  protocol_log_tail: string[];
  debug_logging_enabled: boolean;
  log_file_path: string;
}

export interface DebugLogStatus {
  enabled: boolean;
  log_file_path: string;
  entry_count: number;
  entries: string[];
}

export type LogFilterKind = "all" | "cmd" | "protocol" | "error";

export interface EventLogEntry {
  ts: string;
  summary: string;
  raw_json: string;
}

export type ThemeMode = "dark" | "light" | "system";
export type ColorSeed = "champagne" | "cobalt" | "emerald" | "coral" | "teal" | "crimson";
export type TabId = "noise" | "eq" | "profiles" | "system" | "monitor";

export interface PresetMeta {
  id: Exclude<EqPresetId, { unknown: number }>;
  label: string;
  editable: boolean;
}

export const EQ_PRESET_CATALOG: PresetMeta[] = [
  { id: "off", label: "Off", editable: false },
  { id: "heavy", label: "Heavy", editable: false },
  { id: "clear", label: "Clear", editable: false },
  { id: "hard", label: "Hard", editable: false },
  { id: "soft", label: "Soft", editable: false },
  { id: "bright", label: "Bright", editable: false },
  { id: "excited", label: "Excited", editable: false },
  { id: "mellow", label: "Mellow", editable: false },
  { id: "relaxed", label: "Relaxed", editable: false },
  { id: "vocal", label: "Vocal", editable: false },
  { id: "treble_boost", label: "Treble Boost", editable: false },
  { id: "bass_boost", label: "Bass Boost", editable: false },
  { id: "speech", label: "Speech", editable: false },
  { id: "custom", label: "Custom", editable: true },
  { id: "custom1", label: "Custom 1", editable: true },
  { id: "custom2", label: "Custom 2", editable: true },
];

export function isEditablePreset(preset: EqPresetId): boolean {
  return preset === "custom" || preset === "custom1" || preset === "custom2";
}

export function formatEqPresetLabel(preset: EqPresetId): string {
  if (typeof preset === "object" && preset !== null && "unknown" in preset) {
    return `Desconocido (0x${preset.unknown.toString(16).toUpperCase().padStart(2, "0")})`;
  }
  return EQ_PRESET_CATALOG.find((p) => p.id === preset)?.label ?? String(preset);
}
