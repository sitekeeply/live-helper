# Live Helper

**English** · [Chinese edition](README.zh-CN.md)

This project is licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](https://github.com/sitekeeply/live-helper/blob/main/LICENSE).

Live Helper runs a local voice workbench in your browser. Record or upload a reference clip, save a voice, generate Chinese speech, and export a reusable TTS URL for each preset. The server stores your voices and WAV history on the machine that runs it.

## Installation

### Windows x64

Download the `.msi` from the [latest release](https://github.com/sitekeeply/live-helper/releases/latest) and double-click it.

### macOS (Apple silicon and Intel)

```sh
brew tap sitekeeply/tap
brew trust --cask sitekeeply/tap/live-helper
brew install --cask sitekeeply/tap/live-helper
```

### Ubuntu 22.04+ (x64)

Download the `.deb` from the [latest release](https://github.com/sitekeeply/live-helper/releases/latest). Run this command in the download directory.

```sh
sudo apt install ./live-helper_*_amd64.deb
```

**Open [http://127.0.0.1:7860](http://127.0.0.1:7860) on that computer.** Both speech engines install in the background. The models and language resources take about 7.5 GB. You can generate speech once the installation banner disappears.

<details>
<summary>Per-user Linux installation, data directories and service management</summary>

For a per-user installation on Linux x64, download the archive ending in `linux-x64.tar.gz`, extract it and run `./install.sh` inside the extracted folder. This requires glibc 2.35 or later and a systemd user session. Choose one installation method per host.

| Platform | Example package (0.0.1) | State directory |
| --- | --- | --- |
| Windows x64 | `live-helper-0.0.1-windows-x64.msi` | `%ProgramData%\TTSWorkbench` |
| Apple silicon Mac | `live-helper-0.0.1-macos-arm64.tar.gz` | `~/Library/Application Support/TTS Workbench` |
| Intel Mac | `live-helper-0.0.1-macos-x64.tar.gz` | `~/Library/Application Support/TTS Workbench` |
| Ubuntu x64 | `live-helper_0.0.1_amd64.deb` | `/var/lib/tts-workbench` |
| Linux x64, per user | `live-helper-0.0.1-linux-x64.tar.gz` | `~/.local/share/tts-workbench` |

System services on Windows and Ubuntu start at boot. Per-user services on macOS and Linux start at login. Back up `data/` and `.env` in the state directory before upgrading. After configuration changes, restart the service with the corresponding command.

- Windows in elevated PowerShell — `Restart-Service -Name TTSWorkbench`
- macOS — `launchctl kickstart -k "gui/$(id -u)/io.sitekeeply.tts-workbench"`
- Ubuntu system service — `sudo systemctl restart tts-workbench.service`
- Linux user service — `systemctl --user restart tts-workbench.service`

</details>

## First start and configuration

The installer bundles the server and uv. On first start, uv sets up Python 3.10 and isolated environments. The installer downloads FFmpeg, [Fun-CosyVoice3-0.5B](https://huggingface.co/FunAudioLLM/Fun-CosyVoice3-0.5B-2512) and [GPT-SoVITS v2ProPlus](https://huggingface.co/lj1995/GPT-SoVITS) and verifies pinned source archives and models. Stay online and leave space for dependencies, caches and audio. The default voices use a public reference clip and base weights. Releases contain no personal recordings, private training data or fine-tuned weights. Check the upstream terms for your use case.

Model warm-up can take several minutes on CPU. If setup fails, check the network, free disk space and `runtime/install.log` in the state directory, then click **Retry installation**.

The console uses the first Chinese or English entry in your browser’s language preferences and defaults to English. Reload after changing the preference. This leaves voice settings and input text unchanged.

Create an optional `.env` file in the state directory using [.env.example](.env.example) as a guide. Restart the service after changes. Keep the directory private and ensure the service account can read any external files.

- Windows and Linux select CUDA dependencies if `nvidia-smi` detects a usable NVIDIA GPU. Set `TTS_WB_DEVICE=cpu` to force CPU mode. macOS uses CPU.
- The service listens on `127.0.0.1:7860` by default. On a trusted LAN, set `TTS_WB_HOST` to the host’s LAN IP, restart the service, then open `http://<host-ip>:7860` to use the console and export URLs. Use `TTS_WB_PORT` to change the port.
- For a private reverse proxy, set `TTS_WB_ALLOWED_HOST=voice.example.com,tts.example.com` to the exact hostnames, without schemes or ports. Preserve the original `Host` (including any custom port) and `Origin`. Restart the service after editing. Restrict access at the proxy.
- Explicit engine paths override installed defaults. Set `TTS_WB_INSTALL_ENGINES=0` if you provide all engines and FFmpeg yourself.

## Voices and audio

- In **My voices**, create or edit a voice. Select an engine, reference audio, speed and instructions or sampling parameters. Use recordings you have permission to use. For GPT-SoVITS, match the transcript to the reference clip. Put optional trusted `.ckpt` and `.pth` files in `data/weights/` and enter only their filenames.
- Upload up to 24 MiB per clip. The server converts the first 120 seconds to 16 kHz mono WAV. Microphone access needs localhost or trusted HTTPS. Preload settings persist. Warm-up audio stays out of history. On machines with limited memory, turn off one or both preloads in **Engine settings** before restarting. Disabled engines load on demand.
- Enter 1–1,000 characters and choose **Generate speech**. The console shows the latest 50 generations. Deleting a record removes its WAV from the host. Clearing history also deletes older records beyond those 50, leaving reference clips and downloaded copies alone.

## Export a callable TTS URL

1. Click **Copy API** beside a saved voice to create and copy a new URL with no expiry. To set an expiry first, click the adjacent arrow, choose a duration or a local date and time, then click **Create and copy**. The arrow also opens the revocation list without creating a new key.
2. Save the full URL securely. It includes `?apikey=…` and is shown only once. The server stores a digest of the key.
3. Send text to the copied URL. The response is an `audio/wav` body. In a shell where `TTS_URL` holds the copied address, use either command.

```sh
curl --fail --silent --show-error "$TTS_URL" \
  -H 'Content-Type: application/json' --data '{"text":"Hello, welcome."}' -o speech.wav

curl --fail --silent --show-error --get "$TTS_URL" \
  --data-urlencode 'text=Hello, welcome.' -o speech.wav
```

PowerShell users can call the same URL stored in `$env:TTS_URL`.

```powershell
$body = [Text.Encoding]::UTF8.GetBytes('{"text":"Hello, welcome."}')
Invoke-WebRequest -Uri $env:TTS_URL -Method Post -ContentType "application/json" -Body $body -OutFile speech.wav
```

Each voice supports up to 100 active URLs. Timed URLs can be valid for up to ten years. Revoke unused links to free a slot.

Only `text` is accepted as synthesis input. Each URL captures the saved voice parameters at export. Editing the voice leaves older URLs unchanged. Keep the referenced audio, engine and weights available. Revoke individual links with **Revoke**. Deleting the voice revokes all its links. Invalid or expired keys return `401`, concurrent generation returns `409`, and an unavailable engine returns `503`. API calls use temporary WAVs and do not populate console history.

### Access control

Anyone with a URL can use that voice. Prefer POST to keep text out of URLs. Redact query strings in proxy logs, use HTTPS across networks, and do not paste keys into tickets or source files. The console and management endpoints have no login. Keep them on the host or a trusted LAN. For external clients, expose only `/api/tts/*` through a proxy with access controls and rate limits. A URL exported on localhost works only on that machine.

## Connect another engine

Set `TTS_WB_ENGINES` to the absolute path of a local JSON file. Use a unique ID and an argument array for each worker, then restart. Commands execute with the service account's permissions. Only administrators should be able to edit this file or the workers. The [sample adapter](examples/system_voice.py) uses macOS `say` or eSpeak NG with Python 3.

```json
[
  {
    "id": "system",
    "name": "System voice",
    "command": ["/usr/bin/python3", "/opt/voices/system_voice.py"],
    "requires_reference": false
  }
]
```

Workers start on demand. Write one UTF-8 JSON object per line to stdout and flush each reply. Log to stderr. Send `{"loaded":true}` when ready. Each stdin line supplies `text`, `out`, `ref` (a local path or null), `ref_text`, `instruct`, `speed`, `temperature`, `top_p` and `repetition_penalty`. Write a RIFF/WAVE file to `out` and reply `{"ok":true}` or `{"ok":false}`. The same worker can handle many requests. Review third-party workers before entrusting them with audio or text.

## Development and releases

With Rust and FFmpeg installed, run `cargo run --release --locked`. This source checkout uses the current directory or `TTS_WB_HOME` for data. It respects existing engine paths in `.env`. To provision the two default engines from source, install uv and run `cargo run --release --locked -- --managed`. Use `--lan` only on trusted networks or pass `--host IP --port PORT`.

```sh
node --test tests/i18n.test.cjs
cargo fmt --check
cargo test --locked
cargo build --locked
python -m pip install numpy soundfile
python -m unittest discover -s tests -v
python tests/smoke.py
```

In GitHub Actions, select **Test**, **Build and verify installers**, or [Release Live Helper](.github/workflows/release-all.yml) and click **Run workflow**. Pushes and pull requests do not start workflows. For a release, select `main`. The workflow builds and checks all five packages before publishing them with SHA256SUMS. Numeric versions have no `v` prefix. The default is a patch bump. Apply either `release:minor` or `release:major` to the merged pull request matching the selected commit to change the bump. CI uses simulated inference and tests real HTTP, FFmpeg, engine imports and installed services.
