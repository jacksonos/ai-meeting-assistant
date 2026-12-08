import { useCallback, useEffect, useState } from "react";
import type { OverlayBridge } from "./bridge";
import type {
  TranscriptSegment,
  TranscriptionConfigUpdate,
  TranscriptionStatus,
} from "./types";

export interface TranscriptionState {
  segments: TranscriptSegment[];
  status: TranscriptionStatus | null;
  error: string | null;
  setConfig(config: TranscriptionConfigUpdate): void;
  clear(): void;
}

/**
 * Inserts or updates a segment in place by `id` (partial -> partial -> final
 * without duplicate entries, as required by ADR-012 / transcription.md).
 */
export function upsertSegment(
  segments: TranscriptSegment[],
  incoming: TranscriptSegment,
  maxSegments = 200,
): TranscriptSegment[] {
  const index = segments.findIndex((s) => s.id === incoming.id);
  if (index >= 0) {
    const next = segments.slice();
    next[index] = incoming;
    return next;
  }
  const appended = [...segments, incoming];
  if (appended.length > maxSegments) {
    return appended.slice(appended.length - maxSegments);
  }
  return appended;
}

export function useTranscription(bridge: OverlayBridge): TranscriptionState {
  const [segments, setSegments] = useState<TranscriptSegment[]>([]);
  const [status, setStatus] = useState<TranscriptionStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  const fail = useCallback((e: unknown) => setError(String(e)), []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const keep = (unlisten: () => void) => (disposed ? unlisten() : unlisteners.push(unlisten));

    bridge
      .onTranscriptionSegment((seg) => setSegments((cur) => upsertSegment(cur, seg)))
      .then(keep, fail);
    bridge.onTranscriptionStatus(setStatus).then(keep, fail);
    bridge.getTranscriptionStatus().then((s) => !disposed && setStatus((cur) => cur ?? s), fail);

    return () => {
      disposed = true;
      unlisteners.forEach((u) => u());
    };
  }, [bridge, fail]);

  const setConfig = useCallback(
    (config: TranscriptionConfigUpdate) => {
      setError(null);
      bridge.setTranscriptionConfig(config).then(setStatus, fail);
    },
    [bridge, fail],
  );

  const clear = useCallback(() => setSegments([]), []);

  return { segments, status, error, setConfig, clear };
}
