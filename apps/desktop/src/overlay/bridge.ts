import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppInfo, HotkeyAction, OverlayMode, OverlayStatus } from "./types";

type Unlisten = () => void;

/** Everything the overlay UI needs from the native side. Injected so tests can fake it. */
export interface OverlayBridge {
  appInfo(): Promise<AppInfo>;
  getStatus(): Promise<OverlayStatus>;
  setMode(mode: OverlayMode): Promise<OverlayStatus>;
  setCaptureExclusion(excluded: boolean): Promise<OverlayStatus>;
  onStatus(handler: (status: OverlayStatus) => void): Promise<Unlisten>;
  onHotkey(handler: (action: HotkeyAction) => void): Promise<Unlisten>;
}

export const tauriBridge: OverlayBridge = {
  appInfo: () => invoke<AppInfo>("app_info"),
  getStatus: () => invoke<OverlayStatus>("get_overlay_status"),
  setMode: (mode) => invoke<OverlayStatus>("set_overlay_mode", { mode }),
  setCaptureExclusion: (excluded) => invoke<OverlayStatus>("set_capture_exclusion", { excluded }),
  onStatus: (handler) => listen<OverlayStatus>("overlay://status", (e) => handler(e.payload)),
  onHotkey: (handler) =>
    listen<{ action: HotkeyAction }>("overlay://hotkey", (e) => handler(e.payload.action)),
};
