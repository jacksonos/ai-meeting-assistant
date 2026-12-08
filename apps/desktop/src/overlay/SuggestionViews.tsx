import { useState } from "react";
import type { SuggestionState } from "./useSuggestions";
import type { ModelProfile, SuggestionDepth, SuggestionStyle } from "./types";

function selectedAlternative(suggestions: SuggestionState) {
  const alts = suggestions.current?.alternatives ?? [];
  return alts.find((a) => a.rank === suggestions.selectedRank) ?? alts[0] ?? null;
}

export function CompactSuggestionBar({
  suggestions,
  hotkeyRequested,
}: {
  suggestions: SuggestionState;
  hotkeyRequested: boolean;
}) {
  const { current, selectedRank, setSelectedRank } = suggestions;
  const activeAlt = selectedAlternative(suggestions);
  const isStreaming = current?.status === "streaming";
  const isCancelled = current?.status === "cancelled";

  let text = "Sin sugerencias todavía";
  if (isCancelled) {
    text = "Sugerencia cancelada";
  } else if (activeAlt?.text) {
    text = activeAlt.text;
  } else if (current?.rawText) {
    text = current.rawText;
  } else if (isStreaming) {
    text = "Generando respuesta…";
  } else if (hotkeyRequested) {
    text = "Respuesta solicitada…";
  }

  return (
    <div className="space-y-1 px-3 pt-2 pb-2.5">
      <div className="flex items-center gap-2">
        <p data-tauri-drag-region className="flex-1 truncate text-sm text-white">
          {text}
        </p>
        {isStreaming ? (
          <button
            type="button"
            onClick={suggestions.cancel}
            className="rounded bg-amber-500/25 px-2 py-0.5 text-[11px] font-medium text-amber-100 hover:bg-amber-500/35"
          >
            Cancelar
          </button>
        ) : (
          <button
            type="button"
            onClick={() => suggestions.request()}
            className="rounded bg-white/10 px-2 py-0.5 text-[11px] font-medium text-white/80 hover:bg-white/20"
          >
            Pedir
          </button>
        )}
      </div>

      {current && current.alternatives.length > 1 && (
        <div className="flex items-center gap-1">
          {current.alternatives.map((alt) => (
            <button
              key={alt.rank}
              type="button"
              onClick={() => setSelectedRank(alt.rank)}
              className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${
                selectedRank === alt.rank
                  ? "bg-emerald-500/30 text-emerald-100"
                  : "bg-white/10 text-white/60 hover:text-white"
              }`}
            >
              {alt.rank}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function SuggestionPanel({ suggestions }: { suggestions: SuggestionState }) {
  const { activeQuestion, current, preferences, updatePreferences } = suggestions;
  const [copiedRank, setCopiedRank] = useState<number | null>(null);

  const copyText = (rank: number, text: string) => {
    void navigator.clipboard?.writeText(text);
    setCopiedRank(rank);
    setTimeout(() => setCopiedRank((cur) => (cur === rank ? null : cur)), 1500);
  };

  return (
    <div className="space-y-2">
      {activeQuestion && (
        <div className="rounded border border-white/10 bg-white/5 p-2">
          <span className="text-[10px] font-semibold text-sky-200 uppercase">
            Pregunta detectada
          </span>
          <p className="mt-0.5 text-white">{activeQuestion.text}</p>
        </div>
      )}

      {current && current.alternatives.length > 0 ? (
        <div className="space-y-1.5">
          {current.alternatives.map((alt) => (
            <div key={alt.rank} className="rounded border border-white/10 bg-black/20 p-2">
              <div className="flex items-center justify-between gap-2 text-[10px]">
                <span className="font-semibold text-emerald-200">{alt.label}</span>
                <button
                  type="button"
                  onClick={() => copyText(alt.rank, alt.text)}
                  className="text-white/60 hover:text-white"
                >
                  {copiedRank === alt.rank ? "Copiado" : "Copiar"}
                </button>
              </div>
              <p className="mt-1 text-white/90">{alt.text}</p>
            </div>
          ))}
        </div>
      ) : (
        <p className="text-white/50">
          {current?.status === "streaming"
            ? "Generando alternativas…"
            : current?.status === "cancelled"
              ? "Generación cancelada."
              : "Sin sugerencias todavía."}
        </p>
      )}

      {suggestions.error && (
        <p role="status" className="text-[10px] text-amber-200">
          {suggestions.error}
        </p>
      )}

      <div className="space-y-1.5 rounded border border-white/10 p-2">
        <label className="flex items-center justify-between gap-2">
          <span className="text-white/70">Personalidad</span>
          <select
            aria-label="Personalidad de respuesta"
            value={preferences.style}
            onChange={(e) =>
              updatePreferences({ style: e.target.value as SuggestionStyle })
            }
            className="rounded bg-neutral-800 px-1.5 py-0.5 text-white"
          >
            <option value="technical">Técnica</option>
            <option value="executive">Ejecutiva</option>
            <option value="brief">Breve y natural</option>
            <option value="explanatory">Explicativa</option>
          </select>
        </label>

        <label className="flex items-center justify-between gap-2">
          <span className="text-white/70">Profundidad</span>
          <select
            aria-label="Profundidad de respuesta"
            value={preferences.depth}
            onChange={(e) =>
              updatePreferences({ depth: e.target.value as SuggestionDepth })
            }
            className="rounded bg-neutral-800 px-1.5 py-0.5 text-white"
          >
            <option value="short">Corta</option>
            <option value="medium">Media</option>
            <option value="deep">Profunda</option>
          </select>
        </label>

        <label className="flex items-center justify-between gap-2">
          <span className="text-white/70">Perfil de modelo</span>
          <select
            aria-label="Perfil de modelo"
            value={preferences.modelProfile}
            onChange={(e) =>
              updatePreferences({ modelProfile: e.target.value as ModelProfile })
            }
            className="rounded bg-neutral-800 px-1.5 py-0.5 text-white"
          >
            <option value="ultra_fast">Ultra rápido</option>
            <option value="balanced">Equilibrado</option>
            <option value="advanced">Avanzado</option>
          </select>
        </label>
      </div>
    </div>
  );
}
