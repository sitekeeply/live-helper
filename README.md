# 音色工作台（TTS Voice Workbench）

本地双引擎 TTS 工作台：CosyVoice3（通畅、带情绪指令）+ GPT-SoVITS（微调音色，最像本人）。
多组音色档案常驻切换，模型只加载一次；浏览器里输入文字即可试听、下载，支持网页录音/上传参考音频新建音色。

## 功能

- 音色档案：新建、编辑、删除；每组记录引擎、参考音频、情绪指令、语速及采样参数（GPT 还可指定权重路径）
- 试听控制台：输入文字、选音色、选情绪预设（亲切/开心/安慰/认真/兴奋），生成后播放/下载，带历史记录
- 模型常驻：CosyVoice 与 GPT-SoVITS 启动时预加载（可关），参考音频特征缓存，切换音色不重载模型
- GPT 常驻 worker 进程，崩溃自动重启；生成串行锁防显存打爆
- 网页录音（需 https 域名或 localhost）+ 上传音频兜底

## 架构

```
浏览器 ── http://<host>:7860 ── FastAPI (app.py, CosyVoice venv)
                                   ├─ CosyVoice3 常驻（同进程，参考特征缓存）
                                   └─ GPT-SoVITS 常驻 worker 子进程 (gpt_worker.py, GPT venv)
                                        stdin/stdout 一行一个 JSON job
```

显存参考（RTX 4070 12GB）：CosyVoice 约 3.8GB，GPT 约 1.8GB，合计约 5.6GB。
GPT 多套权重默认只常驻一套，档案指定不同权重时在 worker 内切换加载（约数秒）；
要同时常驻多套需多开 worker，每套约多占 1.8GB。

## 部署

前置：已分别部署好 CosyVoice3 与 GPT-SoVITS（含各自 venv 与模型权重），有 NVIDIA GPU。

```bash
cp config.example.env .env   # 按实际路径改
set -a; source .env; set +a
$COSYVOICE_PYTHON app.py    # 默认 http://0.0.0.0:7860
```

systemd 示例见 `tts-workbench.service.example`，改好路径后放到 `/etc/systemd/system/`。

依赖：工作台本体只用 CosyVoice venv 里已有的 fastapi/uvicorn/torch/torchaudio；
GPT worker 用 GPT-SoVITS venv。`requirements.txt` 仅列工作台直接依赖，引擎依赖按各自项目安装。

## 配置

全部走环境变量，见 `config.example.env`。音色档案存在 `data/voices.json`
（首次启动按预置生成），格式参考 `voices.example.json`；历史在 `data/history.json`，
生成音频在 `data/outputs/`，上传/录制的参考音频在 `data/refs/`。`data/` 不入仓。

预加载开关在页面顶部，也可改 `data/settings.json` 的 `preload_cosy` / `preload_gpt`。

## 反向代理

后端单端口 http，页面与接口全是相对路径，按域名根路径反代即可：

```nginx
location / {
    proxy_pass http://127.0.0.1:7860;
    proxy_read_timeout 180s;      # 冷启动首句/长文本生成较慢
    client_max_body_size 50m;     # 上传参考音频
}
```

挂 https 域名后网页录音（麦克风）可用；http 直连局域网地址时浏览器会拦麦克风，
可用上传文件代替。注意：工作台无登录口令，反代到公网前请自行加访问控制。

## 目录

```
app.py            FastAPI 后端（CosyVoice 常驻 + GPT worker 管理）
gpt_worker.py     GPT-SoVITS 常驻 worker（也兼容单次 job.json 模式）
static/index.html 单页前端（原生 HTML/CSS/JS，无构建）
data/             运行时数据（不入仓）
```
