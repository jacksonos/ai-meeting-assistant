import { useCallback, useEffect, useState } from "react";
import type { OverlayBridge } from "./bridge";
import type { AppSettings, HistorySessionSummary, ModelInfo, UpdateStatus } from "./types";

export function ReleasePanel({ bridge }: { bridge: OverlayBridge }) {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [sessions, setSessions] = useState<HistorySessionSummary[]>([]);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [update, setUpdate] = useState<UpdateStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [geminiLive, setGeminiLive] = useState(false);

  const loadAll = useCallback(() => {
    bridge.getGeminiLive().then(setGeminiLive, (e) => setError(String(e)));
    bridge.getAppSettings().then(setSettings, (e) => setError(String(e)));
    bridge.listHistorySessions().then(setSessions, (e) => setError(String(e)));
    bridge.listModels().then(
      (r) => setModels(r.models),
      (e) => setError(String(e)),
    );
  }, [bridge]);

  useEffect(() => {
    loadAll();
  }, [loadAll]);

  const toggleHistory = (enabled: boolean) => {
    setError(null);
    bridge.setHistoryEnabled(enabled).then(setSettings, (e) => setError(String(e)));
  };

  const toggleGeminiLive = (enabled: boolean) => {
    setError(null);
    bridge.setGeminiLive(enabled).then(setGeminiLive, (e) => setError(String(e)));
  };

  const clearAll = () => {
    setError(null);
    bridge.clearHistory().then(
      () => setSessions([]),
      (e) => setError(String(e)),
    );
  };

  const runUpdateCheck = () => {
    setError(null);
    bridge.checkForUpdates().then(setUpdate, (e) => setError(String(e)));
  };

  return (
    <div className="space-y-3">
      <div className="space-y-1.5 rounded border border-white/10 p-2">
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            checked={settings?.historyEnabled ?? false}
            onChange={(e) => toggleHistory(e.target.checked)}
          />
          Guardar historial localmente (desactivado por defecto)
        </label>
        <div className="flex items-center justify-between text-[10px] text-white/60">
          <span>Sesiones guardadas: {sessions.length}</span>
          {sessions.length > 0 && (
            <button type="button" onClick={clearAll} className="text-red-300 hover:text-red-200">
              Borrar historial
            </button>
          )}
        </div>
      </div>

      <div className="space-y-1 rounded border border-white/10 p-2">
        <label className="flex items-center gap-2">
          <input
            type="checkbox"
            checked={geminiLive}
            onChange={(e) => toggleGeminiLive(e.target.checked)}
          />
          Gemini Live completo (experimental)
        </label>
        <p className="text-[10px] text-white/60">
          Solo funciona con TRANSCRIPTION_PROVIDER=gemini. El modo clásico ofrece 3 alternativas;
          este modo da una única respuesta del modelo.
        </p>
      </div>

      <div className="space-y-1 rounded border border-white/10 p-2">
        <span className="text-[10px] font-semibold text-white/60 uppercase">
          Modelos disponibles
        </span>
        {models.length === 0 ? (
          <p className="text-white/50">Sin modelos cargados.</p>
        ) : (
          <ul className="space-y-0.5 text-[11px]">
            {models.map((m) => (
              <li key={m.id} className="flex items-center justify-between gap-2">
                <span className="truncate">{m.id}</span>
                <span className={m.available ? "text-emerald-300" : "text-white/40"}>
                  {m.available ? "Disponible" : "Sin clave"}
                </span>
              </li>
            ))}
          </ul>
        )}
      </div>

      <div className="space-y-1 rounded border border-white/10 p-2">
        <div className="flex items-center justify-between gap-2">
          <span className="text-white/70">Actualizaciones</span>
          <button
            type="button"
            onClick={runUpdateCheck}
            className="rounded bg-white/15 px-2 py-0.5 text-[11px] font-medium text-white hover:bg-white/25"
          >
            Buscar actualizaciones
          </button>
        </div>
        {update && (
          <p className="text-[11px] text-white/70">
            {update.updateAvailable
              ? `Nueva versión disponible: v${update.latestVersion} (actual v${update.currentVersion})`
              : `Versión al día (v${update.currentVersion})`}
          </p>
        )}
      </div>

      {error && (
        <p role="status" className="text-[10px] text-amber-200">
          {error}
        </p>
      )}
    </div>
  );
}
