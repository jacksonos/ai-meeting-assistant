import { useState } from "react";
import type { TranscriptionState } from "./useTranscription";
import type { ChannelTranscriptionState, TranscriptionLanguageMode } from "./types";

function channelTranscriptionText(state: ChannelTranscriptionState): string {
  switch (state.kind) {
    case "idle":
      return "Inactivo";
    case "connecting":
      return "Conectando";
    case "streaming":
      return "Transcribiendo";
    case "reconnecting":
      return `Reconectando (intento ${state.attempt})`;
    case "error":
      return `Error: ${state.message}`;
  }
}

function StatusPill({ label, state }: { label: string; state: ChannelTranscriptionState }) {
  const tone =
    state.kind === "streaming"
      ? "bg-emerald-500/20 text-emerald-200"
      : state.kind === "error"
        ? "bg-red-500/25 text-red-200"
        : state.kind === "reconnecting" || state.kind === "connecting"
          ? "bg-amber-500/25 text-amber-100"
          : "bg-white/10 text-white/60";
  return (
    <span className={`rounded px-1.5 py-0.5 text-[10px] ${tone}`}>
      {label}: {channelTranscriptionText(state)}
    </span>
  );
}

export function TranscriptionPanel({ transcription }: { transcription: TranscriptionState }) {
  const { segments, status, error, setConfig, clear } = transcription;
  const [language, setLanguage] = useState<TranscriptionLanguageMode>(
    status?.language ?? "auto",
  );
  const [prompt, setPrompt] = useState(status?.vocabularyPrompt ?? "");

  const applyConfig = () => {
    setConfig({ language, vocabularyPrompt: prompt });
  };

  return (
    <div className="space-y-2">
      {status && (
        <div className="flex flex-wrap gap-1.5">
          <StatusPill label="Sistema" state={status.system} />
          <StatusPill label="Micrófono" state={status.microphone} />
        </div>
      )}

      <div className="space-y-1.5 rounded border border-white/10 p-2">
        <label className="flex items-center justify-between gap-2">
          <span className="text-white/70">Idioma</span>
          <select
            aria-label="Idioma de transcripción"
            value={language}
            onChange={(e) => {
              const next = e.target.value as TranscriptionLanguageMode;
              setLanguage(next);
              setConfig({ language: next, vocabularyPrompt: prompt });
            }}
            className="rounded bg-neutral-800 px-1.5 py-0.5 text-white"
          >
            <option value="auto">Automático (ES/EN)</option>
            <option value="es">Español</option>
            <option value="en">English</option>
          </select>
        </label>

        <div className="flex items-center gap-1.5">
          <input
            type="text"
            aria-label="Vocabulario técnico"
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            placeholder="Ej: Kubernetes, Fastify, WASAPI"
            className="min-w-0 flex-1 rounded bg-neutral-800 px-1.5 py-0.5 text-white placeholder:text-white/40"
          />
          <button
            type="button"
            onClick={applyConfig}
            className="rounded bg-white/15 px-2 py-0.5 font-medium text-white hover:bg-white/25"
          >
            Aplicar
          </button>
        </div>
      </div>

      {error && (
        <p role="status" className="text-[10px] text-amber-200">
          {error}
        </p>
      )}

      <div className="space-y-1">
        <div className="flex items-center justify-between">
          <span className="text-[10px] text-white/50">Transcripción en vivo</span>
          {segments.length > 0 && (
            <button
              type="button"
              onClick={clear}
              className="text-[10px] text-white/60 hover:text-white"
            >
              Limpiar
            </button>
          )}
        </div>

        <div className="max-h-48 space-y-1.5 overflow-y-auto rounded border border-white/10 bg-black/20 p-2">
          {segments.length === 0 ? (
            <p className="text-white/50">Sin transcripción todavía.</p>
          ) : (
            segments.map((seg) => (
              <div key={seg.id} className="space-y-0.5">
                <div className="flex items-center gap-1.5 text-[10px]">
                  <span
                    className={`rounded px-1 py-0.2 font-medium ${
                      seg.source === "system"
                        ? "bg-sky-500/20 text-sky-200"
                        : "bg-violet-500/20 text-violet-200"
                    }`}
                  >
                    {seg.source === "system" ? "Sistema" : "Micrófono"}
                  </span>
                  {seg.language && (
                    <span className="text-white/40 uppercase">{seg.language}</span>
                  )}
                </div>
                <p
                  className={
                    seg.status === "partial" ? "italic text-white/65" : "text-white"
                  }
                >
                  {seg.text}
                </p>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
