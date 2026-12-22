# Live Helper

**English** · [Chinese edition](README.zh-CN.md)

This project is licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](https://github.com/sitekeeply/live-helper/blob/main/LICENSE).

Live Helper runs a local voice workbench in your browser. Record or upload a reference clip, save a voice, generate Chinese speech, and export a reusable TTS URL for each preset. The server stores your voices and WAV history on the machine that runs it.

## Choose a deployment

Download one installer and `SHA256SUMS` from the [latest release](https://github.com/sitekeeply/live-helper/releases/latest). Choose the **host** where speech will be generated. The examples below use `0.0.1`. For another release, substitute its version in the filenames and run the commands from your download directory.

| Host | Download for 0.0.1 | Automatic start |
| --- | --- | --- |
| Windows x64 | `live-helper-0.0.1-windows-x64.msi` | At boot, as a Windows service |
| Ubuntu 22.04+ x64 | `live-helper_0.0.1_amd64.deb` | At boot, as a system service |
| Linux x64, per user | `live-helper-0.0.1-linux-x64.tar.gz` | At login, in a systemd user session |
| Mac with Apple silicon | `live-helper-0.0.1-macos-arm64.tar.gz` | At login, as a launch agent |
| Mac with Intel | `live-helper-0.0.1-macos-x64.tar.gz` | At login, as a launch agent |

**Open [http://127.0.0.1:7860](http://127.0.0.1:7860) on the host after installation.** The console is available while both engines download. The workbench uses the first Chinese or English entry in your browser’s language preferences and defaults to English. Reload after changing those preferences. The interface language does not change saved voice parameters or translate input text.

Verify the installer against the checksum from the same release. The Windows installer is unsigned and the macOS archives are not notarized. On upgrades, back up `data/` and `.env` in the state directory first. Service names and state directories retain their original TTS Workbench names so existing installations can be upgraded in place. Choose one installation method per host to avoid a port conflict.

### Windows x64

Open **PowerShell as administrator** in the download directory. Compare the two hashes before installing.

```powershell
$package = "live-helper-0.0.1-windows-x64.msi"
Get-FileHash -Algorithm SHA256 -LiteralPath $package
Select-String -SimpleMatch $package -Path .\SHA256SUMS
```

Run the MSI or use the following commands. The installer starts `TTSWorkbench` as `LocalService`. There is no desktop manager.

```powershell
Start-Process msiexec.exe -ArgumentList "/i `"$package`" /passive /norestart" -Wait
Get-Service -Name TTSWorkbench
Start-Process "http://127.0.0.1:7860"
```

State lives in `%ProgramData%\TTSWorkbench`. To upgrade, run the replacement MSI. After a configuration change, run `Restart-Service -Name TTSWorkbench` in elevated PowerShell.

### Ubuntu 22.04 or later, x64 system service

Use this package on a systemd server that should start without a user login. Install with administrator privileges.

```sh
pkg=live-helper_0.0.1_amd64.deb
grep -F "  $pkg" SHA256SUMS | sha256sum -c - &&
  sudo apt install "./$pkg"
systemctl status tts-workbench.service --no-pager
```

State lives in `/var/lib/tts-workbench`. Use `sudo systemctl restart tts-workbench.service` after editing settings. To upgrade, install the new DEB with the same command. To replace an earlier build of **the same version**, use `sudo apt install --reinstall "./$pkg"`. View service logs with `sudo journalctl -u tts-workbench.service -n 50 --no-pager`.

### Linux x64, per-user installation

Use a system with glibc 2.35 or later and a running systemd user session. Run as your regular user, without `sudo`.

```sh
dir=live-helper-0.0.1-linux-x64
grep -F "  $dir.tar.gz" SHA256SUMS | sha256sum -c - &&
  tar -xzf "$dir.tar.gz" &&
  "./$dir/install.sh"
systemctl --user status tts-workbench.service --no-pager
```

State lives in `~/.local/share/tts-workbench`. To upgrade, extract the new archive and run its `install.sh` as the same user. Restart with `systemctl --user restart tts-workbench.service`.

### macOS on Apple silicon

Use the ARM64 archive for an M-series Mac. In Terminal, run the following commands while signed in to your desktop account.

```sh
dir=live-helper-0.0.1-macos-arm64
grep -F "  $dir.tar.gz" SHA256SUMS | shasum -a 256 -c - &&
  tar -xzf "$dir.tar.gz" &&
  "./$dir/Install.command"
```

### macOS on Intel

Use the x64 archive. Run it from Terminal as the signed-in desktop user.

```sh
dir=live-helper-0.0.1-macos-x64
grep -F "  $dir.tar.gz" SHA256SUMS | shasum -a 256 -c - &&
  tar -xzf "$dir.tar.gz" &&
  "./$dir/Install.command"
```

**For both Mac architectures**, the installer registers a launch agent for the current user. Do not run it with `sudo`. State lives in `~/Library/Application Support/TTS Workbench`. To upgrade, run the new `Install.command` as that user. Check or restart the agent in Terminal.

```sh
launchctl print "gui/$(id -u)/io.sitekeeply.tts-workbench"
launchctl kickstart -k "gui/$(id -u)/io.sitekeeply.tts-workbench"
```

### Remote server access

For a remote host with SSH, leave the default loopback binding in place. On your own computer, replace `user@server` with your SSH destination and keep this tunnel running.

```sh
ssh -N -L 127.0.0.1:17860:127.0.0.1:7860 user@server
```

Open [http://127.0.0.1:17860](http://127.0.0.1:17860) on your computer. URLs exported through the tunnel also depend on that tunnel.

## First start and configuration

The installer includes the server and uv. First start needs internet access to install Python 3.10, FFmpeg, isolated dependencies, [Fun-CosyVoice3-0.5B](https://huggingface.co/FunAudioLLM/Fun-CosyVoice3-0.5B-2512) and [GPT-SoVITS v2ProPlus](https://huggingface.co/lj1995/GPT-SoVITS). Allow about 7.5 GB for the public models and language resources alone, plus space for packages, caches and WAVs. The installer verifies pinned source archives and model files. The default voices use a public reference clip and base weights. Releases contain no personal recordings, private training data or fine-tuned weights. Check the upstream terms for your use case.

Wait until the installation banner disappears before generating speech. Loading and warming up models can take several more minutes on CPU. If setup fails, check the network, free disk space and `runtime/install.log` in the state directory, then click **Retry installation**.

Create an optional `.env` file in the state directory using [.env.example](.env.example) as a guide. Restart the service after changes. Keep the directory private and ensure the service account can read any external files.

- Windows and Linux select CUDA dependencies if `nvidia-smi` detects a usable NVIDIA GPU. Set `TTS_WB_DEVICE=cpu` to force CPU mode. macOS uses CPU.
- `TTS_WB_HOST` and `TTS_WB_PORT` default to `127.0.0.1` and `7860`. For a trusted LAN, bind to the host’s LAN IP and open the console through that IP before exporting URLs.
- For a private reverse proxy, set `TTS_WB_ALLOWED_HOST=voice.example.com,tts.example.com` to the exact hostnames, without schemes or ports. Forward the original `Host` including any custom port and preserve `Origin`. Restart the service after editing. Restrict access at the proxy.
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

Anyone with a URL can use that voice. Prefer POST to keep text out of URLs. Redact query strings in proxy logs, use HTTPS across networks, and do not paste keys into tickets or source files. The console and management endpoints assume a trusted host or LAN and have no login. Never expose the whole service publicly. For external clients, restrict the proxy to `/api/tts/*`, add suitable access controls and rate limits, and keep the management routes private. A URL exported on localhost works only on that machine.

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
