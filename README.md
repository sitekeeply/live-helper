# TTS Workbench

**English** · [简体中文](README.zh-CN.md)

Manage voices, record or upload a reference clip, and synthesize Chinese speech from a browser. The Rust server runs the web console, stores voice presets and WAV history, and manages local inference processes. The console is in Chinese.

## Install and open the console

Download a package from [GitHub Releases](https://github.com/sitekeeply/tts-workbench/releases/latest). Choose the one for the machine that will generate speech.

| Platform | Package | Install |
| --- | --- | --- |
| Windows x64 | `*-windows-x64.msi` | Run the MSI as an administrator. It registers and starts the automatic **TTSWorkbench** Windows service. No desktop manager is needed. |
| Ubuntu 22.04+ x64 | `*_amd64.deb` | Run `sudo apt install ./tts-workbench_*_amd64.deb` on a systemd host. The system service starts at boot. |
| Linux x64 with a systemd user session | `*-linux-x64.tar.gz` | Extract and run `./install.sh` as your user. |
| macOS Apple silicon or Intel | `*-macos-arm64.tar.gz` or `*-macos-x64.tar.gz` | Extract and run `Install.command` as your user. The launch agent starts at login. |

**Open [http://127.0.0.1:7860](http://127.0.0.1:7860) on the installed machine.** The console opens while the service downloads the two engines in the background. Wait for the installation banner to disappear before synthesizing. Loading and warming up the models can take several more minutes on CPU. The first request waits for the engine to be ready.

Verify packages against the SHA256SUMS file in the release. The workflow does not sign the Windows MSI with a publisher certificate or notarize macOS archives.

The installer includes the server and uv. First start needs internet access for Python 3.10, FFmpeg, isolated dependencies, [Fun-CosyVoice3-0.5B](https://huggingface.co/FunAudioLLM/Fun-CosyVoice3-0.5B-2512) and [GPT-SoVITS v2ProPlus](https://huggingface.co/lj1995/GPT-SoVITS). The public models and language resources alone are about 7.5 GB. Allow additional disk space for packages, caches and WAVs. Source archives and weights are pinned and verified. The defaults use a public sample clip and base weights. No private training data, personal recordings or fine-tuned weights ship in a release. Check the upstream terms for your use case.

On Linux and Windows the installer selects CUDA wheels if it detects NVIDIA hardware via `nvidia-smi`. To force CPU installation, set `TTS_WB_DEVICE=cpu` and restart the service. macOS uses CPU. If installation fails, check `runtime/install.log`, fix network or disk issues and click **重试安装** to resume. The web server remains accessible.

| Installation | State directory | Restart |
| --- | --- | --- |
| Windows | `%ProgramData%\TTSWorkbench` | `Restart-Service TTSWorkbench` in elevated PowerShell |
| DEB | `/var/lib/tts-workbench` | `sudo systemctl restart tts-workbench` |
| Linux archive | `~/.local/share/tts-workbench` | `systemctl --user restart tts-workbench` |
| macOS | `~/Library/Application Support/TTS Workbench` | `launchctl kickstart -k gui/$(id -u)/io.sitekeeply.tts-workbench` |

Put optional settings in `.env` inside the state directory and restart. See [.env.example](.env.example). Explicit paths take precedence over the installed defaults. Set `TTS_WB_INSTALL_ENGINES=0` if you supply all engines and FFmpeg yourself. Back up `data/` and `.env` before moving machines. Keep the state directory private.

## Voices and audio

- In **我的音色**, create or edit a voice. Select an engine, reference audio, speed and instructions or sampling parameters. Use recordings you have permission to use. For GPT-SoVITS, match the transcript to the reference clip. Put optional trusted `.ckpt` and `.pth` files in `data/weights/` and enter only their filenames.
- Upload up to 24 MiB per clip. The server converts the first 120 seconds to 16 kHz mono WAV. Microphone access needs localhost or trusted HTTPS. Preload settings persist. Warm-up audio stays out of history. On machines with limited memory, turn off one or both preloads in **引擎设置** before restarting. Disabled engines load on demand.
- Enter 1–1,000 characters and choose **生成试听**. The console shows the latest 50 generations. Deleting a record removes its WAV from the host. Clearing history also deletes older records beyond those 50, leaving reference clips and downloaded copies alone.

## Export a callable TTS URL

1. Click **复制 API** beside a saved voice to create and copy a new URL with no expiry. To set an expiry first, click the adjacent arrow, choose a duration or a local date and time, then click **生成并复制**. The arrow also opens the revocation list without creating a new key.
2. Save the full URL securely. It includes `?apikey=…` and is shown only once. The server stores a digest of the key.
3. Send text to the copied URL. The response is an `audio/wav` body. In a shell where `TTS_URL` holds the copied address, use either command.

```sh
curl --fail --silent --show-error "$TTS_URL" \
  -H 'Content-Type: application/json' --data '{"text":"你好，欢迎收听。"}' -o speech.wav

curl --fail --silent --show-error --get "$TTS_URL" \
  --data-urlencode 'text=你好，欢迎收听。' -o speech.wav
```

PowerShell users can call the same URL stored in `$env:TTS_URL`.

```powershell
$body = [Text.Encoding]::UTF8.GetBytes('{"text":"你好，欢迎收听。"}')
Invoke-WebRequest -Uri $env:TTS_URL -Method Post -ContentType "application/json" -Body $body -OutFile speech.wav
```

Each voice supports up to 100 active URLs. Timed URLs can be valid for up to ten years. Revoke unused links to free a slot.

Only `text` is accepted as synthesis input. Each URL captures the saved voice parameters at export. Editing the voice leaves older URLs unchanged. Keep the referenced audio, engine and weights available. Revoke individual links with **撤销**. Deleting the voice revokes all its links. Invalid or expired keys return `401`, concurrent generation returns `409`, and an unavailable engine returns `503`. API calls use temporary WAVs and do not populate console history.

**Access control.** Anyone with a URL can use that voice. Prefer POST to keep text out of URLs. Redact query strings in proxy logs, use HTTPS across networks, and do not paste keys into tickets or source files. The console and management endpoints assume a trusted host or LAN and have no login. Never expose the whole service publicly. For external clients, restrict the proxy to `/api/tts/*`, add suitable access controls and rate limits, and keep the management routes private. A URL exported on localhost works only on that machine. For a trusted LAN, set `TTS_WB_HOST` to the machine's LAN IP, restart and open the console through that IP before exporting.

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
cargo fmt --check
cargo test --locked
cargo build --locked
python -m pip install numpy soundfile
python -m unittest discover -s tests -v
python tests/smoke.py
```

[GitHub Actions](.github/workflows/release-all.yml) matches a push to `main` to a merged pull request at the exact commit. A direct push skips publishing. Numeric versions have no `v` prefix. The default is a patch bump. Apply either `release:minor` or `release:major` to the PR to change it. A manual run on `main` can publish or retry the current commit. The workflow builds and checks all four platforms, then publishes the completed draft with five packages and SHA256SUMS. Tests exercise real HTTP, FFmpeg, worker protocols, engine imports and installed services. CI uses simulated inference to avoid downloading model weights on every build.
