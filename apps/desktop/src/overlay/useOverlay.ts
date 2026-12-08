import { useCallback, useEffect, useState } from "react";
import type { OverlayBridge } from "./bridge";
import type { AppInfo, OverlayMode, OverlayStatus } from "./types";

export interface OverlayState {
  status: OverlayStatus | null;
  appInfo: AppInfo | null;
  /** Local until the audio engine exists (M2). */
  paused: boolean;
  /** Incremented on each manual request; the suggestion engine arrives in M4. */
  suggestionRequests: number;
  error: string | null;
  setMode(mode: OverlayMode): void;
  setCaptureExclusion(excluded: boolean): void;
}

export function useOverlay(bridge: OverlayBridge): OverlayState {
  const [status, setStatus] = useState<OverlayStatus | null>(null);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [paused, setPaused] = useState(false);
  const [suggestionRequests, setSuggestionRequests] = useState(0);
  const [error, setError] = useState<string | null>(null);

  const fail = useCallback((e: unknown) => setError(String(e)), []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const keep = (unlisten: () => void) => (disposed ? unlisten() : unlisteners.push(unlisten));

    // Subscribe first, then fetch, so no status change between both is lost.
    bridge.onStatus(setStatus).then(keep, fail);
    bridge
      .onHotkey((action) => {
        if (action === "togglePause") setPaused((p) => !p);
        if (action === "requestSuggestion") setSuggestionRequests((n) => n + 1);
      })
      .then(keep, fail);
    bridge.getStatus().then((s) => !disposed && setStatus(s), fail);
    bridge.appInfo().then((i) => !disposed && setAppInfo(i), fail);

    return () => {
      disposed = true;
      unlisteners.forEach((u) => u());
    };
  }, [bridge, fail]);

  const setMode = useCallback(
    (mode: OverlayMode) => void bridge.setMode(mode).then(setStatus, fail),
    [bridge, fail],
  );
  const setCaptureExclusion = useCallback(
    (excluded: boolean) => void bridge.setCaptureExclusion(excluded).then(setStatus, fail),
    [bridge, fail],
  );

  return { status, appInfo, paused, suggestionRequests, error, setMode, setCaptureExclusion };
}
