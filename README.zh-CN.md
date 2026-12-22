# 直播助手 · 音色工作台

[英文版](README.md) · **简体中文**

本项目采用 [MIT + NO CLAUDE 许可证（MITNC-1.0）](https://github.com/sitekeeply/live-helper/blob/main/LICENSE)。

在浏览器里录制或上传参考音频，保存音色参数，合成中文语音，也可以为每个音色导出可直接调用的语音合成地址。音色和生成历史保存在运行服务的主机上。

## 安装

### Windows x64

从[最新发布页](https://github.com/sitekeeply/live-helper/releases/latest)下载 `.msi` 安装包，双击安装。

### macOS（苹果芯片和 Intel）

```sh
brew tap sitekeeply/tap
brew trust --cask sitekeeply/tap/live-helper
brew install --cask sitekeeply/tap/live-helper
```

### Ubuntu 22.04 及以上（x64）

从[最新发布页](https://github.com/sitekeeply/live-helper/releases/latest)下载 `.deb` 安装包，在下载目录执行：

```sh
sudo apt install ./live-helper_*_amd64.deb
```

**安装后，在这台电脑上打开 [http://127.0.0.1:7860](http://127.0.0.1:7860)。** 两个语音引擎会在后台自动安装。模型和语言资源约 7.5 GB，安装提示消失后即可合成语音。

<details>
<summary>其他 Linux 安装方式、数据目录与服务管理</summary>

Linux x64 也可以只为当前用户安装。下载 `linux-x64.tar.gz` 压缩包，解压后在包内运行 `./install.sh`。需要 glibc 2.35 或更新版本和 systemd 用户会话。每台主机选择一种安装方式即可。

| 平台 | 发布包示例（0.0.1） | 数据目录 |
| --- | --- | --- |
| Windows x64 | `live-helper-0.0.1-windows-x64.msi` | `%ProgramData%\TTSWorkbench` |
| 苹果芯片的 Mac | `live-helper-0.0.1-macos-arm64.tar.gz` | `~/Library/Application Support/TTS Workbench` |
| 英特尔芯片的 Mac | `live-helper-0.0.1-macos-x64.tar.gz` | `~/Library/Application Support/TTS Workbench` |
| Ubuntu x64 | `live-helper_0.0.1_amd64.deb` | `/var/lib/tts-workbench` |
| Linux x64 当前用户 | `live-helper-0.0.1-linux-x64.tar.gz` | `~/.local/share/tts-workbench` |

Windows 和 Ubuntu 的系统服务开机启动。macOS 和 Linux 用户服务登录后启动。升级前请备份数据目录中的 `data/` 和 `.env`。修改配置后，用对应命令重启服务。

- Windows 管理员 PowerShell 执行 `Restart-Service -Name TTSWorkbench`
- macOS 执行 `launchctl kickstart -k "gui/$(id -u)/io.sitekeeply.tts-workbench"`
- Ubuntu 系统服务执行 `sudo systemctl restart tts-workbench.service`
- Linux 用户服务执行 `systemctl --user restart tts-workbench.service`

</details>

## 首次启动与配置

安装包包含服务程序和 uv。首次启动会联网安装 Python 3.10、FFmpeg、独立的依赖环境、[Fun-CosyVoice3-0.5B](https://huggingface.co/FunAudioLLM/Fun-CosyVoice3-0.5B-2512) 和 [GPT-SoVITS v2ProPlus](https://huggingface.co/lj1995/GPT-SoVITS)，并校验固定版本的源码包和模型文件。请为依赖、缓存和音频留出空间。默认音色使用公开样音和基础权重，发布包不含个人录音、私有训练数据或微调权重。请遵守上游项目和模型的使用条款。

使用处理器推理时，首次加载和预热模型可能还需几分钟。如果安装失败，请检查网络、磁盘空间和数据目录中的 `runtime/install.log`，再点击「重试安装」。

工作台按浏览器语言偏好顺序选用中文或英文，均不匹配时默认英文。修改偏好后刷新页面即可。界面语言不会改变音色参数，也不会翻译输入的文字。

如需调整配置，可参考[配置示例](.env.example)，在数据目录中创建 `.env`，修改后重启服务。请限制该目录的访问权限，并确保服务账户能读取指定的外部文件。

- Windows 和 Linux 通过 `nvidia-smi` 检测到可用的英伟达显卡时会选择 CUDA 依赖。设置 `TTS_WB_DEVICE=cpu` 可强制使用处理器推理。苹果系统默认使用处理器推理。
- 默认监听 `127.0.0.1:7860`。在可信局域网内，将 `TTS_WB_HOST` 设为主机的局域网 IP，重启服务后打开 `http://主机IP:7860` 即可使用控制台并导出链接。可通过 `TTS_WB_PORT` 修改端口。
- 使用内网反向代理时，设置 `TTS_WB_ALLOWED_HOST=voice.example.com,tts.example.com`，多个域名用英文逗号分隔，不含协议和端口。代理需保留原始 `Host`（含非默认端口）及 `Origin`，并限制访问范围。修改后重启服务。
- 手动指定的引擎路径优先。自行管理全部引擎和 FFmpeg 时，可设置 `TTS_WB_INSTALL_ENGINES=0` 关闭自动安装。

## 音色与生成历史

- 在「我的音色」中新建或编辑，选择引擎、参考音频、语速和情绪指令或采样参数。请使用有权使用的录音。GPT 的参考文字要与录音一致。可信的自定义 `.ckpt` 和 `.pth` 放到 `data/weights/`，界面只填文件名。
- 单次上传最多 24 MiB，保留前 120 秒并转为 16 kHz 单声道 WAV。直接录音需要 localhost 或受信任的 HTTPS。引擎预加载开关会自动保存，预热音频不写入历史。内存有限时，可以在「引擎设置」关闭一个或两个引擎的预加载，重启后改为按需加载。
- 输入 1 至 1000 字，点击「生成试听」。界面显示最近 50 条生成记录。删除单条会一起删除主机上的对应 WAV。「清空全部」也会删除 50 条以外的记录和 WAV，已下载的副本和参考音频不受影响。

## 一键导出合成接口

1. 点击已保存音色旁的 **复制 API**，即可生成并复制一条永久有效的新地址。需要限时使用时，先点右侧箭头，选择时长或指定本地到期时间，再点「生成并复制」。点箭头也能管理和撤销已有链接，不会新建密钥。
2. 完整地址含 `?apikey=…`，只在本次导出时显示，请妥善保存。服务端只保存密钥摘要。
3. 调用时只传 `text`，直接返回 `audio/wav`。以下示例假设已将完整地址存入环境变量 `TTS_URL`，两种请求任选一种。

```sh
curl --fail --silent --show-error "$TTS_URL" \
  -H 'Content-Type: application/json' --data '{"text":"你好，欢迎收听。"}' -o speech.wav

curl --fail --silent --show-error --get "$TTS_URL" \
  --data-urlencode 'text=你好，欢迎收听。' -o speech.wav
```

在 PowerShell 中，将完整地址存入 `$env:TTS_URL` 后调用。

```powershell
$body = [Text.Encoding]::UTF8.GetBytes('{"text":"你好，欢迎收听。"}')
Invoke-WebRequest -Uri $env:TTS_URL -Method Post -ContentType "application/json" -Body $body -OutFile speech.wav
```

每个音色最多同时保留 100 条有效链接，可撤销不用的链接释放名额。限时链接最长可设为 10 年。

每条链接固定导出时已保存的参数。后续编辑音色不改变旧链接，请保留相应的引擎、参考音频和权重文件。可单独「撤销」某条链接，删除音色会撤销其全部链接。密钥无效或过期返回 `401`，已有任务正在生成返回 `409`，引擎不可用返回 `503`。API 使用临时 WAV，不把调用文本和音频写入网页历史。

### 访问权限

拿到链接的人就能使用这个音色。建议用 POST，避免文本进入 URL。跨网络访问请使用 HTTPS，代理日志应隐藏查询参数，切勿把密钥贴进代码或工单。控制台及管理接口没有登录验证，只适合本机或可信局域网。对外仅通过代理开放 `/api/tts/*`，并设置访问控制和限流。通过 localhost 导出的链接只能在同一台电脑调用。

## 接入新引擎

将 `TTS_WB_ENGINES` 设为本地 JSON 文件的绝对路径。每个引擎有唯一 ID 和启动命令参数数组，修改后重启服务。命令以服务账户权限执行，请只允许管理员修改配置和程序。[示例适配器](examples/system_voice.py) 使用 Python 3 和 macOS 的 `say` 或 eSpeak NG。

```json
[
  {
    "id": "system",
    "name": "系统语音",
    "command": ["/usr/bin/python3", "/opt/voices/system_voice.py"],
    "requires_reference": false
  }
]
```

工作进程按需启动，通过标准输入输出逐行收发 UTF-8 JSON，每次回复后立即刷新。日志写入标准错误。启动完成后输出 `{"loaded":true}`。每次任务包含 `text`、`out`、`ref`（本机文件路径或 null）、`ref_text`、`instruct`、`speed`、`temperature`、`top_p`、`repetition_penalty`。生成 RIFF/WAVE 文件写到 `out`，成功回复 `{"ok":true}`，失败回复 `{"ok":false}`，然后等待下一条任务。请在接入前确认第三方引擎如何处理文本和音频。

## 开发与发版

安装 Rust 和 FFmpeg 后，运行 `cargo run --release --locked`。源码模式默认读取当前目录的 `.env` 和已有引擎配置，可通过 `TTS_WB_HOME` 指定 `data/` 的父目录。如需自动安装两个默认引擎，先安装 uv，再运行 `cargo run --release --locked -- --managed`。仅在可信网络使用 `--lan`，也可传入 `--host IP --port PORT`。

```sh
node --test tests/i18n.test.cjs
cargo fmt --check
cargo test --locked
cargo build --locked
python -m pip install numpy soundfile
python -m unittest discover -s tests -v
python tests/smoke.py
```

在 GitHub 的「操作」页面选择工作流并手动运行。测试、安装包构建和[正式发布](.github/workflows/release-all.yml)可分别启动。推送代码或合并拉取请求不会自动运行。正式发布时选择 `main`，工作流会构建并验证五个安装包，再发布安装包和校验文件。版本号不带 `v` 前缀，默认递增补丁版本。当前提交对应的已合并拉取请求可通过 `release:minor` 或 `release:major` 指定版本增幅，不能同时使用两个标签。
