import { useEffect, useState } from "react";
import type { OverlayBridge } from "./bridge";
import { HOTKEYS, type CaptureStatus, type HotkeySupport } from "./types";
import { AudioBar, AudioPanel } from "./AudioViews";
import { ReleasePanel } from "./ReleaseViews";
import { CompactSuggestionBar, SuggestionPanel } from "./SuggestionViews";
import { TranscriptionPanel } from "./TranscriptionViews";
import { useAudio } from "./useAudio";
import { useOverlay } from "./useOverlay";
import { useSuggestions } from "./useSuggestions";
import { useTranscription } from "./useTranscription";

function CaptureBadge({ capture }: { capture: CaptureStatus }) {
  const [text, tone] = capture.active
    ? ["Oculto en capturas", "bg-emerald-500/20 text-emerald-200"]
    : capture.requested && capture.supported
      ? ["Exclusión no aplicada", "bg-amber-500/25 text-amber-100"]
      : ["Visible en capturas", "bg-amber-500/25 text-amber-100"];
  return (
    <span
      className={`rounded px-1.5 py-0.5 text-[10px] font-medium ${tone}`}
      title={capture.error ?? text}
    >
      {text}
    </span>
  );
}

function DesktopShortcuts(props: {
  support: HotkeySupport;
  error: string | null;
  onChange(enabled: boolean): void;
}) {
  if (props.support === "native") return null;
  const ready = props.support === "desktopReady";
  return (
    <div className="mt-2 space-y-1">
      {props.support === "manual" ? (
        <p className="text-amber-200">
          En esta sesión los atajos no funcionan solos. Créalos en los ajustes de tu escritorio con
          el comando de la app y <code>--action=toggle-visibility</code>, <code>toggle-pause</code>{" "}
          o <code>request-suggestion</code>.
        </p>
      ) : (
        <>
          <p className={ready ? "text-white/50" : "text-amber-200"}>
            {ready
              ? "Configurados en GNOME. Puedes cambiarlos en Configuración → Teclado."
              : "En Wayland los atajos los gestiona GNOME y aún no están configurados."}
          </p>
          <button
            type="button"
            onClick={() => props.onChange(!ready)}
            className="rounded bg-white/10 px-2 py-1 hover:bg-white/20"
          >
            {ready ? "Quitar atajos de GNOME" : "Configurar atajos en GNOME"}
          </button>
        </>
      )}
      {props.error && <p className="text-red-200">{props.error}</p>}
    </div>
  );
}

function CaptureExtension(props: {
  capture: CaptureStatus;
  error: string | null;
  onChange(installed: boolean): void;
}) {
  const { setup } = props.capture;
  if (setup === "builtIn" || setup === "unavailable") return null;
  const add = setup === "available";
  return (
    <div className="mt-1 space-y-1">
      {add && (
        <p className="text-white/50">
          Se puede ocultar con una extensión de GNOME, que se instala solo para tu usuario.
        </p>
      )}
      {setup === "loginRequired" && (
        <p className="text-amber-200">
          Extensión instalada. Cierra la sesión de Ubuntu y vuelve a entrar para activarla.
        </p>
      )}
      {setup === "unsupported" && (
        <p className="text-amber-200">
          La extensión instalada no funciona con este escritorio o versión de GNOME.
        </p>
      )}
      <button
        type="button"
        onClick={() => props.onChange(add)}
        className="rounded bg-white/10 px-2 py-1 hover:bg-white/20"
      >
        {add ? "Instalar extensión de GNOME" : "Quitar extensión de GNOME"}
      </button>
      {props.error && <p className="text-red-200">{props.error}</p>}
    </div>
  );
}

function IconButton(props: { label: string; onClick(): void; children: string }) {
  return (
    <button
      type="button"
      aria-label={props.label}
      title={props.label}
      onClick={props.onClick}
      className="grid size-6 place-items-center rounded text-sm text-white/70 hover:bg-white/10 hover:text-white"
    >
      {props.children}
    </button>
  );
}

export function Overlay({ bridge }: { bridge: OverlayBridge }) {
  const overlay = useOverlay(bridge);
  const audio = useAudio(bridge);
  const transcription = useTranscription(bridge);
  const suggestions = useSuggestions(bridge, transcription.status?.sessionId ?? null);
  const [commsMode, setCommsMode] = useState(false);
  const { status, setMode } = overlay;
  const expanded = status?.mode === "expanded";

  useEffect(() => {
    if (!expanded) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setMode("compact");
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [expanded, setMode]);

  if (!status) {
    return (
      <Shell>
        <p className="p-3 text-xs text-white/60">{overlay.error ?? "Iniciando…"}</p>
      </Shell>
    );
  }

  const failures = status.hotkeyFailures;

  return (
    <Shell>
      <header data-tauri-drag-region className="flex items-center gap-2 px-3 pt-2.5">
        <span data-tauri-drag-region className="flex-1 truncate text-xs text-white/80">
          AI Meeting Copilot
        </span>
        <CaptureBadge capture={status.capture} />
        <IconButton
          label={expanded ? "Contraer" : "Expandir"}
          onClick={() => setMode(expanded ? "compact" : "expanded")}
        >
          {expanded ? "▾" : "▸"}
        </IconButton>
        <IconButton label="Ocultar" onClick={() => setMode("hidden")}>
          ✕
        </IconButton>
      </header>

      <AudioBar audio={audio} />

      <CompactSuggestionBar
        suggestions={suggestions}
        hotkeyRequested={overlay.suggestionRequests > 0}
      />

      {failures.length > 0 && (
        <p role="alert" className="mx-3 mb-2 rounded bg-red-500/25 px-2 py-1 text-xs text-red-100">
          Atajos no registrados: {failures.map((f) => f.accelerator).join(", ")}
        </p>
      )}

      {expanded && (
        <section className="flex-1 space-y-3 overflow-y-auto border-t border-white/10 px-3 py-3 text-xs">
          <Panel title="Audio">
            <AudioPanel audio={audio} />
          </Panel>
          <Panel title="Transcripción">
            <TranscriptionPanel transcription={transcription} />
          </Panel>
          <Panel title="Sugerencias">
            <SuggestionPanel suggestions={suggestions} />
          </Panel>
          <Panel title="Privacidad">
            <label className="flex items-center gap-2">
              <input
                type="checkbox"
                checked={status.capture.requested && status.capture.supported}
                disabled={!status.capture.supported}
                onChange={(e) => overlay.setCaptureExclusion(e.target.checked)}
              />
              Ocultar el overlay en capturas de pantalla
            </label>
            {status.capture.supported ? (
              <>
                <p className="mt-1 text-white/50">
                  Depende del método de captura: no garantiza invisibilidad total.
                </p>
                {status.capture.error && (
                  <p className="mt-1 text-amber-200">{status.capture.error}</p>
                )}
              </>
            ) : (
              <p className="mt-1 text-amber-200">
                Ahora no está oculto: los demás verán el overlay si compartes la pantalla completa.
                Comparte solo una ventana u oculta el overlay.
              </p>
            )}
            <CaptureExtension
              capture={status.capture}
              error={overlay.error}
              onChange={overlay.setCaptureExtension}
            />
            {overlay.appInfo?.platform === "windows" && (
              <label className="mt-2 flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={commsMode}
                  onChange={(e) => {
                    setCommsMode(e.target.checked);
                    audio.setCommunicationsMode(e.target.checked);
                  }}
                />
                Procesamiento de voz de Windows (puede bajar el volumen de otras apps)
              </label>
            )}
          </Panel>
          <Panel title="Historial y sistema">
            <ReleasePanel bridge={bridge} />
          </Panel>
          <Panel title="Atajos">
            <ul className="space-y-0.5">
              {HOTKEYS.map((h) => {
                const failed = failures.some((f) => f.accelerator === h.accelerator);
                return (
                  <li key={h.accelerator} className="flex justify-between gap-2">
                    <span>{h.label}</span>
                    <kbd className={failed ? "text-red-300 line-through" : "text-white/70"}>
                      {h.accelerator}
                    </kbd>
                  </li>
                );
              })}
            </ul>
            <DesktopShortcuts
              support={status.hotkeySupport}
              error={overlay.error}
              onChange={overlay.setDesktopShortcuts}
            />
          </Panel>
          {overlay.appInfo && (
            <p className="text-white/40">
              {overlay.appInfo.name} v{overlay.appInfo.version}
            </p>
          )}
        </section>
      )}
    </Shell>
  );
}

function Shell({ children }: { children: React.ReactNode }) {
  return (
    <main className="flex h-screen flex-col overflow-hidden rounded-xl border border-white/10 bg-neutral-900/85 text-white backdrop-blur select-none">
      {children}
    </main>
  );
}

function Panel({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div>
      <h2 className="mb-1 font-semibold tracking-wide text-white/60 uppercase">{title}</h2>
      <div className="text-white/80">{children}</div>
    </div>
  );
}
