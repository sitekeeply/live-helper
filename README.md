# Live Helper

**English** · [Chinese edition](README.zh-CN.md)

This project is licensed under the [MIT + NO CLAUDE License (MITNC-1.0)](https://github.com/sitekeeply/live-helper/blob/main/LICENSE).

Live Helper runs a local voice workbench in your browser. Record or upload a reference clip, save a voice, generate Chinese speech, and export a reusable TTS URL for each preset. The server stores your voices and WAV history on the machine that runs it.

On the first visit, the console opens **Live assistant**. The live controls use Chinese labels. This guide gives their English equivalents. Scroll through actions below the pet. Frequency and weights, role, voice and the start button stay at the bottom of the sidebar. Pick a voice in **Assistant voice** independently of the audition voice in **Voice console**. Edit the default role, Xiaoman, in **Role settings** or choose **Restore defaults**. Role edits apply on the next model turn. Interaction rules reside in a separate [system prompt](src/models/assistant-system.txt) shared by the three backends.

Valid edits save automatically on the server. The data directory’s `live-settings.json` holds the room ID, role, voice choices, feedback preferences, pet prompt, background preview and tab selection. Reloading restores these choices. The file also stores the startup rules, the approved model and the session IDs of manual stops. Credentials, live events and running sessions stay out of it. Pet actions, timing and stream layout are saved with the pet library. Model parameters are saved per provider and model. Use **Save and select** to submit a key or select a provider.

## Live collection

Enter an authorized numeric room ID in **Room settings**. The dashboard shows live status and the latest available viewer count. Three controls work independently, even with the console closed.

| Control | When enabled |
| --- | --- |
| Scheduled checks | Check after saving, then wait 60 seconds by default between checks. Choose 15 to 3600 seconds. Active collection reuses its existing connection. |
| Auto-collect | After a scheduled or manual check finds a live session with an available event source, verify the same session again and start collecting. |
| Auto-start assistant | Start with the approved model, saved role, voice, feedback and OBS settings after manual or automatic collection begins. Enabling this during collection starts the assistant immediately. |

For a new room, the console preselects auto-collection and, when a tested model is ready, assistant startup. Choose **Done** and confirm the data sharing scope. Existing installations keep manual startup until configured. Reconfirm after changing rooms or models. Disabling a rule affects future starts. Use **Stop assistant** or **Stop collection** to stop a running task. A manual stop applies to that broadcast even across service restarts. You can restart it manually. The next broadcast follows the saved rules.

A login requirement, challenge, refusal or rate limit suspends scheduled checks. Once access is restored, choose **Check status** in room settings. A configured local event source takes precedence. Otherwise Rust checks room details over HTTPS. The optional headless browser can check the page when details are empty or the chat list needs verification. Each check closes its temporary page. A login prompt, verification challenge or refusal stops the check.

To collect manually, click **Start collection** to confirm the current session again and start receiving events. Browser mode observes newly displayed chats, explicit arrivals and gift notices in the chat area. The page may omit events. Viewer counts never generate arrivals. Closing the control panel leaves collection running. **Stop collection** stops it. The latest 50 rows of each type are held separately in server memory and cleared on stop or disconnection. Model checks run independently. Leave assistant startup off to collect independently.

Guest access can expire during a stream. When the server detects a blocking sign-in prompt, it stops collection, clears pending messages and shows **Sign-in required** with the possible gap in coverage. Once access is restored, choose **Check status** to resume according to your room settings.

Each **Event log** tab shows its latest 50 matching rows, newest first. **All** combines arrivals, chats, gifts and assistant feedback. The other tabs keep separate windows, so a burst of arrivals never pushes messages out of **Chat**. Responses use the same four columns, a role-based name such as Xiaoman Assistant and distinct colors for speech, bubbles, gestures and walking. To diagnose gaps, [compare browser and server chat counts](docs/live-source.md#%E6%8E%92%E6%9F%A5%E6%B2%A1%E6%9C%89%E4%BA%92%E5%8A%A8%E7%9A%84%E6%83%85%E5%86%B5). Scroll down to read older entries and return to the top to follow new ones. Choose **Expand details** to enlarge the table and press Esc to return. Both tabs fill the window. Long lists scroll within their own panels.

**Chat** includes emoji-only messages and mixed text and images. When the page permits, images appear as small static previews. Otherwise the console shows the image label or a placeholder. The model receives text only.

**Gifts** shows explicit gift notices with the sender and any displayed name and quantity. For inline gift cards, the collector reads the visible name and quantity from separate fields, including numeric names and cards with empty image labels. No list of gift names is required. Notices stay in memory for the console. They do not count as chats or arrivals, affect visitor history, trigger the assistant or go to the model. A row count cannot establish totals or spending.

Open **Visitors** or click a known visitor’s name in the event log. Search names and aliases, filter by entries, chats, hosts or ignored visitors, and switch between room history and the current broadcast. Each page contains up to 50 records. An alias replaces the name used for the assistant and instant welcomes. Mark one or more hosts to skip welcomes and identify their chats to the assistant. **Ignore** keeps counts while excluding new interactions from greetings and model requests. Already sent requests and playing audio cannot be recalled.

Visitors with an account ID keep their settings after a rename in the same room. Without an ID, identical nicknames are grouped within one broadcast. An optional name rule also applies across broadcasts to identical names without an account ID. Namesakes can match the same rule. Records reflect observed events only. The local database under `data/visitors/` stores names, counts, timestamps and rules without chat text or raw account IDs.

To start manually after testing the selected model and starting collection, click **Start assistant** below **Assistant voice**. Confirm the provider and permission to send new joins and chat messages. The assistant runs without a round limit until stopped, disconnected or interrupted by an error. New joins and chats trigger an early decision. During a quiet period with a healthy connection the assistant also thinks on a timer. Both triggers can incur charges even if the pet stays silent or the control panel is closed. Stopping the assistant keeps its feedback. Stopping collection cancels the assistant and clears the in-memory feed. The web preview stays on HLS even when OBS uses SRT. Captions have their own space above or below the pet. The assistant never posts to chat. See [assistant feedback](docs/model-access.md#%E5%8A%A9%E7%90%86%E5%8F%8D%E9%A6%88).

The main toolbar shows status and audience size. Open **Room settings** for the room ID and details. The **Model connections** and **OBS** indicators turn from gray to green for a tested, available model and a running encoder respectively. The OBS panel reports player activity separately.

Use **Walk**, **Gestures**, **Speech** and **Bubbles** (including speech captions) at start or at the bottom of the sidebar during a run. Speech requires a selected voice and explicit OBS output. Select speech alone for voice-only responses. The assistant can remain silent. Clear all four to pause new calls. Resuming skips interactions received during the pause.

The sidebar shows the landscape HLS player above the portrait player. Only one preview can be audible at a time. If the browser blocks audible autoplay, click **Unmute**. Hover over or focus the speaker to adjust monitoring volume. The server remembers mute and volume for the console. Mute this preview when OBS also captures desktop audio. Each preview has its own stream switch. Expand it within the workspace and use Esc to restore the sidebar. Pausing affects this player only. **Clicking a sidebar action sends it to all enabled outputs**, even without a collector or assistant. A newer click replaces the previous pose without interrupting speech or captions. For private tests use **Action settings → Preview action**.

Create one **OBS Media Source** per output. Open **OBS** in the console from a trusted address reachable by the streaming PC. Select landscape (1920 × 1080) or portrait (1080 × 1920). Existing configurations remain on landscape. Portrait starts off. Give each output a unique stream ID, drag the pet, resize from a corner, set **Output frame rate** (5, 10, 12, 15, 20, 24, 25 or 30 fps, default 15). The canvas saves automatically. Each canvas has its own fixed captions, walking area, position and size. A single assistant decision drives both views. Each computes its own route around its captions. Changing resolution, frame rate or stream ID restarts just that encoder. Reactivate the source if playback stalls. Turn on **Video stream** in the OBS panel. The switch saves immediately, independently of canvas changes, and survives service restarts. In OBS, clear **Local File**. On a trusted LAN, paste the SRT URL into **Input** and set **Input Format** to `mpegts`. SRT uses the Web UI’s actual listen port number over UDP by default. For the standard setup, allow the streaming PC to reach UDP 7860 alongside TCP 7860. Portrait uses the same UDP port with `&streamid=portrait` by default. For HLS, paste the corresponding URL and clear **Input Format**. The defaults are `/stream.m3u8` and `/stream.m3u8?streamid=portrait`. Unnamed sources always use landscape. Keep only one copy of the audio in the mixer. Apply a **Chroma Key** matching the selected green or blue background. The H.264 video has no alpha channel. The old browser source is retired.

To [make the pet speak](docs/obs.md#%E6%89%8B%E5%8A%A8%E5%8F%91%E8%A8%80), enable the stream, choose a saved voice under **Assistant voice**, type up to 120 characters below the event log and press Enter or **Speak**. This sends speech to the live media stream even when collection, the assistant or automatic speech is off. The text stays out of the chat model, Douyin chat and audition history. Manual lines have no bubble. Once the encoder starts playback, the line appears under **Assistant** and **All** with the label **Manual**. You can cancel a waiting line or stop playback. OBS may still play buffered segments.

Enable **Send assistant feedback to OBS** when starting the assistant. Switch saved voices at any time during that run. The next synthesis uses the new voice. Clearing the voice mutes speech until you choose a voice and check **Speech** again. With no voice, the source shows actions and captions only. The control page can be closed. The Linux server runs sandboxed Chromium and FFmpeg to encode H.264/AAC per canvas for SRT and HLS. Both share gestures, bubbles and a single speech synthesis. Starting or stopping one output leaves the other running. SRT sends continuous MPEG-TS before HLS segmentation. Set `LIVE_HELPER_SRT_BIND` to a private local `IP:port` on multihomed servers or `off` for HLS only. SRT has no passphrase here. Keep both outputs on a trusted network. With no feedback the pet idles or roams with silent audio, even with no collector, assistant or player. Turning the switch off stops encoding. A playlist request alone cannot start it. Only speech actions request synthesis. Gestures and ordinary bubbles are silent. HLS buffers a few seconds, so use OBS to mute already downloaded audio immediately. See [OBS setup and troubleshooting](docs/obs.md).

Open **OBS → Fixed captions** to add up to 12 [persistent text overlays](docs/obs.md#%E5%9B%BA%E5%AE%9A%E5%AD%97%E5%B9%95). Select a line and click one of the eight animated previews below the canvas. Adjust the fill, gradient, outline, shadow and motion independently. **Undo style** undoes a preset change while the editor is open. Enable **Vertical** for a top-to-bottom line with upright letters. **Text alignment** positions text within its box, from left to right or from top to bottom. The rectangle icons under **Caption box position** snap the box to the left, center or right of the canvas. You can also drag or resize the box. Valid edits save automatically and appear on the existing stream. Pet paths avoid the full area of each visible text box.

To allow movement, enable **OBS → Walking area** and drag the bounds or enter pixel coordinates. The area must contain the whole pet at its home position. **Test walk** previews the movement locally. The bounds save automatically. Select **Free roaming** for idle walks with a 5–10 second rest between trips. This uses the full canvas if no area has been set. Roaming stays available while the assistant is off. When a session draws walking, the agent can choose a destination or stay quiet. The **Walk** action sends the pet to another point inside the area. Enable **Walk** and OBS output for assistant walks in the stream. Movement is off by default.

In **Pet preview**, select **Create** to edit and copy a prompt for your own generation tool. Choose **Import** to import a ZIP containing `pet.json` and a transparent `sprites.png` atlas. Open **Action settings** to create and preview actions. Valid edits save automatically. Import or select a pet during a run without interrupting the stream. Stop the assistant to edit its action definitions. New packs should include both `idle` and a right-facing in-place `walk` cycle. Older packs can move using idle frames. The model receives permitted action names and IDs and, when enabled, a relative position inside the walking area. Artwork stays on the server. See the [pack format and example](docs/pet-pack.md).

**Frequency and weights → Instant arrival response** is on by default. Start the assistant with OBS output enabled. A gesture-only greeting waves immediately. For a spoken greeting, the wave and caption wait for the first audible output. To also greet people by voice, select a voice, enable speech and set its weight above zero. Once ready, the selected voice greets new arrivals by their display name without waiting for the model. A batch can include up to three short names. Arrivals within five seconds share one greeting. The assistant uses a prepared generic greeting for masked or unreadable names, suspected contact details, or slow synthesis. The model still sees new arrivals and chats. The service ignores a second reply referring only to those greeted arrivals. Turn off instant response to let the model decide how to greet people. Generated lines omit the pet's name. Manual speech keeps the operator's text.

Open **Frequency and weights** to set **Walking chance** from 0 to 100. The server checks this percentage independently for each turn, including timed turns. The default is 50. With a walking area enabled, 100 allows movement on every turn and 0 disables the draw. Separately, the server chooses one primary response using the relative weights for gestures, speech and bubbles (30, 10 and 10 by default). Only enabled, available options with positive weights participate.

One model turn can choose both a response and a destination. The assistant finishes the response before walking. It may stay in place or remain silent. If walking is the only option and the draw misses, the turn is skipped without a model call. Manual actions and idle roaming are independent. Edits are saved on the server and apply to the next draw.

**Frequency and weights → Speech gestures** defaults to letting the assistant choose. You can also repeat one gesture or prefer a sequence. Each encoder waits for an audible block to reach its output before displaying the gesture and caption. For a connected SRT receiver this also requires a successful audio packet send. Selected gestures then follow the audio clock and loop in order until the line ends. Audio plays once. Switching the mode affects the next decision and survives a refresh. Turning off gestures leaves speech intact.

Use the same dialog to set the quiet interval (2–600 seconds, default 12) and the minimum gap between responses (1–30 seconds in half-second steps, default 3). The timer resets when a turn starts. New events within about 180 ms share one turn. If the timer is due, pending events take priority. Calls and playback run in sequence and missed ticks never accumulate. The agent explicitly groups related gestures and optionally pairs them with a spoken line or a bubble. Spoken gestures begin after audio output starts. Standalone bubble gestures begin with the text. Subsequent gestures follow without overlap. A spoken response ends with its audio. Standalone gestures and bubble gestures play through once. Timing changes take effect while running. The server saves the pet library, selected pet, action definitions and timing across restarts.

**Model connections** and **OBS** sit to the left of the collection button. The server uses a separate temporary browser session and cannot see your desktop tab. If the list stays empty, see [collection diagnostics](docs/live-source.md#%E6%8E%92%E6%9F%A5%E6%B2%A1%E6%9C%89%E4%BA%92%E5%8A%A8%E7%9A%84%E6%83%85%E5%86%B5) to check the server status and compare chat markup.

### Optional OBS vision

Open **Vision** beside the role editor or in **OBS**. Use a separate LAN SRT feed. Vision is off by default. Under **Vision model**, choose a tested Codex or OpenAI API model. **Separate vision** reads one still image in an independent request. The main conversation receives a short description and its age, then decides whether to respond. This uses additional model quota. **Direct image input** attaches the image to the main turn instead. Audio is excluded. Chat and timer turns are enabled by default. Instant welcomes never wait for vision. See [SRT setup and privacy](docs/obs.md#%E8%A7%86%E8%A7%89%E6%84%9F%E7%9F%A5).

### Model connections

Open **Live assistant → Model connections** to authorize Codex or Grok Build on a Linux systemd server using the official device flow. You can also configure API keys for nine built-in providers. **Save and select** saves the selection and per-model parameters without running inference. **Test connection** asks for confirmation before sending synthetic events and may use paid credits. Connection checks do not send live chat or broadcast content.

Use a trusted HTTPS connection. The private server file contains plaintext keys. Do not commit it or include it in shared exports. See the [setup and recovery guide](docs/model-access.md) for client installation, hostname restrictions and built-in models.

### Server browser check

With permission from the platform and room owner, set `LIVE_HELPER_BROWSER=1` and `CHROMIUM_BIN` in `.env` and restart the Unix service. Run as a regular user with a sandbox-capable Chromium. Ubuntu system services may use a temporary dynamic user as described in [the source guide](docs/live-source.md). The default is headless Chromium. Linux services can also run full Chrome on a private virtual monitor with `LIVE_HELPER_CHROMIUM_SYSTEMD=1` and `LIVE_HELPER_CHROMIUM_DISPLAY=wayland`. This requires GNOME Shell with headless Wayland support and `dbus-run-session`. Both modes use a fresh guest profile on the server.

Export the same settings for the standalone check. Use `cargo run --locked --example room_check -- --self-test` for a blank page or replace `--self-test` with an authorized numeric room ID. The standalone tool checks room state and visible controls without listening for interactions. It uses a private pipe and removes the temporary profile on normal exit.

## Installation

### Windows x64

Download `windows-x64.exe` from the [latest release](https://github.com/sitekeeply/live-helper/releases/latest), double-click it and approve the Windows prompt. The standalone `.msi` installs the same service.

### macOS (Apple silicon and Intel)

Download the `macos-arm64.zip` or `macos-x64.zip` for your Mac, extract it and double-click `Install Live Helper.app`. The app has an ad hoc signature and no Apple notarization. macOS may ask you to verify the developer. You can also use Homebrew.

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

For a per-user installation on Linux x64, download the file ending in `linux-x64.run`, use `chmod +x live-helper-*-linux-x64.run` and run it. You can also extract the `linux-x64.tar.gz` archive and run `./install.sh` inside it. This requires glibc 2.35 or later and a systemd user session. Choose one installation method per host.

| Platform | Example package (0.0.1) | State directory |
| --- | --- | --- |
| Windows x64 | `live-helper-0.0.1-windows-x64.exe`<br>`live-helper-0.0.1-windows-x64.msi` | `%ProgramData%\TTSWorkbench` |
| Apple silicon Mac | `live-helper-0.0.1-macos-arm64.zip`<br>`live-helper-0.0.1-macos-arm64.tar.gz` | `~/Library/Application Support/TTS Workbench` |
| Intel Mac | `live-helper-0.0.1-macos-x64.zip`<br>`live-helper-0.0.1-macos-x64.tar.gz` | `~/Library/Application Support/TTS Workbench` |
| Ubuntu x64 | `live-helper_0.0.1_amd64.deb` | `/var/lib/tts-workbench` |
| Linux x64, per user | `live-helper-0.0.1-linux-x64.run`<br>`live-helper-0.0.1-linux-x64.tar.gz` | `~/.local/share/tts-workbench` |

System services on Windows and Ubuntu start at boot. Per-user services on macOS and Linux start at login. Back up `data/` and `.env` in the state directory before upgrading. After configuration changes, restart the service with the corresponding command.

- Windows in elevated PowerShell — `Restart-Service -Name TTSWorkbench`
- macOS — `launchctl kickstart -k "gui/$(id -u)/io.sitekeeply.tts-workbench"`
- Ubuntu system service — `sudo systemctl restart tts-workbench.service`
- Linux user service — `systemctl --user restart tts-workbench.service`

</details>

## First start and configuration

The installer bundles the Rust service and a platform-specific `live-helper-runtime` (`.exe` on Windows). This executable embeds CPython 3.10 and the speech worker. Default setup and inference need no system Python, uv, pip or compiler. First start still downloads prebuilt dependencies, engine code, FFmpeg, [Fun-CosyVoice3-0.5B](https://huggingface.co/FunAudioLLM/Fun-CosyVoice3-0.5B-2512) and [GPT-SoVITS v2ProPlus](https://huggingface.co/lj1995/GPT-SoVITS) and verifies pinned source archives and models. Stay online and leave space for dependencies, caches and audio. The default voices use a public reference clip and base weights. Releases contain no personal recordings, private training data or fine-tuned weights. Check the upstream terms for your use case.

Model warm-up can take several minutes on CPU. If setup fails, check the network, free disk space and `runtime/install.log` in the state directory, then click **Retry installation**.

The console uses the first Chinese or English entry in your browser’s language preferences and defaults to English. Reload after changing the preference. This leaves voice settings and input text unchanged.

Create an optional `.env` file in the state directory using [.env.example](.env.example) as a guide. Restart the service after changes. Keep the directory private and ensure the service account can read any external files.

- Windows and Linux select CUDA dependencies if `nvidia-smi` detects a usable NVIDIA GPU. Set `TTS_WB_DEVICE=cpu` to force CPU mode. macOS uses CPU.
- The service listens on `127.0.0.1:7860` by default. On a trusted LAN, set `TTS_WB_HOST` to the host’s LAN IP, restart the service, then open `http://<host-ip>:7860` to use the console and export URLs. Use `TTS_WB_PORT` to change the port.
- For a private reverse proxy, set `TTS_WB_ALLOWED_HOST=voice.example.com,tts.example.com` to the exact hostnames, without schemes or ports. Preserve the original `Host` (including any custom port) and `Origin`. Restart the service after editing. Restrict access at the proxy.
- On a trusted network, `TTS_WB_ALLOWED_HOST=*` accepts any hostname. This disables the hostname allowlist and retains Origin checks for writes. Keep the unauthenticated console off the public internet.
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

Set `TTS_WB_WETEXT_OFFLINE=1` in the local .env to restrict the optional CosyVoice WeText frontend to cached files. An incomplete cache may cause upstream text normalization to be skipped. Verify number pronunciation separately.

## Development and releases

With Rust and FFmpeg installed, run `cargo run --release --locked`. This source checkout uses the current directory or `TTS_WB_HOME` for data. It respects existing engine paths in `.env`. Developers and optional external adapters can use separate Python environments. To run managed mode from source, install uv as a build tool and build the matching runtime on the target OS using the commands below. Use `--lan` only on trusted networks or pass `--host IP --port PORT`.

The example uses `linux-x64`. For another platform, substitute `windows-x64`, `macos-arm64` or `macos-x64`. The first managed start downloads models.

```sh
uv run --no-config --no-project --managed-python --python 3.10 --with-requirements packaging/runtime-tools.txt -- python packaging/build_runtime.py --target linux-x64
cargo run --release --locked -- --managed
```

Windows builds bundle `python310.dll` and `python3.dll` from the same CPython installation. The build runs `check` to verify that the stable ABI library used by extensions such as `tokenizers` reaches the running interpreter. Installed builds need no system `PATH` changes.

After building the runtime, run `python tests/test_native_runtime.py` to test the worker with an empty `PATH`. On Windows the test uses Rust to build a temporary DLL in the engine’s `Library\bin` directory and checks that the worker loads it by name.

```sh
node --test tests/i18n.test.cjs
cargo fmt --check
cargo test --locked
cargo build --locked
python tests/test_collection.py
python tests/test_models.py
python tests/test_room_start.py
python tests/test_visitors.py
python tests/test_pets.py
python -m pip install numpy soundfile
python -m unittest discover -s tests -v
python tests/smoke.py
```

In GitHub Actions, select **Test**, **Build and verify installers**, or [Release Live Helper](.github/workflows/release-all.yml) and click **Run workflow**. Pushes and pull requests do not start workflows. For a release, select `main`. The workflow builds and checks all nine packages across four targets before publishing them with SHA256SUMS. Numeric versions have no `v` prefix. The default is a patch bump. Apply either `release:minor` or `release:major` to the merged pull request matching the selected commit to change the bump. CI uses simulated inference and tests real HTTP, FFmpeg, engine imports and installed services.

If only `native (macos-arm64)` was cancelled in the queue before any steps ran, [re-run that job in the same workflow run](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/re-run-workflows-and-jobs#re-running-a-specific-job). It requests `macos-26` by default and `macos-15` on attempt 2 of that run. Both images can face capacity delays. The other platforms' artifacts stay in the same run. Publication still requires all four targets. After a workflow change, start a new run on `main` to use the new commit.
