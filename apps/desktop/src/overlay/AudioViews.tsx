import { useEffect, useState } from "react";
import type { AudioState } from "./useAudio";
import type {
  AudioChannel,
  ChannelState,
  ChannelStatus,
  DeviceInfo,
  DeviceSelection,
  MeterSnapshot,
} from "./types";

const CHANNELS: { channel: AudioChannel; label: string; kind: DeviceInfo["kind"] }[] = [
  { channel: "system", label: "Sistema", kind: "render" },
  { channel: "microphone", label: "Micrófono", kind: "capture" },
];

/** -60 dB maps to 0 %, 0 dB to 100 %. */
export function dbToPercent(db: number): number {
  if (!Number.isFinite(db)) return 0;
  return Math.round(Math.min(100, Math.max(0, ((db + 60) / 60) * 100)));
}

export function channelStateText(state: ChannelState): string {
  switch (state.kind) {
    case "capturing":
      return "Capturando";
    case "reconnecting":
      return `Reconectando (intento ${state.attempt})`;
    case "error":
      return `Error: ${state.message}`;
    case "disabled":
      return "Desactivado";
    case "starting":
      return "Iniciando";
    case "idle":
      return "Inactivo";
  }
}

function Meter({ label, snapshot }: { label: string; snapshot: MeterSnapshot | null }) {
  const pct = snapshot ? dbToPercent(snapshot.rmsDb) : 0;
  return (
    <div className="flex flex-1 items-center gap-1.5">
      <span className="text-[10px] text-white/60">{label}</span>
      <div
        role="meter"
        aria-label={`Nivel ${label}`}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={pct}
        className="h-1.5 flex-1 overflow-hidden rounded bg-white/10"
      >
        <div
          className={`h-full ${snapshot?.speech ? "bg-emerald-400" : "bg-white/40"}`}
          style={{ width: `${pct}%` }}
        />
      </div>
    </div>
  );
}

/** Compact-view capture controls: consent button (ADR-016), indicator, meters, echo warning. */
export function AudioBar({ audio }: { audio: AudioState }) {
  const { status, levels } = audio;
  const listening = status?.listening ?? "idle";
  const echo = levels?.echoSuspected ?? status?.echoSuspected ?? false;
  const btn = "rounded px-2.5 py-1 text-xs font-semibold";
  return (
    <div className="space-y-1.5 px-3 pt-2">
      <div className="flex items-center gap-2">
        {listening === "idle" && (
          <button
            type="button"
            onClick={audio.start}
            disabled={!status}
            className={`${btn} bg-emerald-500 text-neutral-950 hover:bg-emerald-400 disabled:opacity-50`}
          >
            Escuchar
          </button>
        )}
        {listening === "listening" && (
          <>
            <span className="flex items-center gap-1 text-xs text-red-200">
              <span aria-hidden className="size-2 animate-pulse rounded-full bg-red-500" />
              Escuchando
            </span>
            <button
              type="button"
              onClick={() => audio.setPaused(true)}
              className={`${btn} bg-white/10 hover:bg-white/20`}
            >
              Pausar
            </button>
            <button
              type="button"
              onClick={audio.stop}
              className={`${btn} bg-red-500/80 hover:bg-red-500`}
            >
              Detener
            </button>
          </>
        )}
        {listening === "paused" && (
          <>
            <span className="flex items-center gap-1 text-xs text-amber-200">
              <span aria-hidden className="size-2 rounded-full bg-amber-400" />
              En pausa
            </span>
            <button
              type="button"
              onClick={() => audio.setPaused(false)}
              className={`${btn} bg-amber-400 text-neutral-950 hover:bg-amber-300`}
            >
              Reanudar
            </button>
            <button
              type="button"
              onClick={audio.stop}
              className={`${btn} bg-red-500/80 hover:bg-red-500`}
            >
              Detener
            </button>
          </>
        )}
        {echo && (
          <span className="ml-auto rounded bg-amber-500/25 px-1.5 py-0.5 text-[10px] font-medium text-amber-100">
            Posible eco: usa auriculares
          </span>
        )}
      </div>
      <div className="flex gap-3">
        <Meter label="Sistema" snapshot={levels?.system ?? null} />
        <Meter label="Micrófono" snapshot={levels?.microphone ?? null} />
      </div>
      {audio.error && (
        <p role="status" className="text-[10px] text-amber-200">
          {audio.error}
        </p>
      )}
    </div>
  );
}

function ChannelRow(props: {
  channel: AudioChannel;
  label: string;
  kind: DeviceInfo["kind"];
  status: ChannelStatus | undefined;
  devices: DeviceInfo[];
  audio: AudioState;
}) {
  const { channel, label, kind, status, devices, audio } = props;
  // Remember what the user picked; the native status only reports the active device.
  const [value, setValue] = useState("default");
  const options = devices.filter((d) => d.kind === kind);
  const onChange = (v: string) => {
    setValue(v);
    const selection: DeviceSelection =
      v === "default" ? { kind: "default" } : { kind: "specific", id: v };
    audio.setDevice(channel, selection);
  };
  return (
    <fieldset className="space-y-1 rounded border border-white/10 p-2">
      <legend className="px-1 font-medium text-white/80">{label}</legend>
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          checked={status?.enabled ?? false}
          onChange={(e) => audio.setChannelEnabled(channel, e.target.checked)}
        />
        Activar {label}
      </label>
      <select
        aria-label={`Dispositivo de ${label}`}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="w-full rounded bg-neutral-800 px-1 py-0.5"
      >
        <option value="default">Predeterminado del sistema</option>
        {options.map((d) => (
          <option key={d.id} value={d.id}>
            {d.name}
          </option>
        ))}
      </select>
      {status && (
        <p className="text-white/60">
          {status.device && (
            <>
              {status.device.name}
              {status.fallback && " (respaldo)"} ·{" "}
            </>
          )}
          {channelStateText(status.state)}
        </p>
      )}
    </fieldset>
  );
}

export function AudioPanel({ audio }: { audio: AudioState }) {
  const { loadDevices } = audio;
  useEffect(loadDevices, [loadDevices]);
  return (
    <div className="space-y-2">
      {CHANNELS.map((c) => (
        <ChannelRow
          key={c.channel}
          {...c}
          status={audio.status?.[c.channel]}
          devices={audio.devices}
          audio={audio}
        />
      ))}
    </div>
  );
}
