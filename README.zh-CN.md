# TTS Workbench · 音色工作台

[English](README.md) · **简体中文**

在浏览器里管理音色，录制或上传参考音频，合成中文语音并下载 WAV。Rust 服务负责控制台、音色、历史和本地推理进程。

## 安装后打开控制台

从 [GitHub Releases](https://github.com/sitekeeply/tts-workbench/releases/latest) 下载运行语音合成的电脑对应的安装包。

| 系统 | 文件 | 安装方式 |
| --- | --- | --- |
| Windows x64 | `*-windows-x64.msi` | 以管理员身份安装。安装器注册并启动 **TTSWorkbench** 系统服务，开机自启，无需桌面管理程序。 |
| Ubuntu 22.04 及以上 x64 | `*_amd64.deb` | 在使用 systemd 的主机上运行 `sudo apt install ./tts-workbench_*_amd64.deb`，服务开机自启。 |
| Linux x64 用户安装 | `*-linux-x64.tar.gz` | 解压，在 systemd 用户会话里以普通用户运行 `./install.sh`。 |
| macOS 苹果芯片或 Intel | `*-macos-arm64.tar.gz` 或 `*-macos-x64.tar.gz` | 解压，运行 `Install.command`，后台服务随用户登录启动。 |

**在安装机器的浏览器里打开 [http://127.0.0.1:7860](http://127.0.0.1:7860)。** 首次启动会在后台安装两个引擎，控制台会显示安装进度。安装提示消失后即可发起合成。使用 CPU 时，首次加载和预热可能还需几分钟，第一次请求会等待引擎就绪。

安装前可用发布页的 SHA256SUMS 校验安装包。当前工作流没有使用 Windows 发行者证书签名，也没有对 macOS 压缩包进行 Apple 公证。

安装包包含服务程序和 uv。首次运行需联网下载 Python 3.10、FFmpeg、独立的依赖环境、[Fun-CosyVoice3-0.5B](https://huggingface.co/FunAudioLLM/Fun-CosyVoice3-0.5B-2512) 和 [GPT-SoVITS v2ProPlus](https://huggingface.co/lj1995/GPT-SoVITS)。公开模型及语言资源约 7.5 GB，另需为依赖、缓存和生成音频留出空间。安装器会校验固定版本源码包和模型文件。默认使用公开样音和基础权重，发布包不含个人录音、训练数据或微调权重。请遵守上游项目和模型的使用条款。

Windows 和 Linux 检测到可用的 `nvidia-smi` 时会选择 CUDA 依赖。要强制使用 CPU，在 `.env` 中设置 `TTS_WB_DEVICE=cpu` 后重启服务。macOS 使用 CPU。安装失败时请查看 `runtime/install.log`，检查网络与磁盘空间后，在控制台点击「重试安装」继续下载。安装期间仍能打开控制台。

| 安装方式 | 数据所在目录 | 重启方式 |
| --- | --- | --- |
| Windows | `%ProgramData%\TTSWorkbench` | 管理员 PowerShell 运行 `Restart-Service TTSWorkbench` |
| DEB | `/var/lib/tts-workbench` | `sudo systemctl restart tts-workbench` |
| Linux 压缩包 | `~/.local/share/tts-workbench` | `systemctl --user restart tts-workbench` |
| macOS | `~/Library/Application Support/TTS Workbench` | `launchctl kickstart -k gui/$(id -u)/io.sitekeeply.tts-workbench` |

在上表对应目录中创建 `.env`，可参考 [.env.example](.env.example)。保存后重启服务，手动指定的路径优先。自行管理所有引擎与 FFmpeg 时，可以设置 `TTS_WB_INSTALL_ENGINES=0` 关闭自动安装。迁移前备份 `data/` 和 `.env`，仅授权可信人员访问这些文件。

## 音色与生成历史

- 在「我的音色」中新建或编辑，选择引擎、参考音频、语速和情绪指令或采样参数。请使用有权使用的录音。GPT 的参考文字要与录音一致。可信的自定义 `.ckpt` 和 `.pth` 放到 `data/weights/`，界面只填文件名。
- 单次上传最多 24 MiB，保留前 120 秒并转为 16 kHz 单声道 WAV。直接录音需要 localhost 或受信任的 HTTPS。引擎预加载开关会自动保存，预热音频不写入历史。内存有限时，可以在「引擎设置」关闭一个或两个引擎的预加载，重启后改为按需加载。
- 输入 1 至 1000 字，点击「生成试听」。界面显示最近 50 条生成记录。删除单条会一起删除主机上的对应 WAV。「清空全部」也会删除 50 条以外的记录和 WAV，已下载的副本和参考音频不受影响。

## 一键导出音色 API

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

**访问权限。** 拿到链接的人就能使用这个音色。建议用 POST，避免文本进入 URL。跨网络访问请使用 HTTPS，代理日志应隐藏查询参数，切勿把密钥贴进代码或工单。控制台及管理接口没有登录验证，只适合本机或可信局域网。请勿将整个端口映射到公网。对外提供调用时，代理只转发 `/api/tts/*`，另加访问控制和限流，管理接口保持私有。通过 localhost 导出的链接只能在同一台电脑调用。局域网使用时，将 `TTS_WB_HOST` 设成主机局域网 IP，重启服务后通过该 IP 打开控制台再导出。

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
cargo fmt --check
cargo test --locked
cargo build --locked
python -m pip install numpy soundfile
python -m unittest discover -s tests -v
python tests/smoke.py
```

[GitHub Actions](.github/workflows/release-all.yml) 会核对 `main` 的推送提交是否对应一个已合并 PR。直接推送不发版。版本号不加 `v` 前缀，默认递增补丁版本。PR 可选 `release:minor` 或 `release:major`，两者不可同时使用。也可在 `main` 手动触发发布或重试。四个平台的构建和安装检查通过后，才会发布包含五个安装包和 SHA256SUMS 的 GitHub Release。持续集成使用真实 HTTP、FFmpeg、引擎导入与服务安装测试，推理使用模拟模型，避免每次构建重复下载全部权重。
