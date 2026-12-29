//! Independent OBS media outputs, driven by one assistant and one audio mix.
use super::{frame_for, Output, Receipt};
use crate::{
    collection::chromium::Browser,
    models::pets::{self, Canvas, View, Views},
    App, Fault, R,
};
use anyhow::{anyhow, ensure, Context, Result};
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use std::{env, os::fd::OwnedFd, process::Stdio, sync::Arc, time::Duration};
use tempfile::TempDir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
    process::{Child, ChildStdin, Command},
    sync::watch,
    time::{interval, sleep, timeout, Instant, MissedTickBehavior},
};

#[path = "mix.rs"]
mod mix;
#[path = "srt.rs"]
mod srt;
pub(super) use mix::Speech;

const MIX: &str = "obs";

const SAMPLE_RATE: usize = 48_000;
const VOICE_TAIL: usize = SAMPLE_RATE * 180 / 1000;
fn frame_step(fps: u32) -> Duration {
    Duration::from_nanos(1_000_000_000 / u64::from(fps))
}
fn pcm_frame_bytes(fps: u32) -> usize {
    2 * (SAMPLE_RATE / fps as usize)
}
const PLAYLIST: &str = "stream.m3u8";
const STARTUP: Duration = Duration::from_secs(12);

pub(crate) fn router() -> Router<App> {
    Router::new()
        .route("/stream.m3u8", get(playlist))
        .route("/stream/{name}", get(segment))
}

struct Job {
    id: String,
    dir: Arc<TempDir>,
    format: (u32, u32, u32),
    last_read: Option<Instant>,
    srt: Option<srt::Input>,
    ready: bool,
}

struct ManualPose {
    id: String,
    action: String,
    version: u64,
    submitted: Instant,
    started: Option<Instant>,
    duration: Duration,
}

impl ManualPose {
    fn current(&self, version: u64) -> bool {
        self.version == version
            && match self.started {
                Some(start) => start.elapsed() < self.duration,
                None => self.submitted.elapsed() < Duration::from_secs(2),
            }
    }
}

impl Hub {
    fn manual_frame(&mut self, version: u64) -> Value {
        if let Some(pose) = self.manual.as_mut().filter(|m| m.current(version)) {
            let elapsed = pose.started.get_or_insert_with(Instant::now).elapsed();
            return json!({"id":pose.id,"action":pose.action,"elapsed_ms":elapsed.as_millis()});
        }
        self.manual = None;
        Value::Null
    }
}

#[derive(Default)]
struct Track {
    job: Option<Job>,
    failed: bool,
    changed: watch::Sender<()>,
}

#[derive(Default)]
pub(crate) struct Hub {
    tracks: Views<Track>,
    srt: srt::Relay,
    manual: Option<ManualPose>,
}

impl Hub {
    fn jobs(&self) -> impl Iterator<Item = &Job> {
        View::ALL
            .into_iter()
            .filter_map(|view| self.tracks[view].job.as_ref())
    }

    pub(in crate::models) fn play(
        &mut self,
        feed: &mut super::super::Feed,
        action: String,
        duration: Duration,
        pets: &pets::Library,
    ) -> R<Duration> {
        if !self.jobs().any(|j| j.ready) {
            return Err(unavailable());
        }
        feed.cancel_greeting();
        let mut travel = None;
        for view in View::ALL {
            if pets.enabled(view) {
                let t = feed.movement[view].manual_motion(
                    pets.canvas_for(view),
                    &action,
                    pets.captions_for(view),
                );
                travel = travel.max(t);
            }
        }
        if let Some(travel) = travel {
            self.manual = None;
            return Ok(travel);
        }
        self.manual = Some(ManualPose {
            id: super::id(),
            action,
            version: pets.render_version(),
            duration,
            submitted: Instant::now(),
            started: None,
        });
        Ok(duration)
    }

    pub(in crate::models::assistant) fn manual_pose(&self, version: u64) -> bool {
        self.manual.as_ref().is_some_and(|p| p.current(version))
    }

    fn retire(&mut self, view: View, output: &mut Output) {
        if let Some(job) = self.tracks[view].job.take() {
            mix::release(output, &job.id, false);
        }
        self.srt.set_active(self.jobs().next().is_some());
        if !self.jobs().any(|j| j.ready) {
            self.manual = None;
            output.disconnect();
        }
    }

    pub(in crate::models::assistant) fn power_changed(&mut self, view: View, output: &mut Output) {
        self.retire(view, output);
        self.tracks[view].failed = false;
        self.tracks[view].changed.send_replace(());
    }

    fn view_status(&self, view: View, pets: &pets::Library) -> Value {
        let track = &self.tracks[view];
        let job = track.job.as_ref();
        let enabled = pets.enabled(view);
        let id = pets.stream_id(view);
        let route = if view == View::Landscape && id == "landscape" {
            ""
        } else {
            id
        };
        let url = if route.is_empty() {
            "/stream.m3u8".into()
        } else {
            format!("/stream.m3u8?streamid={route}")
        };
        let (srt, connected) = self.srt.snapshot(enabled, job, route);
        let hls = job
            .and_then(|j| j.last_read)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(6));
        let status = match job {
            Some(job) if job.ready => "running",
            Some(_) => "starting",
            None if track.failed => "failed",
            None if enabled => "starting",
            None => "off",
        };
        json!({"enabled":enabled,"status":status,"encoding":status=="running",
            "url":url,"stream_id":id,"srt":srt,"hls_connected":hls,"connected":hls||connected})
    }

    pub(super) fn status(&self, output: &Output, pets: &pets::Library) -> Value {
        let mut state = output.status();
        for view in View::ALL {
            state[view.name()] = self.view_status(view, pets);
        }
        // Existing clients still see the primary SRT address and the mixer state.
        state["srt"] = state["landscape"]["srt"].clone();
        for field in ["hls_connected", "connected", "enabled"] {
            state[field] = json!(View::ALL
                .into_iter()
                .any(|v| state[v.name()][field] == true));
        }
        state["manual_action"] = json!(self
            .manual
            .as_ref()
            .filter(|m| m.current(pets.render_version()))
            .map(|m| &m.action));
        state["supported"] = json!(true);
        state["status"] = json!(["running", "starting", "failed"]
            .into_iter()
            .find(|status| View::ALL
                .into_iter()
                .any(|v| state[v.name()]["status"] == *status))
            .unwrap_or("off"));
        state
    }

    fn running(&self, id: &str) -> bool {
        self.jobs().any(|j| j.id == id)
    }
}
fn unavailable() -> Fault {
    Fault(
        StatusCode::SERVICE_UNAVAILABLE,
        "媒体源未就绪，请检查服务端 Chromium 和 FFmpeg",
    )
}

// Reader count and assistant sessions do not control encoder lifetimes.
pub(crate) async fn supervise(app: App, web: std::net::SocketAddr) {
    let relay = srt::Relay::new(web);
    if let Ok(mut s) = app.models.inner.lock() {
        s.stream.srt = relay.clone();
    }
    tokio::join!(
        supervise_view(&app, View::Landscape),
        supervise_view(&app, View::Portrait),
        relay.serve(&app),
    );
}

async fn supervise_view(app: &App, view: View) {
    let Ok(mut changes) = app
        .models
        .inner
        .lock()
        .map(|s| s.stream.tracks[view].changed.subscribe())
    else {
        return;
    };
    let mut backoff = 2;
    loop {
        changes.borrow_and_update();
        if !app.models.inner.lock().is_ok_and(|s| s.pets.enabled(view)) {
            if changes.changed().await.is_err() {
                return;
            }
            backoff = 2;
            continue;
        }
        let started = Instant::now();
        let result = tokio::select! {
            biased;
            _ = changes.changed() => Ok(()),
            result = run_stream(app, view) => result,
        };
        if let Ok(mut s) = app.models.inner.lock() {
            let s = &mut *s;
            s.stream.retire(view, &mut s.assistant.output);
            s.stream.tracks[view].failed = result.is_err() && s.pets.enabled(view);
        }
        if result.is_ok() {
            // Power, canvas dimensions or frame rate changed.
            backoff = 2;
            continue;
        }
        if started.elapsed() >= Duration::from_secs(60) {
            backoff = 2;
        }
        #[cfg(test)]
        eprintln!("isolated HLS test failed: {result:?}");
        #[cfg(not(test))]
        eprintln!(
            "Live Helper {view:?} HLS 输出中断，{backoff} 秒后重试，请检查 FFmpeg、Chromium 和宠物素材"
        );
        tokio::select! {
            _ = sleep(Duration::from_secs(backoff)) => {},
            _ = changes.changed() => { backoff = 2; continue; }
        }
        backoff = (backoff * 2).min(60);
    }
}

// During a cold start the first segment can take longer than the
// collection debounce. Keep the cursor in place until the initial
// encoder is ready, failed, or past the startup deadline.
pub(in crate::models::assistant) async fn wait_for_output(app: &App, token: &str) {
    let started = Instant::now();
    while started.elapsed() < STARTUP {
        let waiting = app.models.inner.lock().is_ok_and(|s| {
            s.assistant
                .active
                .as_ref()
                .is_some_and(|a| a.obs && a.id == token)
                && s.pets.stream_enabled()
                && View::ALL
                    .into_iter()
                    .any(|v| s.pets.enabled(v) && !s.stream.tracks[v].failed)
                && !s.assistant.output.online()
        });
        if !waiting {
            break;
        }
        sleep(Duration::from_millis(60)).await;
    }
}

fn format(canvas: Canvas) -> (u32, u32, u32) {
    (canvas.width, canvas.height, canvas.fps)
}
// The console and OBS share the same manifest and segment files. Only an
// external segment request should light up the external reader indicator.
fn is_preview(uri: &Uri) -> bool {
    uri.query()
        .is_some_and(|q| q.split('&').any(|p| p == "preview=1"))
}
#[derive(serde::Deserialize)]
struct Playlist {
    #[serde(default)]
    streamid: String,
}

async fn playlist(State(app): State<App>, Query(query): Query<Playlist>, uri: Uri) -> R<Response> {
    let started = Instant::now();
    loop {
        let current = {
            let s = app.models.inner.lock().map_err(|_| crate::internal())?;
            let view = s
                .pets
                .view_for(&query.streamid)
                .ok_or_else(crate::missing)?;
            let track = &s.stream.tracks[view];
            if !s.pets.enabled(view) {
                return Err(Fault(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "视频流已关闭，请在 OBS 面板中开启",
                ));
            }
            if track.failed {
                return Err(unavailable());
            }
            let target = format(s.pets.canvas_for(view));
            track
                .job
                .as_ref()
                .filter(|j| j.ready && j.format == target)
                .map(|j| (j.id.clone(), j.dir.clone()))
        };
        if let Some((id, dir)) = current {
            // FFmpeg replaces the manifest atomically after closing a segment.
            if let Ok(body) = tokio::fs::read(dir.path().join(PLAYLIST)).await {
                let s = app.models.inner.lock().map_err(|_| crate::internal())?;
                if s.stream.running(&id) && body.starts_with(b"#EXTM3U") && body.ends_with(b".ts\n")
                {
                    let body = if is_preview(&uri) {
                        String::from_utf8(body)
                            .map_err(|_| unavailable())?
                            .replace(".ts\n", ".ts?preview=1\n")
                            .into_bytes()
                    } else {
                        body
                    };
                    return Ok((
                        [(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")],
                        body,
                    )
                        .into_response());
                }
            }
        }
        if started.elapsed() >= STARTUP {
            return Err(unavailable());
        }
        sleep(Duration::from_millis(60)).await;
    }
}
fn valid_segment(id: &str, name: &str) -> bool {
    name.strip_prefix("pet-")
        .and_then(|v| v.strip_prefix(id))
        .and_then(|v| v.strip_prefix('-'))
        .and_then(|v| v.strip_suffix(".ts"))
        .is_some_and(|v| (8..=18).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()))
}
async fn segment(State(app): State<App>, Path(name): Path<String>, uri: Uri) -> R<Response> {
    let (id, dir) = {
        let s = app.models.inner.lock().map_err(|_| crate::internal())?;
        let job = s
            .stream
            .jobs()
            .find(|j| j.ready && valid_segment(&j.id, &name))
            .ok_or_else(crate::missing)?;
        (job.id.clone(), job.dir.clone())
    };
    let body = tokio::fs::read(dir.path().join(name))
        .await
        .map_err(|_| crate::missing())?;
    let mut s = app.models.inner.lock().map_err(|_| crate::internal())?;
    let job = View::ALL
        .into_iter()
        .find(|&v| s.stream.tracks[v].job.as_ref().is_some_and(|j| j.id == id))
        .and_then(|v| s.stream.tracks[v].job.as_mut())
        .ok_or_else(crate::missing)?;
    if !is_preview(&uri) {
        job.last_read = Some(Instant::now());
    }
    Ok(([(header::CONTENT_TYPE, "video/mp2t")], body).into_response())
}

type Atlas = Option<(std::path::PathBuf, String)>;

async fn run_stream(app: &App, view: View) -> Result<()> {
    let dir = Arc::new(tempfile::Builder::new().prefix("lh-hls-").tempdir()?);
    let id = super::id();
    let canvas = {
        let mut s = app.models.inner.lock().map_err(|_| anyhow!("lock"))?;
        if !s.pets.enabled(view) {
            return Ok(());
        }
        let canvas = s.pets.canvas_for(view);
        let track = &mut s.stream.tracks[view];
        track.failed = false;
        track.job = Some(Job {
            id: id.clone(),
            dir: dir.clone(),
            format: format(canvas),
            last_read: None,
            srt: None,
            ready: false,
        });
        s.stream.srt.set_active(true);
        canvas
    };
    let run = async {
        let mut browser = Browser::renderer().await?;
        let result = async {
            setup(&mut browser, canvas).await?;
            let tee = {
                let mut s = app.models.inner.lock().map_err(|_| anyhow!("lock"))?;
                let input = s.stream.srt.input(dir.path());
                let Some(job) = s.stream.tracks[view].job.as_mut().filter(|j| j.id == id) else {
                    return Ok(());
                };
                job.srt = input;
                job.srt.is_some()
            };
            let mut mux = Encoder::open(&dir, &id, canvas.fps, tee)?;
            let (tx, rx) = watch::channel(None);
            // Rendering is allowed to miss a frame. It cannot delay the
            // audio clock or accumulate a queue of old frames.
            let result = tokio::select! {
                v=render(app,view,&id,&mut browser,canvas.fps,tx)=>v,
                v=mux.pump(app,&id,rx)=>v,
            };
            let _ = mux.child.kill().await;
            result
        }
        .await;
        browser.close().await;
        result
    };
    tokio::select! {
        v=run=>v,
        v=watchdog(app,view,&id,&dir)=>v,
    }
}

async fn watchdog(app: &App, view: View, id: &str, dir: &TempDir) -> Result<()> {
    let mut last = None;
    let mut changed = Instant::now();
    loop {
        sleep(Duration::from_millis(250)).await;
        if let Ok(v) = tokio::fs::read(dir.path().join(PLAYLIST)).await {
            if last.as_ref() != Some(&v) && v.starts_with(b"#EXTM3U") && v.ends_with(b".ts\n") {
                last = Some(v);
                changed = Instant::now()
            }
        }
        {
            let mut s = app.models.inner.lock().map_err(|_| anyhow!("lock"))?;
            let Some(job) = s.stream.tracks[view]
                .job
                .as_mut()
                .filter(|job| job.id == id)
            else {
                return Ok(());
            };
            job.ready = last.is_some() && changed.elapsed() < Duration::from_secs(2);
            if job.ready {
                s.assistant.output.encoder_ready(MIX);
            } else {
                s.assistant.output.expire();
            }
        }
        ensure!(
            changed.elapsed()
                < if last.is_none() {
                    STARTUP
                } else {
                    Duration::from_secs(5)
                },
            "stalled muxer"
        );
    }
}

async fn setup(browser: &mut Browser, canvas: Canvas) -> Result<()> {
    browser.canvas_size(canvas.width, canvas.height).await?;
    let page = include_str!("../../../static/overlay.html");
    let script = format!(
        "document.documentElement.innerHTML={};\n{}\n{}\n{}\nwindow.sheet=null;true",
        serde_json::to_string(page)?,
        include_str!("../../../static/pet-player.js"),
        include_str!("../../../static/captions.js"),
        include_str!("../../../static/overlay.js")
    );
    browser.evaluate(&script).await?;
    Ok(())
}

async fn load_pet(
    browser: &mut Browser,
    canvas: Canvas,
    manifest: &Value,
    atlas: Atlas,
) -> Result<()> {
    browser.evaluate("window.sheet=null;true").await?;
    if let Some((dir, pet)) = atlas {
        let png = pets::read_image(dir, pet)
            .await
            .map_err(|_| anyhow!("missing atlas"))?;
        browser.evaluate("window.parts=[];true").await?;
        for part in png.chunks(192 * 1024) {
            browser
                .evaluate(&format!("parts.push('{}');true", STANDARD.encode(part)))
                .await?;
        }
        browser.evaluate("window.sheet=new Image();sheet.src='data:image/png;base64,'+parts.join('');window.parts=null;true").await?;
        timeout(Duration::from_secs(4), async {
            loop {
                let ready = browser
                    .evaluate("sheet.complete ? sheet.naturalWidth : -1")
                    .await?;
                if ready != -1 {
                    ensure!(ready.as_u64().is_some_and(|v| v > 0), "invalid atlas");
                    return Ok::<_, anyhow::Error>(());
                }
                sleep(Duration::from_millis(25)).await;
            }
        })
        .await??;
    }
    browser.evaluate(&format!("window.setStreamPet({manifest},window.sheet);window.streamFrame({},null);window.painted=false;requestAnimationFrame(()=>requestAnimationFrame(()=>window.painted=true));true",serde_json::to_string(&canvas)?)).await?;
    while browser.evaluate("window.painted").await? != true {
        sleep(Duration::from_millis(15)).await;
    }
    Ok(())
}

#[derive(Clone)]
struct Picture {
    key: String,
    png: Bytes,
    pcm: Bytes,
}

// Find sustained signal in 5 ms windows. A raised noise floor, a single
// click or an empty first PCM block must not trigger a spoken caption.
fn voice_onset(pcm: &[u8]) -> Option<usize> {
    const WINDOW: usize = SAMPLE_RATE / 200;
    pcm.chunks(WINDOW * 2).enumerate().find_map(|(i, block)| {
        let samples = block.as_chunks::<2>().0;
        let count = samples
            .iter()
            .filter(|s| i16::from_le_bytes(**s).unsigned_abs() >= 96)
            .take(12)
            .count();
        (count == 12).then_some(i * WINDOW + samples.len() - 1)
    })
}

// The PCM and picture writes have succeeded. With a connected SRT caller,
// also require a completed socket send covering this line's first signal.
// The HLS-only path has no socket: the muxer's accepted PCM is its clock.
fn confirm_audio(app: &App, id: &str, key: &str, first: u64, offset: usize) -> bool {
    let Ok(mut s) = app.models.inner.lock() else {
        return false;
    };
    if !s.stream.running(id) {
        return false;
    }
    let output = &mut s.assistant.output;
    if output.frame != key || !output.owns(MIX) || !output.online() {
        return false;
    }
    output
        .clip
        .as_mut()
        .and_then(|clip| clip.shared.as_mut())
        .is_some_and(|speech| speech.advance(id, offset, first))
}

fn report(app: &App, id: &str, key: &str, event: Receipt) {
    if let Ok(mut s) = app.models.inner.lock() {
        let s = &mut *s;
        if !s.stream.running(id) || s.assistant.output.frame != key {
            return;
        }
        let output = &mut s.assistant.output;
        let was_starting = output.state == super::Playback::Starting;
        match event {
            Receipt::Ended => mix::release(output, id, true),
            other => output.report(MIX, key, other),
        }
        if was_starting && output.state == super::Playback::Playing {
            s.assistant.welcome.started();
            if let Some(text) = output.manual_text().map(str::to_owned) {
                s.assistant
                    .log_manual(text, s.preferences.role_name(), s.pets.selected());
            } else {
                s.assistant.confirm_spoken_cue();
            }
        }
    }
}

async fn render(
    app: &App,
    view: View,
    id: &str,
    browser: &mut Browser,
    fps: u32,
    tx: watch::Sender<Option<Picture>>,
) -> Result<()> {
    let mut timer = interval(frame_step(fps));
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut last = None;
    let mut loaded = None;
    let mut applied_captions = None;
    let mut builtin = false;
    let mut pcm = Bytes::new();
    let mut previous = String::new();
    loop {
        timer.tick().await;
        let (canvas, update, cue, key, audio, walk, manual, captions) = {
            let mut s = app.models.inner.lock().map_err(|_| anyhow!("lock"))?;
            let s = &mut *s;
            let Some(job) = s.stream.tracks[view].job.as_ref().filter(|j| j.id == id) else {
                return Ok(());
            };
            let canvas = s.pets.canvas_for(view);
            if job.format != format(canvas) {
                return Ok(());
            }
            let version = s.pets.render_version();
            let update =
                (loaded != Some(version)).then(|| (version, s.pets.overlay(), s.pets.atlas()));
            let cue = frame_for(&s.assistant, MIX, Some(id)).unwrap_or(Value::Null);
            // Audio transport must run before the cue is visible. The same
            // clip key is retained when speech opens the visuals, so the
            // encoder never restarts the voice on that transition.
            let output = &s.assistant.output;
            let offered = output.clip.is_some() && output.owns(MIX);
            let key = if offered {
                output.frame.clone()
            } else {
                cue["id"].as_str().unwrap_or("").to_owned()
            };
            let audio = if update.is_none() && offered && (key != previous || pcm.is_empty()) {
                s.stream.speech(&mut s.assistant.output, id, &key)
            } else {
                None
            };
            let manual = if update.is_none() {
                s.stream.manual_frame(version)
            } else {
                Value::Null
            };
            // Override only the visual pose. The existing cue continues to
            // own the PCM key, speech clock, captions and playback receipts.
            let manual = if manual.is_null() && update.is_none() {
                s.assistant.greeting_frame().unwrap_or(Value::Null)
            } else {
                manual
            };
            let lines = s.pets.captions_for(view);
            let walk = s
                .assistant
                .stream_walk(view, canvas, !manual.is_null(), lines);
            let version = s.pets.caption_version(view);
            let captions = (applied_captions != Some(version)).then(|| (version, json!(lines)));
            (canvas, update, cue, key, audio, walk, manual, captions)
        };
        if let Some((version, manifest, atlas)) = update {
            // Keep pumping the last complete frame and its audio while the
            // replacement atlas loads. Do not claim a new clip until ready.
            timeout(STARTUP, load_pet(browser, canvas, &manifest, atlas)).await??;
            loaded = Some(version);
            builtin = manifest["builtin"] == true;
            last = None;
            continue;
        }
        if key != previous {
            pcm = Bytes::new();
            previous.clone_from(&key);
        }
        if let Some(audio) = audio {
            match audio.samples().await {
                Some(samples) => pcm = samples,
                None => {
                    report(app, id, &key, Receipt::Failed);
                    continue;
                }
            }
        }
        // Never show a talking pose or caption while another encoder owns
        // the clip or this job is still warming up.
        let cue = if cue["audio"] == true && pcm.is_empty() {
            Value::Null
        } else {
            cue
        };
        // Send only changed text. Do not re-decode the pet or disturb its audio clock.
        let fixed = if let Some((version, lines)) = captions {
            applied_captions = Some(version);
            lines
        } else {
            Value::Null
        };
        // Serialize the cue as data. The renderer uses textContent for all text.
        let cell = timeout(
            Duration::from_secs(3),
            browser.evaluate(&format!(
                "window.streamFrame({},{cue},{walk},{manual},{fixed})",
                serde_json::to_string(&canvas)?
            )),
        )
        .await??;
        let visual = (canvas, key.clone(), cell, pcm.is_empty());
        if !builtin && last.as_ref() == Some(&visual) {
            continue;
        }
        last = Some(visual);
        let png = Bytes::from(timeout(Duration::from_secs(3), browser.capture()).await??);
        tx.send_replace(Some(Picture {
            key,
            png,
            pcm: pcm.clone(),
        }));
    }
}

fn ffmpeg() -> Command {
    let mut cmd = Command::new(env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into()));
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error"])
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(test)]
    cmd.stderr(Stdio::inherit());
    cmd
}

// Decode only bounded, server-generated WAV data. Feed sample-aligned
// chunks to the persistent muxer and pad the last partial frame with zeroes.
async fn decode(input: Bytes) -> Result<Bytes> {
    const LIMIT: usize = 48000 * 2 * 90;
    let mut process = ffmpeg()
        .args([
            "-protocol_whitelist",
            "pipe",
            "-threads",
            "1",
            "-f",
            "wav",
            "-i",
            "pipe:0",
            "-map",
            "0:a:0",
            "-vn",
            "-ar",
            "48000",
            "-ac",
            "1",
            "-f",
            "s16le",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut src = process.stdin.take().context("WAV input")?;
    let mut dst = process
        .stdout
        .take()
        .context("PCM output")?
        .take((LIMIT + 1) as u64);
    let mut out = Vec::new();
    tokio::try_join!(
        async {
            src.write_all(&input).await?;
            drop(src);
            Ok::<_, std::io::Error>(())
        },
        dst.read_to_end(&mut out)
    )?;
    ensure!(
        !out.is_empty()
            && out.len() <= LIMIT
            && out.len().is_multiple_of(2)
            && process.wait().await?.success(),
        "invalid WAV"
    );
    finish_speech(&mut out);
    // Some voices include a near-silent prefix. Retain 10 ms of pre-roll
    // before the first signal and leave quiet consonants and pauses intact.
    let lead = out
        .as_chunks::<2>()
        .0
        .iter()
        .take_while(|b| i16::from_le_bytes(**b).unsigned_abs() <= 16)
        .count();
    let skip = if lead > SAMPLE_RATE * 30 / 1000 && lead < out.len() / 2 {
        lead - SAMPLE_RATE / 100
    } else {
        0
    };
    Ok(Bytes::from(out).slice(skip * 2..))
}

// Some workers end on a non-zero sample. Ease that edge into silence,
// preserving all original frames and leaving existing quiet tails alone.
fn finish_speech(pcm: &mut Vec<u8>) {
    let samples = pcm.len() / 2;
    let pause = VOICE_TAIL;
    let quiet = pcm
        .rchunks_exact(2)
        .take(pause)
        .take_while(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() <= 48)
        .count();
    let fade = (SAMPLE_RATE * 45 / 1000).min(samples / 6);
    if quiet < fade {
        for (i, bytes) in pcm.rchunks_exact_mut(2).take(fade).enumerate() {
            let t = i as f64 / (fade - 1).max(1) as f64;
            let gain = (1. - (std::f64::consts::PI * t).cos()) * 0.5;
            let value = f64::from(i16::from_le_bytes([bytes[0], bytes[1]]));
            bytes.copy_from_slice(&((value * gain).round() as i16).to_le_bytes());
        }
    }
    pcm.resize((samples + pause - quiet) * 2, 0);
}

struct Encoder {
    child: Child,
    video: ChildStdin,
    audio: UnixStream,
    fps: u32,
}
impl Encoder {
    fn open(dir: &TempDir, id: &str, rate: u32, srt: bool) -> Result<Self> {
        // fd 0 carries lossless PNGs. The otherwise unused fd 1 is a
        // socket, so the muxer can read PCM without a named pipe or port.
        let (writer, reader) = std::os::unix::net::UnixStream::pair()?;
        writer.set_nonblocking(true)?;
        let audio = UnixStream::from_std(writer)?;
        let fps = rate.to_string();
        let mut cmd = ffmpeg();
        cmd.current_dir(dir.path())
            .stdout(Stdio::from(OwnedFd::from(reader)))
            .args([
                "-filter_threads",
                "1",
                "-thread_queue_size",
                "6",
                "-probesize",
                "32",
                "-analyzeduration",
                "0",
                "-f",
                "image2pipe",
                "-c:v",
                "png",
                "-threads",
                "1",
                "-framerate",
                &fps,
                "-i",
                "pipe:0",
                "-thread_queue_size",
                "64",
                "-probesize",
                "32",
                "-analyzeduration",
                "0",
                "-f",
                "s16le",
                "-ar",
                "48000",
                "-ac",
                "1",
                "-i",
                "pipe:1",
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:v",
                "libx264",
                "-threads:v",
                "2",
                "-pix_fmt",
                "yuv420p",
                "-preset",
                "veryfast",
                "-crf",
                "17",
                "-tune",
                "zerolatency",
                "-g",
                &fps,
                "-keyint_min",
                &fps,
                "-sc_threshold",
                "0",
                "-bf",
                "0",
                "-c:a",
                "aac",
                "-b:a",
                "96k",
                "-threads:a",
                "1",
            ]);
        let options = [
            ("hls_time", "1"),
            ("hls_list_size", "4"),
            ("hls_delete_threshold", "3"),
            ("hls_start_number_source", "epoch"),
            (
                "hls_flags",
                "delete_segments+independent_segments+temp_file+omit_endlist",
            ),
            ("hls_base_url", "stream/"),
            ("hls_segment_filename", &format!("pet-{id}-%08d.ts")),
        ];
        if srt {
            // Both muxers receive the very same H.264 and AAC packets.
            // The live socket bypasses HLS segment completion. Failure of
            // the optional output must not take the preview or OBS offline.
            let hls = options.map(|(k, v)| format!("{k}={v}")).join(":");
            cmd.args(["-f", "tee"]).arg(format!(
                "[f=hls:{hls}]{PLAYLIST}|[f=mpegts:onfail=ignore:flush_packets=1:pes_payload_size=0:mpegts_start_pid=256:mpegts_pmt_start_pid=4096]unix:srt.sock"
            ));
        } else {
            cmd.args(["-f", "hls"]);
            for (key, value) in options {
                cmd.arg(format!("-{key}")).arg(value);
            }
            cmd.arg(PLAYLIST);
        }
        let mut child = cmd.spawn()?;
        let video = child.stdin.take().context("FFmpeg input")?;
        Ok(Self {
            child,
            video,
            audio,
            fps: rate,
        })
    }

    async fn pump(
        &mut self,
        app: &App,
        id: &str,
        mut rx: watch::Receiver<Option<Picture>>,
    ) -> Result<()> {
        rx.changed().await?;
        let mut timer = interval(frame_step(self.fps));
        let mut samples = vec![0u8; pcm_frame_bytes(self.fps)];
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut key = String::new();
        let mut offset = 0;
        let mut stream_samples = 0u64;
        let mut onset = None;
        loop {
            timer.tick().await;
            let picture = rx.borrow_and_update().clone().context("missing frame")?;
            if key != picture.key {
                key.clone_from(&picture.key);
                offset = 0;
                onset = None;
            }
            samples.fill(0);
            let mut n = samples.len().min(picture.pcm.len().saturating_sub(offset));
            if n > 0 {
                let s = app.models.inner.lock().map_err(|_| anyhow!("lock"))?;
                let running = s.stream.running(id);
                let output = &s.assistant.output;
                if running
                    && output.owns(MIX)
                    && output.frame == key
                    && output.online()
                    && output
                        .clip
                        .as_ref()
                        .and_then(|clip| clip.shared.as_ref())
                        .is_some_and(|shared| shared.contains(id))
                {
                    samples[..n].copy_from_slice(&picture.pcm[offset..offset + n]);
                } else {
                    n = 0;
                }
            }
            tokio::try_join!(
                self.video.write_all(&picture.png),
                self.audio.write_all(&samples)
            )?;
            if n > 0 {
                if onset.is_none() {
                    onset = voice_onset(&samples[..n]).map(|first| stream_samples + first as u64);
                }
                offset += n;
                if let Some(first) = onset {
                    if confirm_audio(app, id, &key, first, offset) {
                        report(app, id, &key, Receipt::Started);
                    }
                }
                if offset == picture.pcm.len() {
                    report(app, id, &key, Receipt::Ended);
                }
            }
            stream_samples += (samples.len() / 2) as u64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn enable_custom_pet(app: &App, fps: u32) -> Result<()> {
        use axum::{http::HeaderMap, Json};
        let pack=Command::new("python3").args(["-IBc",
            "import sys;sys.path.insert(0,'tests');import test_pets as t;m=t.manifest();m['actions'].append(dict(id='walk',label='walk',frames=[0,3,2,1],frame_ms=200));sys.stdout.buffer.write(t.pack(m))"
        ]).output().await?;
        ensure!(pack.status.success(), "test pet fixture failed");
        let mut headers = HeaderMap::new();
        let subscription = {
            let mut s = app.models.inner.lock().unwrap();
            headers.insert("x-pet-revision", s.pets.revision().parse()?);
            s.assistant.active.take()
        };
        let Json(pet) = pets::import(State(app.clone()), headers, pack.stdout.into())
            .await
            .map_err(|_| anyhow!("cannot import synthetic pet"))?;
        let config = serde_json::from_value(json!({
            "revision":pet["revision"],"canvas":{"width":640,"height":480,
                "x":100,"y":150,"size":192,"color":"green","fps":fps,"walk_area":{"x":100,"y":150,"width":540,"height":192}}
        }))?;
        let _ = pets::arrange(State(app.clone()), Json(config))
            .await
            .map_err(|_| anyhow!("cannot arrange test pet"))?;
        app.models.inner.lock().unwrap().assistant.active = subscription;
        super::super::tests::enable_stream(app).await?;
        Ok(())
    }

    // Read both elementary streams from the same recording, with PTS zero
    // as a common origin. Blue is idle. All other cells are gestures.
    #[tokio::test]
    #[ignore = "isolated Chromium, custom pet and synthetic long WAV"]
    async fn offline_spoken_gesture_sync() -> Result<()> {
        check_spoken_gestures(&["heart"], false).await?;
        check_spoken_gestures(&["heart", "dance"], false).await?;
        check_spoken_gestures(&["heart", "dance"], true).await?;
        Ok(())
    }

    async fn check_spoken_gestures(motions: &[&str], via_srt: bool) -> Result<()> {
        use super::super::{prepare, tests::fixture, Action, Playback, Prepared};
        use futures::StreamExt;
        use std::fs;
        const TOKEN: &str = "private-subscription";
        let (app, temp) = fixture()?;
        enable_custom_pet(&app, 20).await?;
        let web = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let clock = tokio::spawn(supervise(app.clone(), web.local_addr()?));
        wait_for_output(&app, TOKEN).await;
        let (finish, mut done) = tokio::sync::oneshot::channel::<()>();
        let client = if via_srt {
            let mut socket = srt_tokio::SrtSocket::builder()
                .latency(Duration::from_millis(200))
                .call(web.local_addr()?, None)
                .await?;
            let (_, initial) = timeout(Duration::from_secs(4), socket.next())
                .await?
                .context("no stream")??;
            Some(tokio::spawn(async move {
                let mut packets = initial.to_vec();
                loop {
                    tokio::select! {
                        _ = &mut done => return Ok::<_,anyhow::Error>(packets),
                        packet = socket.next() => {
                            let (_, chunk) = packet.context("SRT closed")??;
                            packets.extend_from_slice(&chunk);
                        }
                    }
                }
            }))
        } else {
            None
        };
        let action = Action::Speak {
            text: "模拟长句".into(),
        };
        let prepared = prepare(&app, TOKEN, &action).await;
        assert!(matches!(prepared, Some(Prepared::Wav { .. })));
        let (id, dir) = {
            let mut guard = app.models.inner.lock().unwrap();
            let s = &mut *guard;
            let job = s.stream.tracks[View::Landscape]
                .job
                .as_ref()
                .context("missing job")?;
            s.assistant.publish_cue(
                action,
                motions.iter().map(|id| id.to_string()).collect(),
                &s.pets,
                1,
                prepared,
            );
            // Artificially age the visual cue. Its first frame must still be
            // chosen by sample zero, irrespective of the publishing time.
            s.assistant.displayed = Some(Instant::now() - Duration::from_secs(8));
            assert!(s.assistant.rows.is_empty());
            assert!(frame_for(&s.assistant, MIX, Some(&job.id)).is_none());
            (job.id.clone(), job.dir.clone())
        };
        timeout(Duration::from_secs(7), async {
            while app.models.inner.lock().unwrap().assistant.output.state != Playback::Ended {
                sleep(Duration::from_millis(40)).await;
            }
        })
        .await?;
        sleep(Duration::from_millis(1450)).await;
        let recording = temp.path().join("motion.ts");
        assert_eq!(app.models.inner.lock().unwrap().assistant.rows.len(), 1);
        if let Some(client) = client {
            finish.send(()).map_err(|_| anyhow!("SRT stopped early"))?;
            fs::write(&recording, client.await??)?;
        } else {
            let mut parts = fs::read_dir(dir.path())?
                .filter_map(|e| e.ok())
                .filter(|e| valid_segment(&id, &e.file_name().to_string_lossy()))
                .map(|e| e.path())
                .collect::<Vec<_>>();
            parts.sort();
            let mut file = fs::File::create(&recording)?;
            for part in parts {
                std::io::copy(&mut fs::File::open(part)?, &mut file)?;
            }
            drop(file);
        }
        clock.abort();
        let audio = ffmpeg()
            .arg("-i")
            .arg(&recording)
            .args([
                "-vn",
                "-af",
                "aresample=48000:first_pts=0",
                "-ac",
                "1",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .output()
            .await?;
        let video = ffmpeg()
            .arg("-i")
            .arg(&recording)
            .args([
                "-an",
                "-vf",
                "fps=20:start_time=0,crop=160:240:116:64,format=rgb24",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .await?;
        ensure!(
            audio.status.success() && video.status.success(),
            "decode recording"
        );
        let samples = audio.stdout.as_chunks::<2>().0;
        let loud = |s: &[u8; 2]| i16::from_le_bytes(*s).unsigned_abs() > 1500;
        let start = samples.iter().position(loud).context("no sound")? / 48;
        let end = samples.iter().rposition(loud).unwrap() / 48;
        let frames = video.stdout.as_chunks::<{ 160 * 240 * 3 }>().0;
        let bubble = frames
            .iter()
            .position(|frame| {
                frame[..160 * 82 * 3]
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .filter(|pix| pix.iter().all(|c| *c > 215))
                    .take(100)
                    .count()
                    == 100
            })
            .context("no caption")?;
        let cells = frames
            .iter()
            .map(|frame| {
                let pix = &frame[(226 * 160 + 78) * 3..];
                if pix[2] > 175 {
                    0
                } else if pix[0] < 100 {
                    1
                } else if pix[1] > 100 {
                    2
                } else {
                    3
                }
            })
            .collect::<Vec<_>>();
        let first = cells.iter().position(|&c| c != 0).context("no gesture")?;
        let last = cells.iter().rposition(|&c| c != 0).unwrap();
        let mut changes = cells[first..=last].to_vec();
        changes.dedup();
        eprintln!(
            "SRT={via_srt}, gestures {motions:?}, audio {start}..{end} ms, first motion {} ms, bubble {} ms, cells {changes:?}",
            first * 50, bubble * 50
        );
        assert_eq!(first, bubble);
        assert!(first * 50 >= start, "the visible cue must not lead speech");
        let budget = if via_srt { 420 } else { 180 };
        assert!(first * 50 <= start + budget, "late visual cue");
        assert!((3170..=3230).contains(&(end - start)));
        assert!(last * 50 >= end - 50 && last * 50 <= end + 300);
        assert_eq!(cells.last(), Some(&0));
        assert!(!changes.contains(&0));
        if motions.len() == 1 {
            assert!(changes.starts_with(&[1, 2, 3, 1, 2, 3, 1]));
        } else {
            assert!(changes.starts_with(&[1, 2, 3, 1, 2, 1, 2]));
        }
        Ok(())
    }

    // No HTTP listener is created. A manual assistant session must encode
    // fresh action frames and audio even after a full viewer idle timeout.
    #[tokio::test]
    #[ignore = "isolated Python worker, custom pet, sandboxed Chromium and FFmpeg"]
    async fn offline_obs_unattended() -> Result<()> {
        use super::super::{prepare, stream_status, tests::fixture, Action, Playback, Prepared};
        use crate::models::{assistant::ChangeFeedback, decision::Feedback};
        use axum::Json;
        use std::fs;
        const TOKEN: &str = "private-subscription";
        let (app, temp) = fixture()?;
        enable_custom_pet(&app, 5).await?;
        let web = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let clock = tokio::spawn(supervise(app.clone(), web.local_addr()?));
        wait_for_output(&app, TOKEN).await;
        let (id, dir) = {
            let s = app.models.inner.lock().unwrap();
            let job = s.stream.tracks[View::Landscape]
                .job
                .as_ref()
                .context("encoder missing")?;
            assert!(job.ready);
            (job.id.clone(), job.dir.clone())
        };
        sleep(Duration::from_secs(21)).await;
        let publish = |action, clip| {
            let mut guard = app.models.inner.lock().unwrap();
            let s = &mut *guard;
            assert!(s.stream.running(&id));
            assert_eq!(stream_status(s)["connected"], false);
            assert!(s.assistant.output.online());
            s.assistant.publish(action, &s.pets, 1);
            s.assistant.output.present(clip);
        };
        publish(
            Action::Animate {
                action: "heart".into(),
            },
            None,
        );
        sleep(Duration::from_millis(1600)).await;
        let choose = |version, speak, animate, walk| {
            let cmd = ChangeFeedback {
                id: TOKEN.into(),
                version,
                feedback: Feedback {
                    speak,
                    bubble: false,
                    animate,
                    walk,
                },
            };
            assert!(app
                .models
                .inner
                .lock()
                .unwrap()
                .assistant
                .set_feedback(&cmd, 0)
                .is_ok());
        };
        choose(1, true, false, false);
        let speech = Action::Speak {
            text: "模拟播报".into(),
        };
        let clip = prepare(&app, TOKEN, &speech).await;
        assert!(matches!(clip, Some(Prepared::Wav { .. })));
        publish(speech, clip);
        timeout(Duration::from_secs(5), async {
            while app.models.inner.lock().unwrap().assistant.output.state != Playback::Ended {
                sleep(Duration::from_millis(40)).await;
            }
        })
        .await?;
        sleep(Duration::from_millis(1550)).await;
        // Inspect closed segments directly, without renewing the reader lease.
        let mut parts = Vec::new();
        for item in fs::read_dir(dir.path())? {
            let item = item?;
            if valid_segment(&id, &item.file_name().to_string_lossy()) {
                parts.push(item.path());
            }
        }
        parts.sort();
        let recording = temp.path().join("unattended.ts");
        let mut file = fs::File::create(&recording)?;
        for part in &parts {
            std::io::copy(&mut fs::File::open(part)?, &mut file)?;
        }
        drop(file);
        let audio = ffmpeg()
            .arg("-i")
            .arg(&recording)
            .args([
                "-map", "0:a:0", "-ar", "48000", "-ac", "1", "-f", "s16le", "pipe:1",
            ])
            .output()
            .await?;
        assert!(audio.status.success());
        let audible = audio
            .stdout
            .chunks(9600)
            .filter(|block| {
                let (samples, _) = block.as_chunks::<2>();
                samples
                    .iter()
                    .any(|&sample| i16::from_le_bytes(sample).unsigned_abs() > 2000)
            })
            .count();
        assert!((10..=12).contains(&audible), "audible tenths {audible}");
        // Sample the pet itself, below the caption. The three action cells
        // in the test pack are teal, orange and pink. Idle is blue.
        let video = ffmpeg()
            .arg("-i")
            .arg(&recording)
            .args([
                "-an",
                "-vf",
                "crop=4:4:194:290,format=rgb24",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .await?;
        assert!(video.status.success());
        let mut seen = [false; 4];
        let (frames, _) = video.stdout.as_chunks::<{ 4 * 4 * 3 }>();
        for rgb in frames {
            for (i, color) in [
                [55u8, 65, 205],
                [35, 183, 148],
                [255, 157, 37],
                [209, 49, 102],
            ]
            .iter()
            .enumerate()
            {
                if rgb.iter().zip(color).all(|(a, b)| a.abs_diff(*b) < 24) {
                    seen[i] = true;
                }
            }
        }
        eprintln!(
            "no readers, {} segments, {audible} audible tenths, custom cells {seen:?}",
            parts.len()
        );
        assert_eq!(seen, [true; 4]);
        // The area above the pet must stay keyed even during speech.
        let top = ffmpeg()
            .arg("-i")
            .arg(&recording)
            .args([
                "-an",
                "-vf",
                "crop=640:140:0:0,scale=160:35,format=rgb24",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .await?;
        assert!(top.status.success() && !top.stdout.is_empty());
        let (pixels, _) = top.stdout.as_chunks::<3>();
        assert!(pixels.iter().all(|c| c[1] > 210 && c[0] < 50 && c[2] < 50));

        // A walking-only subscription must still move in the actual TS frames.
        choose(2, false, false, true);
        assert!(prepare(
            &app,
            TOKEN,
            &Action::Speak {
                text: "模拟播报".into()
            }
        )
        .await
        .is_none());
        publish(Action::Walk { x: 100, y: 0 }, None);
        sleep(Duration::from_millis(2100)).await;
        app.models.inner.lock().unwrap().assistant.displayed = None;
        sleep(Duration::from_millis(1600)).await;
        let mut parts = fs::read_dir(dir.path())?
            .filter_map(|f| f.ok())
            .filter(|f| valid_segment(&id, &f.file_name().to_string_lossy()))
            .map(|f| f.path())
            .collect::<Vec<_>>();
        parts.sort();
        let path = temp.path().join("walk.ts");
        let mut out = fs::File::create(&path)?;
        for part in parts {
            std::io::copy(&mut fs::File::open(part)?, &mut out)?;
        }
        drop(out);
        let scan = ffmpeg()
            .arg("-i")
            .arg(&path)
            .args([
                "-an",
                "-vf",
                "crop=640:4:0:290,format=rgb24",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .await?;
        assert!(scan.status.success());
        let (frames, _) = scan.stdout.as_chunks::<{ 640 * 4 * 3 }>();
        let xs = frames
            .iter()
            .map(|frame| {
                let (pixels, _) = frame[..640 * 3].as_chunks::<3>();
                pixels
                    .iter()
                    .position(|p| p[1] < 207)
                    .expect("missing walking pet")
            })
            .collect::<Vec<_>>();
        let unique = xs.iter().collect::<std::collections::HashSet<_>>().len();
        eprintln!(
            "HLS walk, {unique} positions, first and last {:?} {:?}",
            xs.first(),
            xs.last()
        );
        assert!(unique >= 6 && xs.iter().all(|n| (100..=470).contains(n)));
        assert!(xs[0] < 130 && xs.last().is_some_and(|n| *n > 447));
        choose(3, false, true, true);
        // Change the pet during an action. The old vocabulary and walking
        // position must not leak into the next appearance.
        let old = Action::Animate {
            action: "heart".into(),
        };
        publish(
            Action::Animate {
                action: "heart".into(),
            },
            None,
        );
        let (version, revision) = {
            let mut s = app.models.inner.lock().unwrap();
            s.assistant.queued = 2;
            (
                s.assistant.active.as_ref().unwrap().feedback_version,
                s.pets.revision().to_owned(),
            )
        };
        let select = serde_json::from_value(json!({"revision":revision, "id":"builtin"}))?;
        let _ = pets::select(State(app.clone()), Json(select))
            .await
            .map_err(|_| anyhow!("hot selection rejected"))?;
        {
            let s = app.models.inner.lock().unwrap();
            assert!(s.assistant.owns(TOKEN));
            assert!(!s.assistant.accepts(TOKEN, version, &old));
            assert!(
                View::ALL
                    .into_iter()
                    .all(|v| s.assistant.movement[v].walk.is_none())
                    && s.assistant.displayed.is_none()
            );
            assert_eq!(s.assistant.queued, 0);
            assert!(s.stream.running(&id));
        }
        sleep(Duration::from_millis(1600)).await;
        publish(
            Action::Animate {
                action: "wave".into(),
            },
            None,
        );
        // Stop verifies the capture run before writing a manual hold.
        // The media-only fixture has no collector until this point.
        app.collector.fixture_room("private-run", false);
        let stop = serde_json::from_value(json!({"id":TOKEN}))?;
        let Json(ended) = crate::models::assistant::stop(State(app.clone()), Json(stop))
            .await
            .map_err(|_| anyhow!("manual stop rejected"))?;
        assert!(ended["active"].is_null());
        assert_eq!(ended["obs"]["encoding"], true);
        let before = fs::read(dir.path().join(PLAYLIST))?;
        app.models.collection_ended("private-run");
        sleep(Duration::from_millis(2400)).await;
        let after = fs::read_to_string(dir.path().join(PLAYLIST))?;
        assert_ne!(before, after.as_bytes());
        let latest = after
            .lines()
            .last()
            .unwrap()
            .strip_prefix("stream/")
            .unwrap();
        assert!(valid_segment(&id, latest));
        let rgb = ffmpeg()
            .arg("-i")
            .arg(dir.path().join(latest))
            .args([
                "-an",
                "-vf",
                "crop=192:192:100:150,scale=32:32,format=rgb24",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .await?;
        assert!(rgb.status.success());
        // The built-in cat has light fur. The old custom idle cell was blue.
        let (pixels, _) = rgb.stdout.as_chunks::<3>();
        assert!(pixels.iter().filter(|c| c.iter().all(|x| *x > 185)).count() > 500);
        eprintln!("live pet change, assistant stop and capture end kept the same encoder");

        {
            let s = app.models.inner.lock().unwrap();
            assert!(s.stream.running(&id) && s.assistant.output.online());
            assert!(frame_for(&s.assistant, MIX, None).is_none());
        }
        clock.abort();
        let _ = clock.await;
        Ok(())
    }

    #[test]
    fn hard_voice_tail_fades_and_existing_silence_is_not_doubled() {
        let mut pcm = 12000_i16.to_le_bytes().repeat(SAMPLE_RATE);
        let original = pcm.clone();
        finish_speech(&mut pcm);
        let head = SAMPLE_RATE * 955 / 1000 * 2;
        assert_eq!(pcm[..head], original[..head]);
        let (samples, _) = pcm[head..original.len()].as_chunks::<2>();
        let end = samples
            .iter()
            .copied()
            .map(i16::from_le_bytes)
            .collect::<Vec<_>>();
        assert_eq!(end[0], 12000);
        assert!(end.windows(2).all(|w| w[0] >= w[1] && w[0] - w[1] <= 9));
        assert_eq!(end.last(), Some(&0));
        assert_eq!(pcm.len(), SAMPLE_RATE * 1180 / 1000 * 2);
        assert!(pcm[original.len()..].iter().all(|&b| b == 0));
        let mut natural = original;
        natural.extend(vec![0; SAMPLE_RATE / 2]);
        let before = natural.clone();
        finish_speech(&mut natural);
        assert_eq!(natural, before);
        assert_eq!(super::super::spoken_line("你好"), "你好。");
        assert_eq!(super::super::spoken_line("你好！"), "你好！");
    }

    #[test]
    fn one_offer_is_shared_but_does_not_replay_after_restart() -> Result<()> {
        use super::super::{Playback, Prepared};
        let mut hub = Hub::default();
        let job = |name: &str| -> Result<Job> {
            Ok(Job {
                id: name.into(),
                dir: Arc::new(tempfile::tempdir()?),
                format: (360, 640, 15),
                last_read: None,
                ready: true,
                srt: None,
            })
        };
        hub.tracks[View::Landscape].job = Some(job("wide")?);
        hub.tracks[View::Portrait].job = Some(job("tall")?);
        let mut output = Output::default();
        output.encoder_ready(MIX);
        let offer = |out: &mut Output| {
            out.present(Some(Prepared::Wav {
                generation: out.source.as_ref().unwrap().generation.clone(),
                bytes: Bytes::from_static(b"one synthetic line"),
            }));
            out.frame.clone()
        };
        let key = offer(&mut output);
        let a = hub.speech(&mut output, "wide", &key).unwrap();
        let b = hub.speech(&mut output, "tall", &key).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(output.speech_position(Some("wide")), None);
        let shared = output.clip.as_mut().unwrap().shared.as_mut().unwrap();
        assert!(shared.advance("wide", 800, 0));
        output.report(MIX, &key, Receipt::Started);
        assert_eq!(output.speech_position(Some("wide")), Some(Duration::ZERO));
        assert_eq!(output.speech_position(Some("tall")), None);
        let shared = output.clip.as_mut().unwrap().shared.as_mut().unwrap();
        assert!(!shared.advance("wide", 800 + 2 * SAMPLE_RATE, 0));
        assert!(shared.advance("tall", 600, 0));
        assert!(!shared.advance("tall", 600 + SAMPLE_RATE, 0));
        assert!(!shared.advance("unrelated", 0, 0));
        assert_eq!(
            output.speech_position(Some("wide")),
            Some(Duration::from_secs(1))
        );
        assert_eq!(
            output.speech_position(Some("tall")),
            Some(Duration::from_millis(500))
        );
        mix::release(&mut output, "wide", true);
        assert!(output.speech_position(Some("wide")).is_none());
        assert_eq!(output.state, Playback::Playing);
        hub.retire(View::Landscape, &mut output);
        hub.tracks[View::Landscape].job = Some(job("restarted")?);
        assert!(hub.speech(&mut output, "restarted", &key).is_none());
        assert!(hub.speech(&mut output, "wide", &key).is_none());
        mix::release(&mut output, "tall", true);
        assert_eq!(output.state, Playback::Ended);
        let second = offer(&mut output);
        assert!(hub.speech(&mut output, "restarted", &second).is_some());
        assert!(output
            .clip
            .as_mut()
            .unwrap()
            .shared
            .as_mut()
            .unwrap()
            .advance("restarted", 600, 0));
        output.report(MIX, &second, Receipt::Started);
        hub.retire(View::Portrait, &mut output);
        assert!(output.online() && output.pending());
        mix::release(&mut output, "restarted", true);
        assert_eq!(output.state, Playback::Ended);
        hub.retire(View::Landscape, &mut output);
        assert!(!output.online());
        Ok(())
    }

    #[test]
    fn initial_silence_and_isolated_clicks_cannot_reveal_a_cue() {
        let mut pcm = vec![0u8; 4800];
        assert_eq!(voice_onset(&pcm), None);
        pcm[..2].copy_from_slice(&12000i16.to_le_bytes());
        assert_eq!(voice_onset(&pcm), None);
        pcm[2400..]
            .as_chunks_mut::<2>()
            .0
            .fill((-360i16).to_le_bytes());
        assert_eq!(voice_onset(&pcm), Some(1439));
    }

    #[test]
    fn segments_are_scoped_to_the_current_encoder() {
        let id = "abc";
        assert!(valid_segment(id, "pet-abc-1785100000.ts"));
        for bad in [
            "pet-old-1785100000.ts",
            "pet-abc-99999999.ts.tmp",
            "../stream.m3u8",
            "pet-abc--00000000.ts",
            "/etc/passwd",
        ] {
            assert!(!valid_segment(id, bad));
        }
    }
}
