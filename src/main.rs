mod data;
mod engine;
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
    paths: Paths,
    db: Mutex<Db>,
    cosy: Engine,
    gpt: Engine,
    gen: Arc<Semaphore>,
    uploads: Arc<Semaphore>,
    compute: AsyncMutex<()>,
    since: Instant,
}
impl Inner {
    fn engine(&self, k: &str) -> &Engine {
        if k == "cosyvoice" {
            &self.cosy
        } else {
            &self.gpt
        }
    }
}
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
    let settings = a.db.lock().unwrap().settings.clone();
    tokio::spawn(async move {
        for (kind, enabled) in [
            ("cosyvoice", settings.preload_cosy),
            ("gpt-sovits", settings.preload_gpt),
        ] {
            let e = a.engine(kind);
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
                        if let Ok(j) = engine::job(v, &a.paths, "你好，模型预热。", "", &out)
                        {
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
    let c = a.cosy.status();
    let g = a.gpt.status();
    Json(
        json!({"cosy":c.label,"gpt":g.label,"cosy_ready_s":c.ready_s,"gpt_ready_s":g.ready_s,"busy":a.gen.available_permits()==0,"cached_refs":c.cached,"gpt_weights":g.weights,"emotions":EMOTIONS.iter().map(|e|e.0).collect::<Vec<_>>(),"settings":a.db.lock().unwrap().settings,"uptime_s":a.since.elapsed().as_secs()}),
    )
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
    v.validate().map_err(|_| bad("音色名称、引擎或参数无效"))?;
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
    schedule_warm(a);
    Ok(Json(v))
}
async fn voice_delete(State(a): State<App>, Path(k): Path<String>) -> R<Json<Value>> {
    let mut db = a.db.lock().unwrap();
    let mut vs = db.voices.clone();
    vs.retain(|v| v.id != k);
    save(&a.paths.data, "voices.json", &vs).map_err(|_| internal())?;
    db.voices = vs;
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
async fn generate(State(a): State<App>, Json(g): Json<Generate>) -> R<Json<Item>> {
    let txt = g.text.trim().to_owned();
    if txt.is_empty() || txt.chars().count() > 1000 {
        return Err(bad("请输入 1 至 1000 字"));
    }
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
    let job = engine::job(&v, &a.paths, &txt, &g.emotion, &tmp)
        .map_err(|_| bad("请先配置参考音频和可信权重"))?;
    tokio::spawn(async move {
        let _permit = permit;
        let t = Instant::now();
        let _keep = dir;
        let _c = a.compute.lock().await;
        let e = a.engine(&v.engine);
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
        std::fs::rename(&tmp, a.paths.outputs.join(&fname)).map_err(|_| internal())?;
        let item = Item {
            file: fname,
            text: txt,
            voice: v.name,
            emotion: g.emotion,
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
        Ok(Json(item))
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
async fn guard(req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get("host")
        .and_then(|x| x.to_str().ok())
        .unwrap_or("");
    let name = host
        .parse::<axum::http::uri::Authority>()
        .ok()
        .map(|a| a.host().trim_matches(['[', ']']).to_lowercase())
        .unwrap_or_default();
    let configured = env::var("TTS_WB_ALLOWED_HOST").unwrap_or_default();
    if !(name == "localhost"
        || name.parse::<IpAddr>().is_ok()
        || (!configured.is_empty() && name.eq_ignore_ascii_case(&configured)))
    {
        return Fault(StatusCode::FORBIDDEN, "请使用主机 IP 或已配置的主机名访问").into_response();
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
        return Fault(StatusCode::FORBIDDEN, "不允许跨来源写入").into_response();
    }
    let mut resp = next.run(req).await;
    resp.headers_mut()
        .insert("x-content-type-options", "nosniff".parse().unwrap());
    resp.headers_mut()
        .insert("referrer-policy", "no-referrer".parse().unwrap());
    resp.headers_mut()
        .insert("x-frame-options", "DENY".parse().unwrap());
    resp
}
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::from_filename(".env");
    let mut host = env::var("TTS_WB_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let mut port = env::var("TTS_WB_PORT").unwrap_or_else(|_| "7860".into());
    let mut args = env::args().skip(1);
    while let Some(s) = args.next() {
        match s.as_str() {
            "--host" => host = args.next().ok_or_else(|| anyhow::anyhow!("missing host"))?,
            "--lan" => host = "0.0.0.0".into(),
            "--port" => port = args.next().ok_or_else(|| anyhow::anyhow!("missing port"))?,
            "--help" | "-h" => {
                println!("tts-workbench [--lan | --host IP] [--port PORT]");
                return Ok(());
            }
            _ => anyhow::bail!("unknown option; try --help"),
        }
    }
    let addr = SocketAddr::new(host.parse()?, port.parse()?);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let paths = Paths::new()?;
    let db = Db::load(&paths)?;
    let a = Arc::new(Inner {
        paths,
        db: Mutex::new(db),
        cosy: Engine::new("cosyvoice"),
        gpt: Engine::new("gpt-sovits"),
        gen: Arc::new(Semaphore::new(1)),
        uploads: Arc::new(Semaphore::new(2)),
        compute: AsyncMutex::new(()),
        since: Instant::now(),
    });
    let router = Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../static/index.html")) }),
        )
        .route("/api/status", get(status))
        .route("/api/settings", post(settings))
        .route("/api/voices", get(voices).post(voice_save))
        .route("/api/voices/{id}", axum::routing::delete(voice_delete))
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
    schedule_warm(a);
    println!(
        "TTS workbench listening on port {}",
        listener.local_addr()?.port()
    );
    axum::serve(listener, router).await?;
    Ok(())
}
