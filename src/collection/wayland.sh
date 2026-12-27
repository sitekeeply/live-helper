# Loaded by include_str! and run by /bin/sh inside a transient systemd unit.
# No host display, desktop session or privileged D-Bus service is needed.
set -eu
export XDG_RUNTIME_DIR=/tmp/live-helper-runtime
mkdir -m 700 "$XDG_RUNTIME_DIR"
export WAYLAND_DISPLAY=wayland-lh XDG_SESSION_TYPE=wayland GSETTINGS_BACKEND=memory
export LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS=2
# Leave the collector's stdio exclusively for Chromium's private CDP pipe.
# Route the shell's system-bus lookups to its private session bus.
dbus-run-session -- sh -c '
  export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
  exec gnome-shell --wayland --no-x11 --headless --virtual-monitor 1440x960 \
    --wayland-display="$WAYLAND_DISPLAY" --sm-disable
' </dev/null >/dev/null 2>/dev/null &
display_pid=$!
attempt=0
while [ ! -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]; do
  if ! kill -0 "$display_pid" 2>/dev/null || [ "$attempt" -ge 50 ]; then
    echo "live-helper: virtual display unavailable" >&2
    exit 1
  fi
  attempt=$((attempt + 1))
  sleep 0.1
done
# systemd reaps the compositor and its bus when this main process exits.
exec "$@" 3<&0 4>&1 </dev/null >/dev/null
