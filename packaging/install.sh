#!/bin/sh
# Per-user installation for the macOS and Linux archives. Preserve data and settings on upgrade.
set -eu
umask 077
cd "$(dirname "$0")"
platform=$(uname -s)
case "$platform" in
  Darwin)
    state="$HOME/Library/Application Support/TTS Workbench"
    label=io.sitekeeply.tts-workbench
    agents="$HOME/Library/LaunchAgents"
    plist="$agents/$label.plist"
    domain=gui/$(id -u)
    ;;
  Linux)
    state="$HOME/.local/share/tts-workbench"
    units="$HOME/.config/systemd/user"
    systemctl --user show-environment >/dev/null || {
      echo 'A systemd user session is required. On a server use the Debian package.' >&2
      exit 1
    }
    ;;
  *) echo 'This package requires macOS or Linux.' >&2; exit 1 ;;
esac
bin="$state/bin"
mkdir -p "$bin"
if [ "$platform" = Darwin ]; then
  mkdir -p "$agents"
  if launchctl print "$domain/$label" >/dev/null 2>&1; then
    launchctl bootout "$domain/$label"
  fi
else
  mkdir -p "$units"
  if systemctl --user is-active --quiet tts-workbench.service; then
    systemctl --user stop tts-workbench.service
  fi
fi
for file in tts-workbench uv uv-LICENSE-APACHE.txt uv-LICENSE-MIT.txt; do
  cp "$file" "$bin/$file.new"
  mv -f "$bin/$file.new" "$bin/$file"
done
for file in env.example README.md README.zh-CN.md system_voice.py; do
  cp "$file" "$state/$file"
done
chmod 700 "$bin/tts-workbench" "$bin/uv"
if [ "$platform" = Darwin ]; then
  plutil -create xml1 "$plist.new"
  plutil -insert Label -string "$label" "$plist.new"
  plutil -insert ProgramArguments -array "$plist.new"
  plutil -insert ProgramArguments.0 -string "$bin/tts-workbench" "$plist.new"
  plutil -insert ProgramArguments.1 -string --managed "$plist.new"
  plutil -insert WorkingDirectory -string "$state" "$plist.new"
  plutil -insert RunAtLoad -bool YES "$plist.new"
  plutil -insert KeepAlive -bool YES "$plist.new"
  plutil -insert StandardErrorPath -string "$state/service.log" "$plist.new"
  plutil -lint "$plist.new"
  mv -f "$plist.new" "$plist"
  launchctl enable "$domain/$label"
  launchctl bootstrap "$domain" "$plist"
else
  cat > "$units/tts-workbench.service" <<'UNIT'
[Unit]
Description=TTS Workbench web console

[Service]
WorkingDirectory=%h/.local/share/tts-workbench
ExecStart=%h/.local/share/tts-workbench/bin/tts-workbench --managed
UMask=0077
Restart=on-failure
RestartSec=5s

[Install]
WantedBy=default.target
UNIT
  systemctl --user daemon-reload
  systemctl --user enable --now tts-workbench.service
fi
echo 'TTS Workbench installed. Open http://127.0.0.1:7860 in your browser.'
echo "Settings and data are in $state"
