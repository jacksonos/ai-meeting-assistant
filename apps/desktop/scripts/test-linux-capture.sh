#!/usr/bin/env bash
# Checks that the GNOME extension keeps the overlay out of full-screen shares (ADR-023).
#
# Runs the app and the extension in a private, headless GNOME session, records
# the whole monitor through Mutter (GPU and memory buffers) and compares the
# frames with an empty desktop. The user's session and settings are not touched.
#
# Usage: test-linux-capture.sh [app binary] [folder for the frames]
# Needs: gnome-shell, pipewire, wireplumber, gstreamer1.0-pipewire, python3-gi,
# python3-pil and a GPU (without one, the GPU cases fail).
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
app=$(realpath "${1:-$here/../../../target/release/copilot-desktop}")
work=$(mktemp -d)
out=$(realpath -m "${2:-$work/frames}")
trap 'rm -rf "$work" 2>/dev/null || true' EXIT
uuid=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["uuid"])' \
  "$here/../src-tauri/gnome-extension/metadata.json")

export HOME=$work/home XDG_RUNTIME_DIR=$work/run XDG_CONFIG_HOME=$work/config
export XDG_DATA_HOME=$work/data XDG_STATE_HOME=$work/state XDG_CACHE_HOME=$work/cache
export XDG_CURRENT_DESKTOP=ubuntu:GNOME XDG_SESSION_TYPE=wayland
unset DISPLAY WAYLAND_DISPLAY XAUTHORITY DBUS_SESSION_BUS_ADDRESS PULSE_SERVER
extensions=$XDG_DATA_HOME/gnome-shell/extensions
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$extensions" "$XDG_STATE_HOME" "$XDG_CACHE_HOME" "$out"
mkdir -m 700 "$XDG_RUNTIME_DIR"
cp -r "$here/../src-tauri/gnome-extension" "$extensions/$uuid"

export APP=$app OUT=$out EXTENSION=$uuid HERE=$here
timeout 100 dbus-run-session -- bash -c '
  gsettings set org.gnome.shell welcome-dialog-last-shown-version 99
  gsettings set org.gnome.shell enabled-extensions "[\"$EXTENSION\"]"
  pipewire >/dev/null 2>&1 & pids=$!
  sleep 0.5
  wireplumber >/dev/null 2>&1 & pids="$pids $!"
  gnome-shell --headless --virtual-monitor 1280x800 --wayland-display wl-test \
    >"$OUT/shell.log" 2>&1 & pids="$pids $!"
  status=0
  python3 "$HERE/test_linux_capture.py" || status=$?
  kill $pids
  exit $status
' 2>"$out/session.log"
