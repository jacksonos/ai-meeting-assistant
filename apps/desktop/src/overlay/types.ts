import type {
  CopilotEvent,
  ModelInfo,
  ModelProfile,
  ModelsResponse,
  Question,
  Suggestion,
  SuggestionAlternative,
  SuggestionDepth,
  SuggestionStyle,
  TranscriptSegment,
  TranscriptSource,
  TranscriptionLanguageMode,
} from "@copilot/contracts";

export type {
  CopilotEvent,
  ModelInfo,
  ModelProfile,
  ModelsResponse,
  Question,
  Suggestion,
  SuggestionAlternative,
  SuggestionDepth,
  SuggestionStyle,
  TranscriptSegment,
  TranscriptSource,
  TranscriptionLanguageMode,
};

// Mirrors the Rust types in src-tauri/src/{overlay.rs,windows,hotkeys}.
// Desktop-internal IPC, so it is not part of @copilot/contracts.

export type OverlayMode = "compact" | "expanded" | "hidden";

export type HotkeyAction = "toggleVisibility" | "togglePause" | "requestSuggestion";

/**
 * available / loginRequired / installed: state of the optional GNOME extension
 * (ADR-023). unsupported: installed, but not for this GNOME. unavailable: this system cannot hide the overlay.
 */
export type CaptureSetup =
  "builtIn" | "unavailable" | "available" | "loginRequired" | "installed" | "unsupported";

export interface CaptureStatus {
  /** False where the system cannot hide a window from capture right now. */
  supported: boolean;
  setup: CaptureSetup;
  requested: boolean;
  active: boolean;
  error: string | null;
}

export interface HotkeyFailure {
  accelerator: string;
  action: HotkeyAction;
  reason: string;
}

/**
 * native: registered by the app. desktopPending / desktopReady: owned by the
 * desktop settings (GNOME on Wayland). manual: the user must bind them.
 */
export type HotkeySupport = "native" | "desktopPending" | "desktopReady" | "manual";

export interface OverlayStatus {
  mode: OverlayMode;
  capture: CaptureStatus;
  hotkeyFailures: HotkeyFailure[];
  hotkeySupport: HotkeySupport;
}

export interface AppInfo {
  name: string;
  version: string;
  /** Rust's `std::env::consts::OS`: "windows", "linux"… */
  platform: string;
}

/** Defaults from ADR-014, shown in the UI. Source of truth: src-tauri/src/hotkeys. */
export const HOTKEYS: { accelerator: string; label: string; action?: HotkeyAction }[] = [
  { accelerator: "Ctrl+Alt+Space", label: "Mostrar / ocultar", action: "toggleVisibility" },
  { accelerator: "Ctrl+Alt+P", label: "Pausar / reanudar escucha", action: "togglePause" },
  { accelerator: "Ctrl+Alt+Enter", label: "Pedir respuesta", action: "requestSuggestion" },
  { accelerator: "Esc", label: "Cerrar vista expandida (con el overlay enfocado)" },
];

// Audio IPC: mirrors audio-core (engine.rs, supervisor.rs, meter.rs, backend.rs) JSON.

export type ListeningState = "idle" | "listening" | "paused";
export type AudioChannel = "system" | "microphone";
export type DeviceKind = "render" | "capture";

export interface DeviceInfo {
  id: string;
  name: string;
  kind: DeviceKind;
  isDefault: boolean;
}

export type DeviceSelection = { kind: "default" } | { kind: "specific"; id: string };

export type ChannelState =
  | { kind: "disabled" }
  | { kind: "idle" }
  | { kind: "starting" }
  | { kind: "capturing" }
  | { kind: "reconnecting"; attempt: number }
  | { kind: "error"; message: string };

export interface ChannelStatus {
  enabled: boolean;
  state: ChannelState;
  device: DeviceInfo | null;
  fallback: boolean;
}

export interface AudioStatus {
  listening: ListeningState;
  system: ChannelStatus;
  microphone: ChannelStatus;
  echoSuspected: boolean;
}

export interface MeterSnapshot {
  rmsDb: number;
  peak: number;
  speech: boolean;
  drops: number;
}

export interface AudioLevels {
  system: MeterSnapshot;
  microphone: MeterSnapshot;
  echoSuspected: boolean;
}

// Transcription IPC: mirrors transcription-core (lib.rs) JSON.

export type ChannelTranscriptionState =
  | { kind: "idle" }
  | { kind: "connecting" }
  | { kind: "streaming" }
  | { kind: "reconnecting"; attempt: number }
  | { kind: "error"; message: string };

export interface TranscriptionStatus {
  sessionId: string | null;
  language: TranscriptionLanguageMode;
  vocabularyPrompt: string;
  system: ChannelTranscriptionState;
  microphone: ChannelTranscriptionState;
}

export interface TranscriptionConfigUpdate {
  language: TranscriptionLanguageMode;
  vocabularyPrompt: string;
}

export interface SuggestionPreferences {
  style: SuggestionStyle;
  depth: SuggestionDepth;
  language: TranscriptionLanguageMode;
  modelProfile: ModelProfile;
}

export interface AppSettings {
  captureExcluded: boolean;
  communicationsMode: boolean;
  historyEnabled: boolean;
  language: TranscriptionLanguageMode;
  vocabularyPrompt: string;
  suggestionStyle: SuggestionStyle;
  suggestionDepth: SuggestionDepth;
  modelProfile: ModelProfile;
  gatewayUrl: string;
}

export interface HistorySessionSummary {
  id: string;
  startedAt: number;
  endedAt: number;
  segmentCount: number;
}

export interface UpdateStatus {
  currentVersion: string;
  latestVersion: string | null;
  updateAvailable: boolean;
  releaseUrl: string | null;
  notes: string | null;
}
