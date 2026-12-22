# 直播助手 · 音色工作台

[英文版](README.md) · **简体中文**

本项目采用 [MIT + NO CLAUDE 许可证（MITNC-1.0）](https://github.com/sitekeeply/live-helper/blob/main/LICENSE)。

在浏览器里录制或上传参考音频，保存音色参数，合成中文语音，也可以为每个音色导出可直接调用的语音合成地址。音色和生成历史保存在运行服务的主机上。

## 按平台部署

从[最新发布页](https://github.com/sitekeeply/live-helper/releases/latest)下载**运行语音合成的主机**对应的安装包和校验文件 `SHA256SUMS`。以下命令以 `0.0.1` 为例，请在下载目录执行。安装其他版本时，将文件名中的版本号替换为实际版本号。

| 主机平台 | 0.0.1 安装包 | 自动启动方式 |
| --- | --- | --- |
| Windows x64 | `live-helper-0.0.1-windows-x64.msi` | 系统服务，开机启动 |
| Ubuntu 22.04 及以上 x64 | `live-helper_0.0.1_amd64.deb` | 系统服务，开机启动 |
| Linux x64，当前用户安装 | `live-helper-0.0.1-linux-x64.tar.gz` | 用户服务，登录启动 |
| 苹果芯片的 Mac | `live-helper-0.0.1-macos-arm64.tar.gz` | 登录启动 |
| 英特尔芯片的 Mac | `live-helper-0.0.1-macos-x64.tar.gz` | 登录启动 |

**安装后，在主机浏览器中打开 [http://127.0.0.1:7860](http://127.0.0.1:7860)。** 两个引擎在后台下载，期间就能访问控制台。工作台按浏览器语言偏好顺序选用中文或英文，均不匹配时默认英文。修改语言偏好后刷新页面即可。界面语言不会改变音色参数，也不会翻译输入的文字。

安装前请用同一版本的校验文件核对安装包。当前 Windows 安装包未使用发布者证书签名，苹果系统的压缩包未经公证。升级前请备份下文对应数据目录中的 `data/` 和 `.env`。服务名和数据目录沿用旧版名称，方便原地升级。同一台主机选一种部署方式即可，避免端口冲突。

### Windows x64 系统服务

在下载目录以管理员身份打开 PowerShell。先核对以下两条命令输出的校验值，一致后再安装。

```powershell
$package = "live-helper-0.0.1-windows-x64.msi"
Get-FileHash -Algorithm SHA256 -LiteralPath $package
Select-String -SimpleMatch $package -Path .\SHA256SUMS
```

双击安装包，或执行下列命令。安装程序会注册并启动 `TTSWorkbench` 服务，以 `LocalService` 账户运行，无需桌面管理程序。

```powershell
Start-Process msiexec.exe -ArgumentList "/i `"$package`" /passive /norestart" -Wait
Get-Service -Name TTSWorkbench
Start-Process "http://127.0.0.1:7860"
```

数据目录为 `%ProgramData%\TTSWorkbench`。升级时直接运行新的安装包。修改配置后，在管理员 PowerShell 中运行 `Restart-Service -Name TTSWorkbench` 重启服务。

### Ubuntu 22.04 及以上 x64 系统服务

适合使用 systemd 的服务器，无需用户登录即可启动。安装时需要管理员权限。

```sh
pkg=live-helper_0.0.1_amd64.deb
grep -F "  $pkg" SHA256SUMS | sha256sum -c - &&
  sudo apt install "./$pkg"
systemctl status tts-workbench.service --no-pager
```

数据目录为 `/var/lib/tts-workbench`。修改配置后，运行 `sudo systemctl restart tts-workbench.service` 重启服务。升级时用相同命令安装新版软件包。若要覆盖**同一版本号**的旧包，请执行 `sudo apt install --reinstall "./$pkg"`。运行 `sudo journalctl -u tts-workbench.service -n 50 --no-pager` 可查看最近的服务日志。

### Linux x64 当前用户安装

需要 glibc 2.35 或更新版本，以及已启动的 systemd 用户会话。请使用普通用户执行，不要加 `sudo`。

```sh
dir=live-helper-0.0.1-linux-x64
grep -F "  $dir.tar.gz" SHA256SUMS | sha256sum -c - &&
  tar -xzf "$dir.tar.gz" &&
  "./$dir/install.sh"
systemctl --user status tts-workbench.service --no-pager
```

数据目录为 `~/.local/share/tts-workbench`。升级时解压新包，使用同一用户运行其中的 `install.sh`。修改配置后，运行 `systemctl --user restart tts-workbench.service` 重启服务。

### 苹果芯片的 Mac

使用 M 系列芯片的机型请选择 `arm64` 压缩包。登录桌面后，在终端中执行以下命令。

```sh
dir=live-helper-0.0.1-macos-arm64
grep -F "  $dir.tar.gz" SHA256SUMS | shasum -a 256 -c - &&
  tar -xzf "$dir.tar.gz" &&
  "./$dir/Install.command"
```

### 英特尔芯片的 Mac

请选择 `x64` 压缩包。登录桌面后，在终端中执行以下命令。

```sh
dir=live-helper-0.0.1-macos-x64
grep -F "  $dir.tar.gz" SHA256SUMS | shasum -a 256 -c - &&
  tar -xzf "$dir.tar.gz" &&
  "./$dir/Install.command"
```

**两种芯片的机型使用相同的管理方式。** 安装脚本为当前用户注册登录启动项，请勿使用 `sudo`。数据目录为 `~/Library/Application Support/TTS Workbench`。升级时用同一用户运行新包中的 `Install.command`。以下两条命令分别用于查看状态和重启服务。

```sh
launchctl print "gui/$(id -u)/io.sitekeeply.tts-workbench"
launchctl kickstart -k "gui/$(id -u)/io.sitekeeply.tts-workbench"
```

### 访问远程服务器

如果服务器支持 SSH，可以保留默认的本机监听地址。在自己的电脑上将 `user@server` 替换为实际登录账户和服务器地址，运行以下命令并保持连接。

```sh
ssh -N -L 127.0.0.1:17860:127.0.0.1:7860 user@server
```

在自己的电脑上打开 [http://127.0.0.1:17860](http://127.0.0.1:17860)。通过该地址导出的链接也需要保持隧道连接才能调用。

## 首次启动与配置

安装包包含服务程序和 uv。首次启动需要联网安装 Python 3.10、FFmpeg、独立的依赖环境、[Fun-CosyVoice3-0.5B](https://huggingface.co/FunAudioLLM/Fun-CosyVoice3-0.5B-2512) 和 [GPT-SoVITS v2ProPlus](https://huggingface.co/lj1995/GPT-SoVITS)。公开模型及语言资源约占 7.5 GB，另需为依赖、缓存和音频留出空间。安装器会校验固定版本的源码包和模型文件。默认音色使用公开样音和基础权重，发布包不含个人录音、私有训练数据或微调权重。请遵守上游项目和模型的使用条款。

安装提示消失后即可发起合成。使用处理器推理时，首次加载和预热模型可能还需几分钟。如果安装失败，请检查网络、磁盘空间和数据目录中的 `runtime/install.log`，再点击「重试安装」。

如需调整配置，可参考[配置示例](.env.example)，在数据目录中创建 `.env`，修改后重启服务。请限制该目录的访问权限，并确保服务账户能读取指定的外部文件。

- Windows 和 Linux 通过 `nvidia-smi` 检测到可用的英伟达显卡时会选择 CUDA 依赖。设置 `TTS_WB_DEVICE=cpu` 可强制使用处理器推理。苹果系统默认使用处理器推理。
- `TTS_WB_HOST` 和 `TTS_WB_PORT` 默认为 `127.0.0.1` 和 `7860`。在可信局域网使用时，将监听地址改为主机的局域网地址，重启后通过该地址打开控制台再导出链接。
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

拿到链接的人就能使用这个音色。建议用 POST，避免文本进入 URL。跨网络访问请使用 HTTPS，代理日志应隐藏查询参数，切勿把密钥贴进代码或工单。控制台及管理接口没有登录验证，只适合本机或可信局域网。请勿将整个端口映射到公网。对外提供调用时，代理只转发 `/api/tts/*`，另加访问控制和限流，管理接口保持私有。通过 localhost 导出的链接只能在同一台电脑调用。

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
