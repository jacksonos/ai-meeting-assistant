import { useCallback, useEffect, useState } from "react";
import type { OverlayBridge } from "./bridge";
import type { AudioChannel, AudioLevels, AudioStatus, DeviceInfo, DeviceSelection } from "./types";

export interface AudioState {
  /** Authoritative: only ever set from native `audio://status` / command results. */
  status: AudioStatus | null;
  levels: AudioLevels | null;
  devices: DeviceInfo[];
  error: string | null;
  start(): void;
  stop(): void;
  setPaused(paused: boolean): void;
  setChannelEnabled(channel: AudioChannel, enabled: boolean): void;
  setDevice(channel: AudioChannel, selection: DeviceSelection): void;
  setCommunicationsMode(enabled: boolean): void;
  loadDevices(): void;
}

export function useAudio(bridge: OverlayBridge): AudioState {
  const [status, setStatus] = useState<AudioStatus | null>(null);
  const [levels, setLevels] = useState<AudioLevels | null>(null);
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [error, setError] = useState<string | null>(null);

  const fail = useCallback((e: unknown) => setError(String(e)), []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const keep = (unlisten: () => void) => (disposed ? unlisten() : unlisteners.push(unlisten));

    // Subscribe first, then fetch, so no change between both is lost.
    bridge
      .onAudioStatus((s) => {
        setStatus(s);
        if (s.listening !== "listening") setLevels(null);
      })
      .then(keep, fail);
    bridge.onAudioLevels(setLevels).then(keep, fail);
    bridge.getAudioStatus().then((s) => !disposed && setStatus((cur) => cur ?? s), fail);

    return () => {
      disposed = true;
      unlisteners.forEach((u) => u());
    };
  }, [bridge, fail]);

  // Command results are the last *published* status and may be stale: the
  // event is authoritative, so they are only used for errors.
  const run = useCallback(
    (p: Promise<unknown>) => {
      setError(null);
      p.catch(fail);
    },
    [fail],
  );

  return {
    status,
    levels,
    devices,
    error,
    start: useCallback(() => run(bridge.startListening()), [bridge, run]),
    stop: useCallback(() => run(bridge.stopListening()), [bridge, run]),
    setPaused: useCallback((p: boolean) => run(bridge.setAudioPaused(p)), [bridge, run]),
    setChannelEnabled: useCallback(
      (c: AudioChannel, e: boolean) => run(bridge.setChannelEnabled(c, e)),
      [bridge, run],
    ),
    setDevice: useCallback(
      (c: AudioChannel, s: DeviceSelection) => run(bridge.setAudioDevice(c, s)),
      [bridge, run],
    ),
    setCommunicationsMode: useCallback(
      (e: boolean) => run(bridge.setCommunicationsMode(e)),
      [bridge, run],
    ),
    loadDevices: useCallback(
      () => void bridge.listAudioDevices().then(setDevices, fail),
      [bridge, fail],
    ),
  };
}
