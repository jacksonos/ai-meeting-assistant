import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { OverlayBridge } from "../src/overlay/bridge";
import { Overlay } from "../src/overlay/Overlay";
import type {
  AudioLevels,
  AudioStatus,
  ChannelStatus,
  DeviceInfo,
  HotkeyAction,
  OverlayMode,
  OverlayStatus,
  TranscriptSegment,
  TranscriptionConfigUpdate,
  TranscriptionStatus,
} from "../src/overlay/types";

function status(overrides: Partial<OverlayStatus> = {}): OverlayStatus {
  return {
    mode: "compact",
    capture: { requested: true, active: true, error: null },
    hotkeyFailures: [],
    ...overrides,
  };
}

function channel(overrides: Partial<ChannelStatus> = {}): ChannelStatus {
  return {
    enabled: true,
    state: { kind: "idle" },
    device: null,
    fallback: false,
    ...overrides,
  };
}

function audioStatus(overrides: Partial<AudioStatus> = {}): AudioStatus {
  return {
    listening: "idle",
    system: channel(),
    microphone: channel(),
    echoSuspected: false,
    ...overrides,
  };
}

function levels(sysDb: number, micDb: number, overrides: Partial<AudioLevels> = {}): AudioLevels {
  const m = (rmsDb: number, speech = false) => ({ rmsDb, peak: 0, speech, drops: 0 });
  return { system: m(sysDb), microphone: m(micDb), echoSuspected: false, ...overrides };
}

const DEVICES: DeviceInfo[] = [
  { id: "r1", name: "Altavoces", kind: "render", isDefault: true },
  { id: "c1", name: "Micro USB", kind: "capture", isDefault: true },
];

function transcriptionStatus(
  overrides: Partial<TranscriptionStatus> = {},
): TranscriptionStatus {
  return {
    sessionId: null,
    language: "auto",
    vocabularyPrompt: "",
    system: { kind: "idle" },
    microphone: { kind: "idle" },
    ...overrides,
  };
}

function fakeBridge(initial: OverlayStatus) {
  let current = initial;
  let audio = audioStatus();
  let transcription = transcriptionStatus();
  let emitAudio: (s: AudioStatus) => void = () => {};
  let emitLevels: (l: AudioLevels) => void = () => {};
  let emitStatus: (s: OverlayStatus) => void = () => {};
  let emitHotkey: (a: HotkeyAction) => void = () => {};
  let emitSegment: (seg: TranscriptSegment) => void = () => {};
  let emitTranscriptionStatus: (s: TranscriptionStatus) => void = () => {};
  const bridge = {
    appInfo: vi.fn(async () => ({ name: "AI Meeting Copilot", version: "0.1.0" })),
    getStatus: vi.fn(async () => current),
    setMode: vi.fn(async (mode: OverlayMode) => (current = { ...current, mode })),
    setCaptureExclusion: vi.fn(async (excluded: boolean) => {
      current = { ...current, capture: { requested: excluded, active: excluded, error: null } };
      return current;
    }),
    onStatus: vi.fn(async (h: (s: OverlayStatus) => void) => {
      emitStatus = h;
      return () => {};
    }),
    onHotkey: vi.fn(async (h: (a: HotkeyAction) => void) => {
      emitHotkey = h;
      return () => {};
    }),
    getAudioStatus: vi.fn(async () => audio),
    listAudioDevices: vi.fn(async () => DEVICES),
    startListening: vi.fn(async () => audio),
    stopListening: vi.fn(async () => audio),
    setAudioPaused: vi.fn(async () => audio),
    setChannelEnabled: vi.fn(async () => audio),
    setAudioDevice: vi.fn(async () => audio),
    setCommunicationsMode: vi.fn(async () => audio),
    onAudioStatus: vi.fn(async (h: (s: AudioStatus) => void) => {
      emitAudio = h;
      return () => {};
    }),
    onAudioLevels: vi.fn(async (h: (l: AudioLevels) => void) => {
      emitLevels = h;
      return () => {};
    }),
    getTranscriptionStatus: vi.fn(async () => transcription),
    setTranscriptionConfig: vi.fn(async (cfg: TranscriptionConfigUpdate) => {
      transcription = {
        ...transcription,
        language: cfg.language,
        vocabularyPrompt: cfg.vocabularyPrompt,
      };
      return transcription;
    }),
    onTranscriptionSegment: vi.fn(async (h: (seg: TranscriptSegment) => void) => {
      emitSegment = h;
      return () => {};
    }),
    onTranscriptionStatus: vi.fn(async (h: (s: TranscriptionStatus) => void) => {
      emitTranscriptionStatus = h;
      return () => {};
    }),
  } satisfies OverlayBridge;
  return {
    bridge,
    pushAudio: (s: AudioStatus) => act(() => emitAudio((audio = s))),
    pushLevels: (l: AudioLevels) => act(() => emitLevels(l)),
    pushStatus: (s: OverlayStatus) => act(() => emitStatus(s)),
    pressHotkey: (a: HotkeyAction) => act(() => emitHotkey(a)),
    pushSegment: (seg: TranscriptSegment) => act(() => emitSegment(seg)),
    pushTranscriptionStatus: (s: TranscriptionStatus) =>
      act(() => emitTranscriptionStatus((transcription = s))),
  };
}

async function renderOverlay(initial = status()) {
  const fake = fakeBridge(initial);
  render(<Overlay bridge={fake.bridge} />);
  await screen.findByText("Sin sugerencias todavía");
  return fake;
}

afterEach(cleanup);

describe("Overlay", () => {
  it("shows the compact view with the capture-exclusion badge", async () => {
    await renderOverlay();
    expect(screen.getByText("Oculto en capturas")).toBeTruthy();
    expect(screen.queryByText("Transcripción")).toBeNull();
  });

  it("expands and collapses through the native side", async () => {
    const { bridge } = await renderOverlay();
    fireEvent.click(screen.getByRole("button", { name: "Expandir" }));
    await screen.findByText("Transcripción");
    expect(bridge.setMode).toHaveBeenLastCalledWith("expanded");

    fireEvent.click(screen.getByRole("button", { name: "Contraer" }));
    expect(bridge.setMode).toHaveBeenLastCalledWith("compact");
  });

  it("Esc collapses the expanded view", async () => {
    const { bridge } = await renderOverlay(status({ mode: "expanded" }));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(bridge.setMode).toHaveBeenLastCalledWith("compact");
  });

  it("Esc does nothing in compact mode", async () => {
    const { bridge } = await renderOverlay();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(bridge.setMode).not.toHaveBeenCalled();
  });

  it("hides through the native side", async () => {
    const { bridge } = await renderOverlay();
    fireEvent.click(screen.getByRole("button", { name: "Ocultar" }));
    expect(bridge.setMode).toHaveBeenLastCalledWith("hidden");
  });

  it("follows status pushed by the native side (e.g. hotkeys)", async () => {
    const { pushStatus } = await renderOverlay();
    pushStatus(status({ mode: "expanded" }));
    expect(screen.getByText("Transcripción")).toBeTruthy();
  });

  it("warns when capture exclusion could not be applied", async () => {
    await renderOverlay(
      status({
        capture: { requested: true, active: false, error: "SetWindowDisplayAffinity failed" },
      }),
    );
    expect(screen.getByText("Exclusión no aplicada")).toBeTruthy();
  });

  it("toggles capture exclusion from the privacy settings", async () => {
    const { bridge } = await renderOverlay(status({ mode: "expanded" }));
    fireEvent.click(screen.getByLabelText("Ocultar el overlay en capturas de pantalla"));
    expect(bridge.setCaptureExclusion).toHaveBeenCalledWith(false);
    await screen.findByText("Visible en capturas");
  });

  it("reports hotkeys that could not be registered", async () => {
    await renderOverlay(
      status({
        hotkeyFailures: [{ accelerator: "Ctrl+Alt+P", action: "togglePause", reason: "in use" }],
      }),
    );
    expect(screen.getByRole("alert").textContent).toContain("Ctrl+Alt+P");
  });

  it("handles request-suggestion hotkey but never pause state", async () => {
    const { pressHotkey } = await renderOverlay();
    pressHotkey("togglePause");
    expect(screen.queryByText("En pausa")).toBeNull();
    pressHotkey("requestSuggestion");
    expect(screen.getByText(/Respuesta solicitada/)).toBeTruthy();
  });
});

describe("Overlay audio", () => {
  it("Escuchar starts listening and Detener stops", async () => {
    const { bridge, pushAudio } = await renderOverlay();
    fireEvent.click(await screen.findByRole("button", { name: "Escuchar" }));
    expect(bridge.startListening).toHaveBeenCalledTimes(1);
    pushAudio(audioStatus({ listening: "listening" }));
    expect(screen.queryByRole("button", { name: "Escuchar" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Detener" }));
    expect(bridge.stopListening).toHaveBeenCalledTimes(1);
  });

  it("shows pause only from native status and resumes through the bridge", async () => {
    const { bridge, pushAudio, pressHotkey } = await renderOverlay();
    pushAudio(audioStatus({ listening: "listening" }));
    pressHotkey("togglePause");
    expect(screen.queryByText("En pausa")).toBeNull();
    pushAudio(audioStatus({ listening: "paused" }));
    expect(screen.getByText("En pausa")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Reanudar" }));
    expect(bridge.setAudioPaused).toHaveBeenCalledWith(false);
  });

  it("updates the level meters", async () => {
    const { pushAudio, pushLevels } = await renderOverlay();
    pushAudio(audioStatus({ listening: "listening" }));
    pushLevels(levels(-30, 0));
    expect(screen.getByRole("meter", { name: "Nivel Sistema" }).getAttribute("aria-valuenow")).toBe(
      "50",
    );
    expect(
      screen.getByRole("meter", { name: "Nivel Micrófono" }).getAttribute("aria-valuenow"),
    ).toBe("100");
    pushLevels(levels(-100, -60));
    expect(screen.getByRole("meter", { name: "Nivel Sistema" }).getAttribute("aria-valuenow")).toBe(
      "0",
    );
  });

  it("shows the echo badge when echo is suspected", async () => {
    const { pushAudio } = await renderOverlay();
    expect(screen.queryByText("Posible eco: usa auriculares")).toBeNull();
    pushAudio(audioStatus({ listening: "listening", echoSuspected: true }));
    expect(screen.getByText("Posible eco: usa auriculares")).toBeTruthy();
  });

  it("sends the right DeviceSelection from the device selects", async () => {
    const { bridge } = await renderOverlay(status({ mode: "expanded" }));
    await screen.findByRole("option", { name: "Altavoces" });
    const sys = screen.getByLabelText("Dispositivo de Sistema");
    expect(screen.queryByRole("option", { name: "Micro USB", hidden: false })).toBeTruthy();
    fireEvent.change(sys, { target: { value: "r1" } });
    expect(bridge.setAudioDevice).toHaveBeenLastCalledWith("system", {
      kind: "specific",
      id: "r1",
    });
    fireEvent.change(sys, { target: { value: "default" } });
    expect(bridge.setAudioDevice).toHaveBeenLastCalledWith("system", { kind: "default" });
    fireEvent.change(screen.getByLabelText("Dispositivo de Micrófono"), {
      target: { value: "c1" },
    });
    expect(bridge.setAudioDevice).toHaveBeenLastCalledWith("microphone", {
      kind: "specific",
      id: "c1",
    });
  });

  it("filters devices by kind", async () => {
    await renderOverlay(status({ mode: "expanded" }));
    await screen.findByRole("option", { name: "Altavoces" });
    const sys = screen.getByLabelText("Dispositivo de Sistema");
    expect(sys.textContent).not.toContain("Micro USB");
  });

  it("toggles a channel", async () => {
    const { bridge } = await renderOverlay(status({ mode: "expanded" }));
    fireEvent.click(await screen.findByLabelText("Activar Micrófono"));
    expect(bridge.setChannelEnabled).toHaveBeenCalledWith("microphone", false);
  });

  it("renders channel state texts and fallback", async () => {
    const { pushAudio } = await renderOverlay(status({ mode: "expanded" }));
    const device = { ...DEVICES[0]!, name: "Altavoces" };
    pushAudio(
      audioStatus({
        listening: "listening",
        system: channel({ state: { kind: "capturing" }, device, fallback: true }),
        microphone: channel({ state: { kind: "reconnecting", attempt: 2 } }),
      }),
    );
    expect(screen.getByText(/Altavoces \(respaldo\)/)).toBeTruthy();
    expect(screen.getByText(/Capturando/)).toBeTruthy();
    expect(screen.getByText("Reconectando (intento 2)")).toBeTruthy();
    pushAudio(
      audioStatus({
        system: channel({ enabled: false, state: { kind: "disabled" } }),
        microphone: channel({ state: { kind: "error", message: "sin permiso" } }),
      }),
    );
    expect(screen.getByText("Desactivado")).toBeTruthy();
    expect(screen.getByText("Error: sin permiso")).toBeTruthy();
  });

  it("toggles communications mode (off by default)", async () => {
    const { bridge } = await renderOverlay(status({ mode: "expanded" }));
    const box = screen.getByLabelText(/Procesamiento de voz de Windows/) as HTMLInputElement;
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    expect(bridge.setCommunicationsMode).toHaveBeenCalledWith(true);
  });

  it("shows command errors non-intrusively", async () => {
    const { bridge } = await renderOverlay();
    bridge.startListening.mockRejectedValueOnce("Sin dispositivo");
    fireEvent.click(await screen.findByRole("button", { name: "Escuchar" }));
    await screen.findByText(/Sin dispositivo/);
  });
});

describe("Overlay transcription", () => {
  it("updates partial segments in place by id when final arrives", async () => {
    const { pushSegment } = await renderOverlay(status({ mode: "expanded" }));
    pushSegment({
      id: "system:item_1",
      sessionId: "sess-1",
      source: "system",
      text: "Hola",
      timestamp: 1000,
      status: "partial",
      language: "es",
    });
    expect(screen.getByText("Hola")).toBeTruthy();

    pushSegment({
      id: "system:item_1",
      sessionId: "sess-1",
      source: "system",
      text: "Hola equipo, ¿qué tal?",
      timestamp: 1000,
      status: "final",
      language: "es",
    });
    expect(screen.queryByText("Hola")).toBeNull();
    expect(screen.getByText("Hola equipo, ¿qué tal?")).toBeTruthy();
  });

  it("renders both system and microphone sources and clears transcript", async () => {
    const { pushSegment } = await renderOverlay(status({ mode: "expanded" }));
    pushSegment({
      id: "system:1",
      sessionId: "s1",
      source: "system",
      text: "Remote question",
      timestamp: 1,
      status: "final",
      language: "en",
    });
    pushSegment({
      id: "microphone:1",
      sessionId: "s1",
      source: "microphone",
      text: "Local reply",
      timestamp: 2,
      status: "final",
      language: "en",
    });
    expect(screen.getByText("Remote question")).toBeTruthy();
    expect(screen.getByText("Local reply")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Limpiar" }));
    expect(screen.getByText("Sin transcripción todavía.")).toBeTruthy();
  });

  it("updates language and technical vocabulary through the bridge", async () => {
    const { bridge } = await renderOverlay(status({ mode: "expanded" }));
    fireEvent.change(screen.getByLabelText("Idioma de transcripción"), {
      target: { value: "es" },
    });
    expect(bridge.setTranscriptionConfig).toHaveBeenLastCalledWith({
      language: "es",
      vocabularyPrompt: "",
    });

    fireEvent.change(screen.getByLabelText("Vocabulario técnico"), {
      target: { value: "Fastify, WASAPI" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Aplicar" }));
    expect(bridge.setTranscriptionConfig).toHaveBeenLastCalledWith({
      language: "es",
      vocabularyPrompt: "Fastify, WASAPI",
    });
  });

  it("renders channel transcription statuses including reconnecting and error", async () => {
    const { pushTranscriptionStatus } = await renderOverlay(status({ mode: "expanded" }));
    pushTranscriptionStatus(
      transcriptionStatus({
        sessionId: "s1",
        system: { kind: "reconnecting", attempt: 2 },
        microphone: { kind: "error", message: "sin token" },
      }),
    );
    expect(screen.getByText("Sistema: Reconectando (intento 2)")).toBeTruthy();
    expect(screen.getByText("Micrófono: Error: sin token")).toBeTruthy();
  });
});
