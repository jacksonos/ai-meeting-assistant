#!/usr/bin/env bash
# Runs the live tests of the Linux audio backend against a private audio server
# with virtual devices only. Never touches the user's server or microphone.
#
# Usage: test-linux-audio.sh [pipewire|pulseaudio]   (default: whichever exists)
set -euo pipefail

server=${1:-$(command -v pulseaudio >/dev/null && echo pulseaudio || echo pipewire)}
cd "$(dirname "$0")/../../.."

# Built outside the private session, so compilation errors show up first.
cargo test -p copilot-desktop --all-features --lib --no-run

work=$(mktemp -d)
pids=()
cleanup() {
  for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
  wait 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

export XDG_RUNTIME_DIR=$work/run XDG_CONFIG_HOME=$work/config XDG_STATE_HOME=$work/state
export PULSE_SERVER=unix:$work/run/pulse/native
unset PIPEWIRE_REMOTE PIPEWIRE_RUNTIME_DIR PULSE_RUNTIME_PATH
mkdir -p "$XDG_RUNTIME_DIR/pulse" "$XDG_CONFIG_HOME/wireplumber/wireplumber.conf.d" "$XDG_STATE_HOME"
chmod 700 "$XDG_RUNTIME_DIR"

case $server in
  pulseaudio)
    pulseaudio -n --daemonize=no --use-pid-file=no --exit-idle-time=-1 \
      -L "module-native-protocol-unix socket=$work/run/pulse/native" 2>"$work/server.log" &
    pids+=($!)
    ;;
  pipewire)
    # No hardware: only the virtual devices created by the tests.
    cat >"$XDG_CONFIG_HOME/wireplumber/wireplumber.conf.d/no-hardware.conf" <<'CONF'
wireplumber.profiles = {
  main = {
    monitor.alsa = disabled
    monitor.alsa-midi = disabled
    monitor.bluez = disabled
    monitor.bluez-midi = disabled
    monitor.v4l2 = disabled
    monitor.libcamera = disabled
  }
}
CONF
    export DBUS_SESSION_BUS_ADDRESS=unix:path=$work/run/bus
    dbus-daemon --session --nofork --address="$DBUS_SESSION_BUS_ADDRESS" 2>/dev/null &
    pids+=($!)
    for daemon in pipewire wireplumber pipewire-pulse; do
      "$daemon" 2>>"$work/server.log" &
      pids+=($!)
      sleep 0.5
    done
    ;;
  *)
    echo "unknown server: $server" >&2
    exit 2
    ;;
esac

for _ in $(seq 50); do
  pactl info >/dev/null 2>&1 && break
  sleep 0.1
done
pactl info | grep "Server Name" || { cat "$work/server.log" >&2; exit 1; }

COPILOT_TEST_PULSE_SERVER=$PULSE_SERVER timeout 90 \
  cargo test -p copilot-desktop --all-features --lib -- --ignored --nocapture --test-threads=1 pulse_backend::live
