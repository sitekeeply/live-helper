mod collection;
mod data;
mod engine;
mod links;
mod managed;
mod models;
#[cfg(windows)]
mod service;

const VERSION: &str = match option_env!("TTS_WB_RELEASE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{HeaderMap, StatusCode, Uri},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::Local;
use data::*;
use engine::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    env,
    io::Write,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    process::Command,
    sync::{Mutex as AsyncMutex, Semaphore},
};
use tower_http::services::ServeFile;
type App = Arc<Inner>;
struct Inner {
    models: models::Models,
    collector: collection::Collector,
    paths: Paths,
    setup: managed::Setup,
    db: Mutex<Db>,
    engines: Vec<Engine>,
    gen: Arc<Semaphore>,
    uploads: Arc<Semaphore>,
    compute: AsyncMutex<()>,
    since: Instant,
}
impl Inner {
    fn engine(&self, k: &str) -> R<&Engine> {
        self.engines
            .iter()
            .find(|e| e.id() == k)
            .ok_or_else(|| bad("音色引擎未配置"))
    }
    fn validate_voice(&self, voice: &Voice) -> R<()> {
        self.engine(&voice.engine)?;
        voice
            .validate()
            .map_err(|_| bad("音色名称、引擎或参数无效"))
    }
}
#[derive(Debug)]
struct Fault(StatusCode, &'static str);
impl IntoResponse for Fault {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"detail":self.1}))).into_response()
    }
}
type R<T> = Result<T, Fault>;
fn bad(s: &'static str) -> Fault {
    Fault(StatusCode::BAD_REQUEST, s)
}
fn internal() -> Fault {
    Fault(StatusCode::INTERNAL_SERVER_ERROR, "本地存储操作失败")
}
fn missing() -> Fault {
    Fault(StatusCode::NOT_FOUND, "文件不存在")
}
fn valid_wav(p: &std::path::Path) -> bool {
    use std::io::Read;
    let mut h = [0; 12];
    std::fs::File::open(p)
        .and_then(|mut f| f.read_exact(&mut h))
        .is_ok()
        && &h[..4] == b"RIFF"
        && &h[8..12] == b"WAVE"
        && std::fs::metadata(p).is_ok_and(|m| m.len() > 44)
}
fn schedule_warm(a: App) {
    if a.setup.status().is_some() {
        return;
    }
    let settings = a.db.lock().unwrap().settings.clone();
    tokio::spawn(async move {
        for (kind, enabled) in [
            ("cosyvoice", settings.preload_cosy),
            ("gpt-sovits", settings.preload_gpt),
        ] {
            let Ok(e) = a.engine(kind) else { continue };
            if !enabled || e.status().label == "就绪" || !e.begin_warm() {
                continue;
            }
            let _compute = a.compute.lock().await;
            if e.status().label != "就绪" && e.load().await.is_ok() {
                let vs = a.db.lock().unwrap().voices.clone();
                let available: Vec<_> = vs
                    .iter()
                    .filter(|v| v.engine == kind && a.paths.resolve_ref(&v.reference).is_some())
                    .collect();
                if let Some(v) = available.first() {
                    if let Ok(dir) = tempfile::tempdir_in(&a.paths.data) {
                        let out = dir.path().join("warm.wav");
                        if let Ok(j) = e.job(v, &a.paths, "你好，模型预热。", "", &out) {
                            e.label("预热中");
                            if e.run(&j, true).await.is_ok() {
                                if !valid_wav(&out) {
                                    e.label("预热失败，未生成有效音频")
                                } else if kind == "cosyvoice" {
                                    for v in available {
                                        let mut instructions =
                                            EMOTIONS.iter().map(|x| x.1).collect::<Vec<_>>();
                                        if !v.instruct.is_empty() {
                                            instructions.push(&v.instruct)
                                        }
                                        instructions.sort_unstable();
                                        instructions.dedup();
                                        for ins in instructions {
                                            if let Some(r) = a.paths.resolve_ref(&v.reference) {
                                                let _=e.run(&json!({"cmd":"cache","ref":r,"instruct":ins}),false).await;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    e.label("已加载，待配置参考音频预热")
                }
            }
            e.finish_warm();
        }
    });
}
async fn status(State(a): State<App>) -> Json<Value> {
    let c = a.engines[0].status();
    let g = a.engines[1].status();
    let engines = a.engines.iter().map(Engine::info).collect::<Vec<_>>();
    let install = a.setup.status();
    Json(json!({
        "version": VERSION, "install": install, "engines": engines,
        "cosy": c.label, "gpt": g.label, "cosy_ready_s": c.ready_s, "gpt_ready_s": g.ready_s,
        "busy": a.gen.available_permits() == 0, "cached_refs": c.cached, "gpt_weights": g.weights,
        "emotions": EMOTIONS.iter().map(|e| e.0).collect::<Vec<_>>(),
        "settings": a.db.lock().unwrap().settings,
        "uptime_s": a.since.elapsed().as_secs()
    }))
}
async fn retry_install(State(a): State<App>) -> R<Json<Value>> {
    if !managed::Setup::retry(a) {
        return Err(Fault(StatusCode::CONFLICT, "当前没有失败的安装任务"));
    }
    Ok(Json(json!({"ok":true})))
}
async fn settings(
    State(a): State<App>,
    Json(patch): Json<HashMap<String, bool>>,
) -> R<Json<Settings>> {
    let s = {
        let mut db = a.db.lock().unwrap();
        let mut s = db.settings.clone();
        if let Some(x) = patch.get("preload_cosy") {
            s.preload_cosy = *x
        }
        if let Some(x) = patch.get("preload_gpt") {
            s.preload_gpt = *x
        }
        save(&a.paths.data, "settings.json", &s).map_err(|_| internal())?;
        db.settings = s.clone();
        s
    };
    schedule_warm(a);
    Ok(Json(s))
}
async fn voices(State(a): State<App>) -> Json<Vec<Voice>> {
    Json(a.db.lock().unwrap().voices.clone())
}
async fn voice_save(State(a): State<App>, Json(mut v): Json<Voice>) -> R<Json<Voice>> {
    if v.id.is_empty() {
        v.id = id()
    }
    v.name = v.name.trim().into();
    a.validate_voice(&v)?;
    if !v.reference.is_empty()
        && a.paths.resolve_ref(&v.reference).is_none()
        && !["default-cosy", "default-gpt", "builtin-cosy"].contains(&v.reference.as_str())
    {
        return Err(bad("请选择已配置或已上传的参考音频"));
    }
    if (!v.gpt_weights.is_empty() && a.paths.weight(&v.gpt_weights, "gpt").is_none())
        || (!v.vits_weights.is_empty() && a.paths.weight(&v.vits_weights, "vits").is_none())
    {
        return Err(bad("请选择可信权重目录中的文件名"));
    }
    {
        let mut db = a.db.lock().unwrap();
        let mut vs = db.voices.clone();
        if vs.len() >= 500 && !vs.iter().any(|x| x.id == v.id) {
            return Err(bad("音色数量已达上限"));
        }
        vs.retain(|x| x.id != v.id);
        vs.push(v.clone());
        save(&a.paths.data, "voices.json", &vs).map_err(|_| internal())?;
        db.voices = vs
    }
    a.models.voice_changed(&v.id);
    schedule_warm(a);
    Ok(Json(v))
}
async fn voice_delete(State(a): State<App>, Path(k): Path<String>) -> R<Json<Value>> {
    let mut db = a.db.lock().unwrap();
    let mut vs = db.voices.clone();
    vs.retain(|v| v.id != k);
    links::remove(&mut db, &a.paths, &k, None)?;
    save(&a.paths.data, "voices.json", &vs).map_err(|_| internal())?;
    db.voices = vs;
    drop(db);
    a.models.voice_changed(&k);
    Ok(Json(json!({"ok":true})))
}
async fn refs(State(a): State<App>) -> Json<Vec<Value>> {
    Json(a.paths.ref_list())
}
async fn history(State(a): State<App>) -> impl IntoResponse {
    let db = a.db.lock().unwrap();
    (
        [
            ("x-history-total", db.history.len().to_string()),
            ("etag", format!("\"{}\"", db.history_version)),
        ],
        Json(db.history.iter().take(50).cloned().collect::<Vec<_>>()),
    )
}
async fn delete_history(State(a): State<App>, Path(file): Path<String>) -> R<Json<Value>> {
    if !wavname(&file) {
        return Err(bad("无效的音频文件名"));
    }
    remove_history(a, Some(file), None).await
}
async fn clear_history(State(a): State<App>, headers: HeaderMap) -> R<Json<Value>> {
    // A different LAN client may have generated a clip while the dialog was open.
    let expected = headers.get("if-match").cloned();
    remove_history(a, None, expected).await
}
async fn remove_history(
    a: App,
    file: Option<String>,
    expected: Option<axum::http::HeaderValue>,
) -> R<Json<Value>> {
    tokio::task::spawn_blocking(move || {
        let mut db = a.db.lock().unwrap();
        if expected.is_some_and(|tag| tag != format!("\"{}\"", db.history_version)) {
            return Err(Fault(
                StatusCode::PRECONDITION_FAILED,
                "生成历史已变更，未清空。请核对后重试。",
            ));
        }
        let count = db.delete_history(&a.paths, file.as_deref()).map_err(|_| {
            Fault(
                StatusCode::INTERNAL_SERVER_ERROR,
                "删除未完成，请检查存储权限及音频是否被用作参考。",
            )
        })?;
        if count == 0 && file.is_some() {
            return Err(Fault(StatusCode::NOT_FOUND, "该记录已不存在"));
        }
        Ok(Json(json!({"ok":true,"deleted":count})))
    })
    .await
    .map_err(|_| internal())?
}
async fn file(p: PathBuf, req: Request) -> R<Response> {
    Ok(ServeFile::new(p)
        .try_call(req)
        .await
        .map_err(|_| missing())?
        .into_response())
}
async fn output(State(a): State<App>, Path(n): Path<String>, req: Request) -> R<Response> {
    file(a.paths.audio_out(&n).ok_or_else(missing)?, req).await
}
#[derive(Deserialize)]
struct RefQuery {
    path: String,
}
async fn ref_file(State(a): State<App>, Query(q): Query<RefQuery>, req: Request) -> R<Response> {
    file(a.paths.resolve_ref(&q.path).ok_or_else(missing)?, req).await
}
#[derive(Deserialize)]
struct Generate {
    text: String,
    voice_id: String,
    #[serde(default)]
    emotion: String,
}
async fn generate(State(a): State<App>, Json(g): Json<Generate>) -> R<Response> {
    if g.emotion.chars().count() > 50 {
        return Err(bad("情绪无效"));
    }
    let v =
        a.db.lock()
            .unwrap()
            .voices
            .iter()
            .find(|v| v.id == g.voice_id)
            .cloned()
            .ok_or_else(|| bad("音色不存在"))?;
    synthesize(a, v, g.text, Some(g.emotion)).await
}

// Browser generations are added to history. A capability URL returns the WAV
// directly and keeps both the text and the temporary output out of history.
async fn synthesize(
    a: App,
    v: Voice,
    text: String,
    browser_emotion: Option<String>,
) -> R<Response> {
    if matches!(v.engine.as_str(), "cosyvoice" | "gpt-sovits") && a.setup.status().is_some() {
        return Err(Fault(
            StatusCode::SERVICE_UNAVAILABLE,
            "内置引擎尚未安装完成，请查看安装进度",
        ));
    }
    let txt = text.trim().to_owned();
    if txt.is_empty() || txt.chars().count() > 1000 {
        return Err(bad("请输入 1 至 1000 字"));
    }
    let permit = a
        .gen
        .clone()
        .try_acquire_owned()
        .map_err(|_| Fault(StatusCode::CONFLICT, "正在生成上一条，请稍候"))?;
    let fname = format!(
        "{}-{}.wav",
        Local::now().format("%Y%m%d-%H%M%S"),
        &id()[..10]
    );
    let dir = tempfile::tempdir_in(&a.paths.data).map_err(|_| internal())?;
    let tmp = dir.path().join("clip.wav");
    let job = a
        .engine(&v.engine)?
        .job(
            &v,
            &a.paths,
            &txt,
            browser_emotion.as_deref().unwrap_or_default(),
            &tmp,
        )
        .map_err(|_| bad("请先配置参考音频和可信权重"))?;
    tokio::spawn(async move {
        let _permit = permit;
        let t = Instant::now();
        let _keep = dir;
        let _c = a.compute.lock().await;
        let e = a.engine(&v.engine)?;
        let r = e.run(&job, true).await.map_err(|_| {
            Fault(
                StatusCode::SERVICE_UNAVAILABLE,
                "本机语音引擎未就绪或推理失败，请检查配置",
            )
        })?;
        if !valid_wav(&tmp) {
            e.label("生成失败：无有效音频");
            return Err(Fault(StatusCode::BAD_GATEWAY, "语音引擎未生成有效音频"));
        }
        let Some(emotion) = browser_emotion else {
            let wav = tokio::fs::read(&tmp).await.map_err(|_| internal())?;
            return Ok((
                [
                    ("content-type", "audio/wav"),
                    ("content-disposition", "inline; filename=\"speech.wav\""),
                ],
                wav,
            )
                .into_response());
        };
        std::fs::rename(&tmp, a.paths.outputs.join(&fname)).map_err(|_| internal())?;
        let item = Item {
            file: fname,
            text: txt,
            voice_id: v.id,
            voice: v.name,
            emotion,
            time: Local::now().format("%m-%d %H:%M").to_string(),
            gen_s: (t.elapsed().as_secs_f64() * 10.).round() / 10.,
            switch_s: r["switch_s"].as_f64(),
        };
        let mut db = a.db.lock().unwrap();
        db.history.insert(0, item.clone());
        if save(&a.paths.data, "history.json", &db.history).is_err() {
            db.history.remove(0);
            let _ = std::fs::remove_file(a.paths.outputs.join(&item.file));
            return Err(internal());
        }
        db.history_version = id();
        Ok(Json(item).into_response())
    })
    .await
    .map_err(|_| internal())?
}
async fn upload(State(a): State<App>, headers: HeaderMap, raw: Bytes) -> R<Json<Value>> {
    let _permit = a
        .uploads
        .try_acquire()
        .map_err(|_| Fault(StatusCode::TOO_MANY_REQUESTS, "转码繁忙"))?;
    let header = headers
        .get("x-name")
        .and_then(|x| x.to_str().ok())
        .ok_or_else(|| bad("缺少 x-name"))?;
    if raw.len() < 1000 {
        return Err(bad("音频太短"));
    }
    let name: String = percent_encoding::percent_decode_str(header)
        .decode_utf8_lossy()
        .chars()
        .filter(|c| c.is_alphanumeric() || "-_".contains(*c))
        .take(40)
        .collect();
    let key = format!(
        "{}-{}.wav",
        if name.is_empty() { "ref" } else { &name },
        &id()[..12]
    );
    let dir = tempfile::tempdir_in(&a.paths.data).map_err(|_| internal())?;
    let input = dir.path().join("input");
    let mut f = std::fs::File::create(&input).map_err(|_| internal())?;
    f.write_all(&raw).map_err(|_| internal())?;
    drop(f);
    let out = dir.path().join("converted.wav");
    let mut c = Command::new(env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into()));
    c.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-protocol_whitelist",
        "pipe",
        "-format_whitelist",
        "wav,mp3,ogg,mov,matroska,webm,flac,aac,aiff,amr",
        "-i",
        "pipe:0",
        "-t",
        "120",
        "-vn",
        "-ac",
        "1",
        "-ar",
        "16000",
        "-c:a",
        "pcm_s16le",
        "-f",
        "wav",
    ])
    .arg(&out)
    .stdin(Stdio::from(
        std::fs::File::open(&input).map_err(|_| internal())?,
    ))
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .kill_on_drop(true);
    let s = tokio::time::timeout(Duration::from_secs(60), c.status())
        .await
        .map_err(|_| bad("音频转码超时"))?
        .map_err(|_| Fault(StatusCode::SERVICE_UNAVAILABLE, "找不到本机 FFmpeg"))?;
    if !s.success() || !valid_wav(&out) {
        return Err(bad("音频转码失败"));
    }
    std::fs::rename(out, a.paths.refs.join(&key)).map_err(|_| internal())?;
    Ok(Json(
        json!({"name":key.trim_end_matches(".wav"),"path":key}),
    ))
}
fn host_allowed(host: &str, configured: &str) -> bool {
    let Ok(authority) = host.parse::<axum::http::uri::Authority>() else {
        return false;
    };
    let name = authority.host().trim_matches(['[', ']']);
    if name.is_empty() || host.contains('@') {
        return false;
    }
    name.eq_ignore_ascii_case("localhost")
        || name.parse::<IpAddr>().is_ok()
        || configured
            .split(',')
            .map(str::trim)
            .any(|allowed| allowed == "*" || name.eq_ignore_ascii_case(allowed))
}

#[test]
fn wildcard_hosts_are_opt_in() {
    assert!(host_allowed("localhost:7860", ""));
    assert!(host_allowed("[::1]:7860", ""));
    assert!(!host_allowed("other.example.com", "voice.example.com"));
    assert!(host_allowed("VOICE.example.com:443", "voice.example.com"));
    assert!(host_allowed("other.example.com:8443", "*"));
    assert!(!host_allowed("", "*"));
    assert!(!host_allowed("bad host", "*"));
    assert!(!host_allowed("user@host", "*"));
}

const MODEL_COMMAND_LIMIT: usize = 16 * 1024;

async fn forbidden(req: Request, reason: &'static str) -> Response {
    use axum::body::{to_bytes, HttpBody};

    // A client can send headers and body in separate writes. Closing with
    // unread bytes can reset the connection before Windows delivers the 403.
    // Discard only a small, known body. Never invite an Expect upload.
    if !req.headers().contains_key(axum::http::header::EXPECT)
        && req
            .body()
            .size_hint()
            .exact()
            .is_some_and(|n| n > 0 && n <= MODEL_COMMAND_LIMIT as u64)
    {
        let _ = tokio::time::timeout(
            Duration::from_millis(250),
            to_bytes(req.into_body(), MODEL_COMMAND_LIMIT),
        )
        .await;
    }
    Fault(StatusCode::FORBIDDEN, reason).into_response()
}

async fn guard(req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get("host")
        .and_then(|x| x.to_str().ok())
        .unwrap_or("");
    let configured = env::var("TTS_WB_ALLOWED_HOST").unwrap_or_default();
    if !host_allowed(host, &configured) {
        return forbidden(req, "请使用主机 IP 或已配置的主机名访问").await;
    }
    if !matches!(
        *req.method(),
        axum::http::Method::GET | axum::http::Method::HEAD
    ) && req.headers().get("origin").is_some_and(|o| {
        let u = o.to_str().ok().and_then(|s| s.parse::<Uri>().ok());
        !u.is_some_and(|u| {
            matches!(u.scheme_str(), Some("http" | "https"))
                && u.authority()
                    .is_some_and(|a| a.as_str().eq_ignore_ascii_case(host))
        })
    }) {
        return forbidden(req, "不允许跨来源写入").await;
    }
    if req.uri().path().starts_with("/api/models") {
        // Do not inherit a wildcard hostname for secret-bearing operations.
        let hosts = env::var("LIVE_HELPER_MODEL_HOSTS").unwrap_or(configured);
        let exact = hosts
            .split(',')
            .filter(|s| s.trim() != "*")
            .collect::<Vec<_>>()
            .join(",");
        if !host_allowed(host, &exact)
            || req
                .headers()
                .get("sec-fetch-site")
                .is_some_and(|v| v == "cross-site")
        {
            return forbidden(req, "请使用受信任的模型管理地址").await;
        }
        if req.method() == axum::http::Method::POST
            && req
                .headers()
                .get("x-live-helper")
                .is_none_or(|v| v != "models")
        {
            return forbidden(req, "请从模型接入面板操作").await;
        }
    }
    let stream = req.uri().path() == "/stream.m3u8" || req.uri().path().starts_with("/stream/");
    if stream
        && req
            .headers()
            .get("sec-fetch-site")
            .is_some_and(|v| v == "cross-site")
    {
        return forbidden(req, "请从受信任的直播机读取媒体源").await;
    }
    let private = stream || req.uri().path().starts_with("/api/");
    let atlas = req.uri().path().starts_with("/api/models/pets/atlas/");
    let strip = req.uri().path().starts_with("/api/models/pets/strips/");
    let mut resp = next.run(req).await;
    if private {
        let cache = if strip
            && resp.status() == StatusCode::OK
            && resp
                .headers()
                .get("content-type")
                .is_some_and(|mime| mime == "image/png")
        {
            "private, max-age=31536000, immutable"
        } else if atlas
            && resp.headers().contains_key("etag")
            && matches!(resp.status(), StatusCode::OK | StatusCode::NOT_MODIFIED)
        {
            "private, no-cache, must-revalidate"
        } else {
            "no-store"
        };
        resp.headers_mut()
            .insert("cache-control", cache.parse().unwrap());
    }
    resp.headers_mut()
        .insert("x-content-type-options", "nosniff".parse().unwrap());
    resp.headers_mut()
        .insert("referrer-policy", "no-referrer".parse().unwrap());
    resp.headers_mut()
        .insert("x-frame-options", "DENY".parse().unwrap());
    resp
}
fn main() -> anyhow::Result<()> {
    if env::args().nth(1).as_deref() == Some("--model-http-worker") {
        models::worker();
        return Ok(());
    }
    #[cfg(windows)]
    if env::args().nth(1).as_deref() == Some("--service") {
        return service::dispatch();
    }
    run(|| Ok(()), shutdown_signal())
}

// Let the runtime drop the encoder, its pipes and the private TS window
// when the service manager sends SIGTERM or an operator presses Ctrl+C.
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let (Ok(mut term), Ok(mut interrupt)) = (
            signal(SignalKind::terminate()),
            signal(SignalKind::interrupt()),
        ) {
            tokio::select! { _=term.recv()=>{}, _=interrupt.recv()=>{} }
            return;
        }
    }
    std::future::pending().await
}

fn run(
    ready: impl FnOnce() -> anyhow::Result<()>,
    stop: impl std::future::Future<Output = ()>,
) -> anyhow::Result<()> {
    let managed = env::args()
        .skip(1)
        .any(|arg| matches!(arg.as_str(), "--managed" | "--service"));
    if managed {
        let home = env_path("TTS_WB_HOME").unwrap_or(env::current_dir()?);
        if home.join(".env").is_file() {
            dotenvy::from_path(home.join(".env"))?;
        }
    } else {
        let _ = dotenvy::from_filename(".env");
    }
    let mut host = env::var("TTS_WB_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mut port = env::var("TTS_WB_PORT").unwrap_or_else(|_| "7860".into());
    let mut args = env::args().skip(1);
    while let Some(s) = args.next() {
        match s.as_str() {
            "--host" => host = args.next().ok_or_else(|| anyhow::anyhow!("missing host"))?,
            "--lan" => host = "0.0.0.0".into(),
            "--port" => port = args.next().ok_or_else(|| anyhow::anyhow!("missing port"))?,
            "--managed" => {}
            #[cfg(windows)]
            "--service" => {}
            "--version" | "-V" => {
                println!("tts-workbench {VERSION}");
                return Ok(());
            }
            "--help" | "-h" => {
                println!("tts-workbench [--managed] [--lan | --host IP] [--port PORT]\n  --managed  Provision the bundled engines on first start (uses the bundled live-helper-runtime)");
                return Ok(());
            }
            _ => anyhow::bail!("unknown option; try --help"),
        }
    }
    let addr = SocketAddr::new(host.parse()?, port.parse()?);
    #[cfg(windows)]
    service::contain_children()?;
    let setup = managed::Setup::configure(managed)?;
    let runtime = tokio::runtime::Runtime::new()?;
    let result = runtime.block_on(serve(addr, setup, ready, stop));
    // Windows subprocess pipe reads can block until the last installer descendant
    // exits. Bound shutdown so the SCM can finish stopping this process and the
    // job object can release every descendant, even mid-download.
    #[cfg(windows)]
    runtime.shutdown_timeout(Duration::from_secs(2));
    result
}

async fn serve(
    addr: SocketAddr,
    setup: managed::Setup,
    ready: impl FnOnce() -> anyhow::Result<()>,
    stop: impl std::future::Future<Output = ()>,
) -> anyhow::Result<()> {
    use std::future::IntoFuture;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let paths = Paths::new()?;
    let db = Db::load(&paths)?;
    let a = Arc::new(Inner {
        models: models::Models::open(&paths.data),
        collector: collection::Collector::default(),
        engines: engine::registry(setup.runtime.as_ref())?,
        setup,
        paths,
        db: Mutex::new(db),
        gen: Arc::new(Semaphore::new(1)),
        uploads: Arc::new(Semaphore::new(2)),
        compute: AsyncMutex::new(()),
        since: Instant::now(),
    });
    // Keep HTML and its scripts in sync even when a proxy caches JS aggressively.
    const I18N: &str = include_str!("../static/i18n.js");
    const LIVE: &str = include_str!("../static/live.js");
    const VISITORS: &str = include_str!("../static/visitors.js");
    const CAPTIONS: &str = include_str!("../static/captions.js");
    const CAPTION_EDITOR: &str = include_str!("../static/caption-editor.js");
    const PETS: &str = include_str!("../static/pets.js");
    const PLAYER: &str = include_str!("../static/pet-player.js");
    const MODELS: &str = include_str!("../static/models.js");
    const MONITOR: &str = include_str!("../static/stream-preview.js");
    const HLS: &str = include_str!("../static/vendor/hls.light.min.js");
    let mut page = include_str!("../static/index.html").to_owned();
    for (name, script) in [
        ("i18n.js", I18N),
        ("live.js", LIVE),
        ("visitors.js", VISITORS),
        ("captions.js", CAPTIONS),
        ("caption-editor.js", CAPTION_EDITOR),
        ("stream-preview.js", MONITOR),
        ("hls.light.min.js", HLS),
        ("models.js", MODELS),
        ("pets.js", PETS),
        ("pet-player.js", PLAYER),
    ] {
        use sha2::{Digest, Sha256};
        let hash = format!("{:x}", Sha256::digest(script.as_bytes()));
        page = page.replace(
            &format!("src=\"{name}\""),
            &format!("src=\"{name}?v={}\"", &hash[..16]),
        );
    }
    let page = Bytes::from(page);
    let javascript = |source: &'static str| {
        get(move || async move {
            (
                [
                    ("content-type", "text/javascript; charset=utf-8"),
                    ("cache-control", "no-cache"),
                ],
                source,
            )
        })
    };
    let router = Router::new()
        .route("/", get(move || async move { Html(page) }))
        .route("/i18n.js", javascript(I18N))
        .route("/live.js", javascript(LIVE))
        .route("/visitors.js", javascript(VISITORS))
        .route("/captions.js", javascript(CAPTIONS))
        .route("/caption-editor.js", javascript(CAPTION_EDITOR))
        .route("/stream-preview.js", javascript(MONITOR))
        .route("/hls.light.min.js", javascript(HLS))
        .route(
            "/hls.LICENSE.txt",
            get(|| async { include_str!("../static/vendor/hls.LICENSE.txt") }),
        )
        .route("/models.js", javascript(MODELS))
        .route("/pets.js", javascript(PETS))
        .route("/pet-player.js", javascript(PLAYER))
        .merge(models::assistant::obs::router())
        .nest(
            "/api/models",
            Router::new()
                .route("/", get(models::status))
                .route(
                    "/preferences",
                    get(models::preferences::status)
                        .post(models::preferences::update)
                        .layer(DefaultBodyLimit::max(128 * 1024)),
                )
                .route("/pets", get(models::pets::status))
                .route("/pets/idle/{revision}", get(models::pets::overlay_idle))
                .route("/pets/atlas/{revision}", get(models::pets::overlay_image))
                .route("/pets/strips/{asset}/{row}", get(models::pets::strip))
                .route("/pets/{id}/image", get(models::pets::image))
                .route("/pets/select", post(models::pets::select))
                .route("/pets/timing", post(models::pets::timing))
                .route("/pets/canvas", post(models::pets::arrange))
                .route("/pets/walk-preview", post(models::pets::captions::preview))
                .route("/pets/stream", post(models::pets::stream))
                .route("/pets/play", post(models::pets::play))
                .route(
                    "/pets/actions",
                    post(models::pets::actions).layer(DefaultBodyLimit::max(96 * 1024)),
                )
                .route(
                    "/pets/import",
                    post(models::pets::import)
                        .layer(DefaultBodyLimit::max(models::pets::MAX_UPLOAD)),
                )
                .route("/visitors", post(collection::visitors::list))
                .route("/visitors/edit", post(collection::visitors::edit))
                .route("/assistant", get(models::assistant::status))
                .route("/assistant/start", post(models::assistant::start))
                .route("/assistant/stop", post(models::assistant::stop))
                .route("/assistant/feedback", post(models::assistant::feedback))
                .route("/assistant/voice", post(models::assistant::voice))
                .route("/assistant/speak", post(models::assistant::speak))
                .route(
                    "/assistant/speak/stop",
                    post(models::assistant::stop_speech),
                )
                .route("/configure", post(models::configure))
                .route("/action", post(models::action))
                .route("/cancel", post(models::cancel))
                .route("/device", post(models::device))
                .layer(DefaultBodyLimit::max(MODEL_COMMAND_LIMIT)),
        )
        .route("/api/collection/room", get(collection::room))
        .route("/api/collection/check", post(collection::check))
        .route("/api/collection/start", post(collection::start))
        .route("/api/collection/stop", post(collection::stop))
        .route("/api/collection/status", get(collection::status))
        .route("/api/status", get(status))
        .route("/api/settings", post(settings))
        .route("/api/install/retry", post(retry_install))
        .route("/api/voices", get(voices).post(voice_save))
        .route("/api/voices/{id}", axum::routing::delete(voice_delete))
        .route(
            "/api/voices/{id}/links",
            get(links::list).post(links::create),
        )
        .route(
            "/api/voices/{id}/links/{link}",
            axum::routing::delete(links::revoke),
        )
        .route(
            "/api/tts/{link}",
            get(links::by_query)
                .head(|| async { StatusCode::METHOD_NOT_ALLOWED })
                .post(links::by_body)
                .layer(DefaultBodyLimit::max(16 * 1024)),
        )
        .route("/api/refs", get(refs))
        .route(
            "/api/upload-ref",
            post(upload).layer(DefaultBodyLimit::max(24 * 1024 * 1024)),
        )
        .route("/api/history", get(history).delete(clear_history))
        .route("/api/history/{file}", axum::routing::delete(delete_history))
        .route("/api/generate", post(generate))
        .route("/outputs/{file}", get(output))
        .route("/ref-audio", get(ref_file))
        .layer(middleware::from_fn(guard))
        .with_state(a.clone());
    ready()?;
    #[cfg(unix)]
    let stream = models::assistant::obs::hls::supervise(a.clone(), listener.local_addr()?);
    #[cfg(not(unix))]
    let stream = std::future::pending::<()>();
    models::preferences::restore_room(&a)
        .map_err(|_| anyhow::anyhow!("room monitor unavailable"))?;
    let monitor = collection::supervise(a.clone());
    managed::Setup::start(a);
    println!(
        "TTS workbench listening on port {}",
        listener.local_addr()?.port()
    );
    tokio::select! {
        result = axum::serve(listener, router).into_future() => result?,
        _ = stream => {}
        _ = monitor => {}
        _ = stop => {}
    }
    Ok(())
}
