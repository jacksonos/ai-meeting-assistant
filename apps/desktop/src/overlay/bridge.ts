import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppInfo,
  AppSettings,
  AudioChannel,
  AudioLevels,
  AudioStatus,
  CopilotEvent,
  DeviceInfo,
  DeviceSelection,
  HistorySessionSummary,
  HotkeyAction,
  ModelsResponse,
  OverlayMode,
  OverlayStatus,
  SuggestionPreferences,
  TranscriptSegment,
  TranscriptionConfigUpdate,
  TranscriptionStatus,
  UpdateStatus,
} from "./types";

type Unlisten = () => void;

/** Everything the overlay UI needs from the native side. Injected so tests can fake it. */
export interface OverlayBridge {
  appInfo(): Promise<AppInfo>;
  getStatus(): Promise<OverlayStatus>;
  setMode(mode: OverlayMode): Promise<OverlayStatus>;
  setCaptureExclusion(excluded: boolean): Promise<OverlayStatus>;
  setCaptureExtension(installed: boolean): Promise<OverlayStatus>;
  setDesktopShortcuts(enabled: boolean): Promise<OverlayStatus>;
  onStatus(handler: (status: OverlayStatus) => void): Promise<Unlisten>;
  onHotkey(handler: (action: HotkeyAction) => void): Promise<Unlisten>;
  getAudioStatus(): Promise<AudioStatus>;
  listAudioDevices(): Promise<DeviceInfo[]>;
  startListening(): Promise<AudioStatus>;
  stopListening(): Promise<AudioStatus>;
  setAudioPaused(paused: boolean): Promise<AudioStatus>;
  setChannelEnabled(channel: AudioChannel, enabled: boolean): Promise<AudioStatus>;
  setAudioDevice(channel: AudioChannel, selection: DeviceSelection): Promise<AudioStatus>;
  setCommunicationsMode(enabled: boolean): Promise<AudioStatus>;
  onAudioStatus(handler: (status: AudioStatus) => void): Promise<Unlisten>;
  onAudioLevels(handler: (levels: AudioLevels) => void): Promise<Unlisten>;
  getTranscriptionStatus(): Promise<TranscriptionStatus>;
  setTranscriptionConfig(config: TranscriptionConfigUpdate): Promise<TranscriptionStatus>;
  onTranscriptionSegment(handler: (segment: TranscriptSegment) => void): Promise<Unlisten>;
  onTranscriptionStatus(handler: (status: TranscriptionStatus) => void): Promise<Unlisten>;
  requestSuggestion(sessionId?: string, question?: string): Promise<void>;
  cancelSuggestion(sessionId?: string): Promise<void>;
  setSuggestionPreferences(prefs: SuggestionPreferences): Promise<SuggestionPreferences>;
  onSuggestionEvent(handler: (event: CopilotEvent) => void): Promise<Unlisten>;
  getAppSettings(): Promise<AppSettings>;
  setHistoryEnabled(enabled: boolean): Promise<AppSettings>;
  listHistorySessions(): Promise<HistorySessionSummary[]>;
  deleteHistorySession(sessionId: string): Promise<boolean>;
  clearHistory(): Promise<void>;
  listModels(): Promise<ModelsResponse>;
  checkForUpdates(): Promise<UpdateStatus>;
}

export const tauriBridge: OverlayBridge = {
  appInfo: () => invoke<AppInfo>("app_info"),
  getStatus: () => invoke<OverlayStatus>("get_overlay_status"),
  setMode: (mode) => invoke<OverlayStatus>("set_overlay_mode", { mode }),
  setCaptureExclusion: (excluded) => invoke<OverlayStatus>("set_capture_exclusion", { excluded }),
  setCaptureExtension: (installed) => invoke<OverlayStatus>("set_capture_extension", { installed }),
  setDesktopShortcuts: (enabled) => invoke<OverlayStatus>("set_desktop_shortcuts", { enabled }),
  onStatus: (handler) => listen<OverlayStatus>("overlay://status", (e) => handler(e.payload)),
  onHotkey: (handler) =>
    listen<{ action: HotkeyAction }>("overlay://hotkey", (e) => handler(e.payload.action)),
  getAudioStatus: () => invoke<AudioStatus>("get_audio_status"),
  listAudioDevices: () => invoke<DeviceInfo[]>("list_audio_devices"),
  startListening: () => invoke<AudioStatus>("start_listening"),
  stopListening: () => invoke<AudioStatus>("stop_listening"),
  setAudioPaused: (paused) => invoke<AudioStatus>("set_audio_paused", { paused }),
  setChannelEnabled: (channel, enabled) =>
    invoke<AudioStatus>("set_channel_enabled", { channel, enabled }),
  setAudioDevice: (channel, selection) =>
    invoke<AudioStatus>("set_audio_device", { channel, selection }),
  setCommunicationsMode: (enabled) => invoke<AudioStatus>("set_communications_mode", { enabled }),
  onAudioStatus: (handler) => listen<AudioStatus>("audio://status", (e) => handler(e.payload)),
  onAudioLevels: (handler) => listen<AudioLevels>("audio://levels", (e) => handler(e.payload)),
  getTranscriptionStatus: () => invoke<TranscriptionStatus>("get_transcription_status"),
  setTranscriptionConfig: (config) =>
    invoke<TranscriptionStatus>("set_transcription_config", {
      language: config.language,
      vocabularyPrompt: config.vocabularyPrompt,
    }),
  onTranscriptionSegment: (handler) =>
    listen<TranscriptSegment>("transcription://segment", (e) => handler(e.payload)),
  onTranscriptionStatus: (handler) =>
    listen<TranscriptionStatus>("transcription://status", (e) => handler(e.payload)),
  requestSuggestion: (sessionId, question) =>
    invoke<void>("request_suggestion", {
      sessionId: sessionId ?? null,
      question: question ?? null,
    }),
  cancelSuggestion: (sessionId) =>
    invoke<void>("cancel_suggestion", { sessionId: sessionId ?? null }),
  setSuggestionPreferences: (prefs) =>
    invoke<SuggestionPreferences>("set_suggestion_preferences", {
      style: prefs.style,
      depth: prefs.depth,
      language: prefs.language,
      modelProfile: prefs.modelProfile,
    }),
  onSuggestionEvent: (handler) =>
    listen<CopilotEvent>("suggestion://event", (e) => handler(e.payload)),
  getAppSettings: () => invoke<AppSettings>("get_app_settings"),
  setHistoryEnabled: (enabled) => invoke<AppSettings>("set_history_enabled", { enabled }),
  listHistorySessions: () => invoke<HistorySessionSummary[]>("list_history_sessions"),
  deleteHistorySession: (sessionId) => invoke<boolean>("delete_history_session", { sessionId }),
  clearHistory: () => invoke<void>("clear_history"),
  listModels: () => invoke<ModelsResponse>("list_models"),
  checkForUpdates: () => invoke<UpdateStatus>("check_for_updates"),
};
