import { useCallback, useEffect, useRef, useState } from "react";
import type { OverlayBridge } from "./bridge";
import type {
  CopilotEvent,
  Question,
  Suggestion,
  SuggestionAlternative,
  SuggestionPreferences,
} from "./types";

export interface ActiveSuggestion {
  id: string;
  sessionId: string;
  questionId: string;
  status: "streaming" | "completed" | "cancelled";
  alternatives: SuggestionAlternative[];
  rawText: string;
  modelId: string;
}

export interface SuggestionState {
  activeQuestion: Question | null;
  current: ActiveSuggestion | null;
  selectedRank: number;
  preferences: SuggestionPreferences;
  error: string | null;
  setSelectedRank(rank: number): void;
  request(question?: string): void;
  cancel(): void;
  updatePreferences(patch: Partial<SuggestionPreferences>): void;
}

const DEFAULT_PREFS: SuggestionPreferences = {
  style: "technical",
  depth: "medium",
  language: "auto",
  modelProfile: "ultra_fast",
};

export function useSuggestions(
  bridge: OverlayBridge,
  sessionId: string | null,
): SuggestionState {
  const [activeQuestion, setActiveQuestion] = useState<Question | null>(null);
  const [current, setCurrent] = useState<ActiveSuggestion | null>(null);
  const [selectedRank, setSelectedRank] = useState(1);
  const [preferences, setPreferences] = useState<SuggestionPreferences>(DEFAULT_PREFS);
  const [error, setError] = useState<string | null>(null);
  const sessionIdRef = useRef(sessionId);
  useEffect(() => {
    sessionIdRef.current = sessionId;
  }, [sessionId]);

  const fail = useCallback((e: unknown) => setError(String(e)), []);

  const request = useCallback(
    (question?: string) => {
      setError(null);
      bridge.requestSuggestion(sessionIdRef.current ?? undefined, question).catch(fail);
    },
    [bridge, fail],
  );

  const cancel = useCallback(() => {
    setError(null);
    bridge.cancelSuggestion(sessionIdRef.current ?? undefined).catch(fail);
  }, [bridge, fail]);

  const updatePreferences = useCallback(
    (patch: Partial<SuggestionPreferences>) => {
      setError(null);
      setPreferences((prev) => {
        const next = { ...prev, ...patch };
        bridge.setSuggestionPreferences(next).then(setPreferences, fail);
        return next;
      });
    },
    [bridge, fail],
  );

  useEffect(() => {
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const keep = (u: () => void) => (disposed ? u() : unlisteners.push(u));

    const handleEvent = (ev: CopilotEvent) => {
      switch (ev.type) {
        case "question.detected":
          setActiveQuestion(ev.payload);
          break;
        case "suggestion.started": {
          const s: Suggestion = ev.payload;
          setSelectedRank(1);
          setCurrent({
            id: s.id,
            sessionId: s.sessionId,
            questionId: s.questionId,
            status: s.status,
            alternatives: s.alternatives,
            rawText: "",
            modelId: s.modelId,
          });
          break;
        }
        case "suggestion.delta": {
          const d = ev.payload;
          setCurrent((cur) =>
            cur && cur.id === d.id
              ? {
                  ...cur,
                  status: "streaming",
                  rawText: d.text,
                  alternatives: d.alternatives,
                }
              : {
                  id: d.id,
                  sessionId: d.sessionId,
                  questionId: d.questionId,
                  status: "streaming",
                  rawText: d.text,
                  alternatives: d.alternatives,
                  modelId: "",
                },
          );
          break;
        }
        case "suggestion.completed": {
          const s = ev.payload;
          setCurrent({
            id: s.id,
            sessionId: s.sessionId,
            questionId: s.questionId,
            status: "completed",
            alternatives: s.alternatives,
            rawText: s.alternatives.map((a) => a.text).join("\n"),
            modelId: s.modelId,
          });
          break;
        }
        case "suggestion.cancelled": {
          const c = ev.payload;
          setCurrent((cur) =>
            cur && cur.id === c.id ? { ...cur, status: "cancelled" } : cur,
          );
          break;
        }
        case "error":
          setError(ev.payload.message);
          break;
      }
    };

    bridge.onSuggestionEvent(handleEvent).then(keep, fail);
    bridge
      .onHotkey((action) => {
        if (action === "requestSuggestion") {
          bridge.requestSuggestion(sessionIdRef.current ?? undefined).catch(fail);
        }
      })
      .then(keep, fail);

    return () => {
      disposed = true;
      unlisteners.forEach((u) => u());
    };
  }, [bridge, fail]);

  return {
    activeQuestion,
    current,
    selectedRank,
    preferences,
    error,
    setSelectedRank,
    request,
    cancel,
    updatePreferences,
  };
}
