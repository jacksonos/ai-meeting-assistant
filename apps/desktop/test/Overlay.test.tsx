import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { OverlayBridge } from "../src/overlay/bridge";
import { Overlay } from "../src/overlay/Overlay";
import type { HotkeyAction, OverlayMode, OverlayStatus } from "../src/overlay/types";

function status(overrides: Partial<OverlayStatus> = {}): OverlayStatus {
  return {
    mode: "compact",
    capture: { requested: true, active: true, error: null },
    hotkeyFailures: [],
    ...overrides,
  };
}

function fakeBridge(initial: OverlayStatus) {
  let current = initial;
  let emitStatus: (s: OverlayStatus) => void = () => {};
  let emitHotkey: (a: HotkeyAction) => void = () => {};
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
  } satisfies OverlayBridge;
  return {
    bridge,
    pushStatus: (s: OverlayStatus) => act(() => emitStatus(s)),
    pressHotkey: (a: HotkeyAction) => act(() => emitHotkey(a)),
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

  it("reacts to pause and request-suggestion hotkeys", async () => {
    const { pressHotkey } = await renderOverlay();
    pressHotkey("togglePause");
    expect(screen.getByText("Audio en pausa")).toBeTruthy();
    pressHotkey("requestSuggestion");
    expect(screen.getByText(/Respuesta solicitada/)).toBeTruthy();
    pressHotkey("togglePause");
    expect(screen.queryByText("Audio en pausa")).toBeNull();
  });
});
