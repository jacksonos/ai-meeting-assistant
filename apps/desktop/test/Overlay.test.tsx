import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { OverlayBridge } from "../src/overlay/bridge";
import { Overlay } from "../src/overlay/Overlay";
import type {
  AppSettings,
  AudioLevels,
  AudioStatus,
  ChannelStatus,
  CopilotEvent,
  DeviceInfo,
  HistorySessionSummary,
  HotkeyAction,
  ModelsResponse,
  OverlayMode,
  OverlayStatus,
  SuggestionPreferences,
  TranscriptSegment,
  TranscriptionConfigUpdate,
  TranscriptionStatus,
  UpdateStatus,
} from "../src/overlay/types";

function status(overrides: Partial<OverlayStatus> = {}): OverlayStatus {
  return {
    mode: "compact",
    capture: { supported: true, setup: "builtIn", requested: true, active: true, error: null },
    hotkeyFailures: [],
    hotkeySupport: "native",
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

function transcriptionStatus(overrides: Partial<TranscriptionStatus> = {}): TranscriptionStatus {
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
  let settings: AppSettings = {
    captureExcluded: true,
    communicationsMode: false,
    historyEnabled: false,
    language: "auto",
    vocabularyPrompt: "",
    suggestionStyle: "technical",
    suggestionDepth: "medium",
    modelProfile: "ultra_fast",
    gatewayUrl: "http://127.0.0.1:8080",
  };
  let history: HistorySessionSummary[] = [
    { id: "s-old", startedAt: 100, endedAt: 200, segmentCount: 4 },
  ];
  let emitAudio: (s: AudioStatus) => void = () => {};
  let emitLevels: (l: AudioLevels) => void = () => {};
  let emitStatus: (s: OverlayStatus) => void = () => {};
  const hotkeyHandlers: ((a: HotkeyAction) => void)[] = [];
  let emitSegment: (seg: TranscriptSegment) => void = () => {};
  let emitTranscriptionStatus: (s: TranscriptionStatus) => void = () => {};
  let emitSuggestionEvent: (ev: CopilotEvent) => void = () => {};
  const bridge = {
    appInfo: vi.fn(async () => ({
      name: "AI Meeting Copilot",
      version: "0.1.0",
      platform: "windows",
    })),
    getStatus: vi.fn(async () => current),
    setMode: vi.fn(async (mode: OverlayMode) => (current = { ...current, mode })),
    setCaptureExclusion: vi.fn(async (excluded: boolean) => {
      current = {
        ...current,
        capture: { ...current.capture, requested: excluded, active: excluded },
      };
      return current;
    }),
    setCaptureExtension: vi.fn(async (installed: boolean) => {
      const setup = installed ? "loginRequired" : "available";
      current = { ...current, capture: { ...current.capture, setup } };
      return current;
    }),
    setDesktopShortcuts: vi.fn(async (enabled: boolean) => {
      current = { ...current, hotkeySupport: enabled ? "desktopReady" : "desktopPending" };
      return current;
    }),
    onStatus: vi.fn(async (h: (s: OverlayStatus) => void) => {
      emitStatus = h;
      return () => {};
    }),
    onHotkey: vi.fn(async (h: (a: HotkeyAction) => void) => {
      hotkeyHandlers.push(h);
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
    requestSuggestion: vi.fn(async () => {}),
    cancelSuggestion: vi.fn(async () => {}),
    setSuggestionPreferences: vi.fn(async (prefs: SuggestionPreferences) => prefs),
    onSuggestionEvent: vi.fn(async (h: (ev: CopilotEvent) => void) => {
      emitSuggestionEvent = h;
      return () => {};
    }),
    getAppSettings: vi.fn(async () => settings),
    setHistoryEnabled: vi.fn(async (enabled: boolean) => {
      settings = { ...settings, historyEnabled: enabled };
      return settings;
    }),
    listHistorySessions: vi.fn(async () => history),
    deleteHistorySession: vi.fn(async (id: string) => {
      history = history.filter((h) => h.id !== id);
      return true;
    }),
    clearHistory: vi.fn(async () => {
      history = [];
    }),
    listModels: vi.fn(async (): Promise<ModelsResponse> => ({
      models: [
        {
          id: "openai:gpt-4o-mini",
          provider: "openai",
          model: "gpt-4o-mini",
          profile: "ultra_fast",
          available: true,
        },
      ],
    })),
    checkForUpdates: vi.fn(async (): Promise<UpdateStatus> => ({
      currentVersion: "0.1.0",
      latestVersion: "0.2.0",
      updateAvailable: true,
      releaseUrl: "https://github.com/jacksonos/ai-meeting-assistant/releases",
      notes: null,
    })),
  } satisfies OverlayBridge;
  return {
    bridge,
    pushAudio: (s: AudioStatus) => act(() => emitAudio((audio = s))),
    pushLevels: (l: AudioLevels) => act(() => emitLevels(l)),
    pushStatus: (s: OverlayStatus) => act(() => emitStatus(s)),
    pressHotkey: (a: HotkeyAction) => act(() => hotkeyHandlers.forEach((h) => h(a))),
    pushSegment: (seg: TranscriptSegment) => act(() => emitSegment(seg)),
    pushTranscriptionStatus: (s: TranscriptionStatus) =>
      act(() => emitTranscriptionStatus((transcription = s))),
    pushSuggestionEvent: (ev: CopilotEvent) => act(() => emitSuggestionEvent(ev)),
  };
}

async function renderOverlay(initial = status()) {
  const fake = fakeBridge(initial);
  render(<Overlay bridge={fake.bridge} />);
  await screen.findByText("Sin sugerencias todavía");
  // Flush passive effects (e.g., expanded-mode Escape keydown listener).
  await act(async () => {});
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
        capture: {
          supported: true,
          setup: "builtIn",
          requested: true,
          active: false,
          error: "SetWindowDisplayAffinity failed",
        },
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

  it("says the overlay is visible where capture exclusion does not exist", async () => {
    await renderOverlay(
      status({
        mode: "expanded",
        capture: {
          supported: false,
          setup: "unavailable",
          requested: true,
          active: false,
          error: null,
        },
      }),
    );
    expect(screen.getByText("Visible en capturas")).toBeTruthy();
    expect(screen.getByText(/los demás verán el overlay/)).toBeTruthy();
    const box = screen.getByLabelText<HTMLInputElement>(
      "Ocultar el overlay en capturas de pantalla",
    );
    expect(box.disabled).toBe(true);
    expect(box.checked).toBe(false);
    expect(screen.queryByRole("button", { name: /extensión de GNOME/ })).toBeNull();
  });

  it("installs the GNOME extension on request and never claims to be hidden before login", async () => {
    const { bridge } = await renderOverlay(
      status({
        mode: "expanded",
        capture: {
          supported: false,
          setup: "available",
          requested: true,
          active: false,
          error: null,
        },
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Instalar extensión de GNOME" }));
    expect(bridge.setCaptureExtension).toHaveBeenCalledWith(true);
    await screen.findByText(/Cierra la sesión de Ubuntu/);
    expect(screen.getByText("Visible en capturas")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Quitar extensión de GNOME" }));
    expect(bridge.setCaptureExtension).toHaveBeenLastCalledWith(false);
  });

  it("sets up and removes the desktop shortcuts on request", async () => {
    const { bridge } = await renderOverlay(
      status({ mode: "expanded", hotkeySupport: "desktopPending" }),
    );
    expect(bridge.setDesktopShortcuts).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Configurar atajos en GNOME" }));
    expect(bridge.setDesktopShortcuts).toHaveBeenLastCalledWith(true);
    fireEvent.click(await screen.findByRole("button", { name: "Quitar atajos de GNOME" }));
    expect(bridge.setDesktopShortcuts).toHaveBeenLastCalledWith(false);
    await screen.findByRole("button", { name: "Configurar atajos en GNOME" });
  });

  it("shows why the desktop shortcuts could not be set up", async () => {
    const { bridge } = await renderOverlay(
      status({ mode: "expanded", hotkeySupport: "desktopPending" }),
    );
    bridge.setDesktopShortcuts.mockRejectedValueOnce("gsettings falló");
    fireEvent.click(screen.getByRole("button", { name: "Configurar atajos en GNOME" }));
    await screen.findByText("gsettings falló");
  });

  it("explains how to bind the shortcuts by hand on other desktops", async () => {
    await renderOverlay(status({ mode: "expanded", hotkeySupport: "manual" }));
    expect(screen.getByText("--action=toggle-visibility")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /GNOME/ })).toBeNull();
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
    const { bridge, pressHotkey } = await renderOverlay();
    pressHotkey("togglePause");
    expect(screen.queryByText("En pausa")).toBeNull();
    pressHotkey("requestSuggestion");
    expect(bridge.requestSuggestion).toHaveBeenCalledTimes(1);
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

  it("hides the Windows voice processing option on other systems", async () => {
    const fake = fakeBridge(status({ mode: "expanded" }));
    fake.bridge.appInfo.mockResolvedValue({ name: "x", version: "0.1.0", platform: "linux" });
    render(<Overlay bridge={fake.bridge as OverlayBridge} />);
    await screen.findByText("x v0.1.0");
    expect(screen.queryByLabelText(/Procesamiento de voz de Windows/)).toBeNull();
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

describe("Overlay suggestions", () => {
  it("streams 3 alternatives and allows switching between them", async () => {
    const { pushSuggestionEvent } = await renderOverlay(status({ mode: "expanded" }));

    pushSuggestionEvent({
      type: "question.detected",
      payload: {
        id: "q1",
        sessionId: "s1",
        text: "¿Cómo escalamos?",
        source: "system",
        timestamp: 100,
      },
    });
    expect(screen.getByText("¿Cómo escalamos?")).toBeTruthy();

    pushSuggestionEvent({
      type: "suggestion.started",
      payload: {
        id: "sug1",
        sessionId: "s1",
        questionId: "q1",
        style: "technical",
        depth: "medium",
        modelId: "openai:gpt-4o",
        status: "streaming",
        alternatives: [],
        timestamp: 101,
      },
    });

    pushSuggestionEvent({
      type: "suggestion.completed",
      payload: {
        id: "sug1",
        sessionId: "s1",
        questionId: "q1",
        style: "technical",
        depth: "medium",
        modelId: "openai:gpt-4o",
        status: "completed",
        alternatives: [
          { rank: 1, label: "Opción 1", text: "Primera respuesta" },
          { rank: 2, label: "Opción 2", text: "Segunda respuesta" },
          { rank: 3, label: "Opción 3", text: "Tercera respuesta" },
        ],
        timestamp: 150,
      },
    });

    expect(screen.getAllByText("Primera respuesta").length).toBeGreaterThanOrEqual(2);
    fireEvent.click(screen.getByRole("button", { name: "2" }));
    expect(screen.getAllByText("Segunda respuesta").length).toBeGreaterThanOrEqual(2);
  });

  it("cancels an active streaming suggestion", async () => {
    const { bridge, pushSuggestionEvent } = await renderOverlay();
    pushSuggestionEvent({
      type: "suggestion.started",
      payload: {
        id: "sug-c",
        sessionId: "s1",
        questionId: "q1",
        style: "brief",
        depth: "short",
        modelId: "fake",
        status: "streaming",
        alternatives: [],
        timestamp: 1,
      },
    });

    fireEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(bridge.cancelSuggestion).toHaveBeenCalledTimes(1);

    pushSuggestionEvent({
      type: "suggestion.cancelled",
      payload: { id: "sug-c", sessionId: "s1", questionId: "q1" },
    });
    expect(screen.getByText("Sugerencia cancelada")).toBeTruthy();
  });

  it("updates style, depth and model profile preferences", async () => {
    const { bridge } = await renderOverlay(status({ mode: "expanded" }));
    fireEvent.change(screen.getByLabelText("Personalidad de respuesta"), {
      target: { value: "executive" },
    });
    expect(bridge.setSuggestionPreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ style: "executive" }),
    );

    fireEvent.change(screen.getByLabelText("Profundidad de respuesta"), {
      target: { value: "deep" },
    });
    expect(bridge.setSuggestionPreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ style: "executive", depth: "deep" }),
    );

    fireEvent.change(screen.getByLabelText("Perfil de modelo"), {
      target: { value: "balanced" },
    });
    expect(bridge.setSuggestionPreferences).toHaveBeenLastCalledWith(
      expect.objectContaining({ style: "executive", depth: "deep", modelProfile: "balanced" }),
    );
  });
});

describe("Overlay release settings", () => {
  it("keeps history off by default, toggles it, clears history, lists models and checks updates", async () => {
    const { bridge } = await renderOverlay(status({ mode: "expanded" }));
    const box = screen.getByLabelText(/Guardar historial localmente/) as HTMLInputElement;
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    expect(bridge.setHistoryEnabled).toHaveBeenCalledWith(true);

    await screen.findByText("Sesiones guardadas: 1");
    fireEvent.click(screen.getByRole("button", { name: "Borrar historial" }));
    expect(bridge.clearHistory).toHaveBeenCalledTimes(1);
    await screen.findByText("Sesiones guardadas: 0");

    await screen.findByText("openai:gpt-4o-mini");

    fireEvent.click(screen.getByRole("button", { name: "Buscar actualizaciones" }));
    await screen.findByText(/Nueva versión disponible: v0.2.0/);
  });
});
