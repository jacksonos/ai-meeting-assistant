// Keeps the windows of AI Meeting Copilot out of screen shares (ADR-023).
//
// Two parts, both needed:
//  1. An effect on each window that only paints it on the real screen.
//  2. Mutter's "force linear blending" debug switch, on while the app runs.
//     Without it, a full-screen share copies the finished screen, window
//     included; with it, Mutter paints the scene again for the share.
//     Changing it rebuilds the monitors, so it is not done on every share.
//
// Neither is a stable API. Before adding a GNOME version to metadata.json, run
// apps/desktop/scripts/test-linux-capture.sh on it.

import Clutter from "gi://Clutter";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import GObject from "gi://GObject";
import Meta from "gi://Meta";

import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";

const PATH = "/io/github/AiMeetingCopilot/CaptureExclusion";
const IFACE = "io.github.AiMeetingCopilot.CaptureExclusion1";
const XML = `<node><interface name="${IFACE}">
  <method name="Exclude"/>
  <method name="Release"/>
  <signal name="Enabled"/>
  <signal name="Disabled"/>
</interface></node>`;
const CLOSE_ANIMATION_MS = 2000;
const EFFECT = "ai-meeting-copilot-capture-exclusion";

// GNOME disables and enables extensions again when another one changes. This
// state outlives that, so a share in progress does not show the window.
const clients = new Map(); // D-Bus name -> {pid, watch}
let active = null;

const ScreenOnlyEffect = GObject.registerClass(
  class AiMeetingCopilotScreenOnlyEffect extends Clutter.Effect {
    vfunc_paint(node, paintContext, flags) {
      const target = paintContext.get_framebuffer();
      // Anything that is not a monitor is a share, a recording or a screenshot.
      if (global.stage.peek_stage_views().some((v) => v.get_framebuffer() === target))
        super.vfunc_paint(node, paintContext, flags);
    }
  },
);

function debugControl() {
  return global.context.get_debug_control();
}

export default class CaptureExclusionExtension extends Extension {
  enable() {
    active = this;
    this._groups = [global.window_group, global.top_window_group].map((group) => [
      group,
      group.connect("child-added", (_g, actor) => this._syncActor(actor)),
    ]);
    this._dbus = Gio.DBusExportedObject.wrapJSObject(XML, this);
    this._dbus.export(Gio.DBus.session, PATH);
    this.sync();
    this._dbus.emit_signal("Enabled", null);
  }

  // Also runs in unlock-dialog: a share can go on while the screen is locked.
  disable() {
    active = null;
    this._dbus.emit_signal("Disabled", null);
    this._dbus.flush();
    this._dbus.unexport();
    this._dbus = null;
    for (const [group, id] of this._groups) group.disconnect(id);
    this._groups = null;
    for (const actor of global.get_window_actors()) actor.remove_effect_by_name(EFFECT);
    this._setRepaintShares(false);
  }

  /** Applies the current clients to the windows and to Mutter. */
  sync() {
    this._setRepaintShares(clients.size > 0);
    for (const actor of global.get_window_actors()) this._syncActor(actor);
  }

  _syncActor(actor) {
    const pid = actor.meta_window?.get_pid();
    const excluded = [...clients.values()].some((c) => c.pid === pid);
    if (excluded && !actor.get_effect(EFFECT))
      actor.add_effect_with_name(EFFECT, new ScreenOnlyEffect());
    else if (!excluded) actor.remove_effect_by_name(EFFECT);
  }

  _setRepaintShares(on) {
    const control = debugControl();
    // Leave the switch alone if somebody else had turned it on.
    if (on === Boolean(this._repainting) || (on && control.force_linear_blending)) return;
    this._repainting = on;

    // Mutter rebuilds its monitors here from the saved layout, which would undo
    // a temporary one (Super+P).
    const monitors = global.backend.get_monitor_manager();
    const layout = monitors.get_switch_config();
    control.force_linear_blending = on;
    if (layout !== Meta.MonitorSwitchConfigType.UNKNOWN && layout !== monitors.get_switch_config())
      monitors.switch_config(layout);
  }

  /** D-Bus: hides the windows of the calling process, until it quits. */
  async ExcludeAsync(_params, invocation) {
    try {
      if (typeof debugControl().force_linear_blending !== "boolean")
        throw new Error("this GNOME version cannot repaint screen shares");
      const sender = invocation.get_sender();
      const pid = await callerPid(sender);
      if (!active) throw new Error("the extension was turned off");
      if (!clients.has(sender)) {
        const watch = Gio.bus_watch_name_on_connection(
          Gio.DBus.session,
          sender,
          Gio.BusNameWatcherFlags.NONE,
          null,
          () => releaseLater(sender),
        );
        clients.set(sender, { pid, watch });
      }
      active?.sync();
      invocation.return_value(null);
    } catch (e) {
      invocation.return_dbus_error(`${IFACE}.Failed`, e.message);
    }
  }

  ReleaseAsync(_params, invocation) {
    release(invocation.get_sender());
    invocation.return_value(null);
  }
}

// The window of a process that quits is still on stage while it fades out.
function releaseLater(sender) {
  GLib.timeout_add(GLib.PRIORITY_DEFAULT, CLOSE_ANIMATION_MS, () => {
    release(sender);
    return GLib.SOURCE_REMOVE;
  });
}

function release(sender) {
  const client = clients.get(sender);
  if (!client) return;
  clients.delete(sender);
  Gio.bus_unwatch_name(client.watch);
  active?.sync();
}

function callerPid(sender) {
  return new Promise((resolve, reject) => {
    Gio.DBus.session.call(
      "org.freedesktop.DBus",
      "/org/freedesktop/DBus",
      "org.freedesktop.DBus",
      "GetConnectionUnixProcessID",
      new GLib.Variant("(s)", [sender]),
      new GLib.VariantType("(u)"),
      Gio.DBusCallFlags.NONE,
      -1,
      null,
      (bus, result) => {
        try {
          resolve(bus.call_finish(result).recursiveUnpack()[0]);
        } catch (e) {
          reject(e);
        }
      },
    );
  });
}
