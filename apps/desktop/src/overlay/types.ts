// Mirrors the Rust types in src-tauri/src/{overlay.rs,windows,hotkeys}.
// Desktop-internal IPC, so it is not part of @copilot/contracts.

export type OverlayMode = "compact" | "expanded" | "hidden";

export type HotkeyAction = "toggleVisibility" | "togglePause" | "requestSuggestion";

export interface CaptureStatus {
  requested: boolean;
  active: boolean;
  error: string | null;
}

export interface HotkeyFailure {
  accelerator: string;
  action: HotkeyAction;
  reason: string;
}

export interface OverlayStatus {
  mode: OverlayMode;
  capture: CaptureStatus;
  hotkeyFailures: HotkeyFailure[];
}

export interface AppInfo {
  name: string;
  version: string;
}

/** Defaults from ADR-014, shown in the UI. Source of truth: src-tauri/src/hotkeys. */
export const HOTKEYS: { accelerator: string; label: string; action?: HotkeyAction }[] = [
  { accelerator: "Ctrl+Alt+Space", label: "Mostrar / ocultar", action: "toggleVisibility" },
  { accelerator: "Ctrl+Alt+P", label: "Pausar / reanudar audio", action: "togglePause" },
  { accelerator: "Ctrl+Alt+Enter", label: "Pedir respuesta", action: "requestSuggestion" },
  { accelerator: "Esc", label: "Cerrar vista expandida (con el overlay enfocado)" },
];
