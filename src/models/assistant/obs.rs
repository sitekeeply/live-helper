//! One playback lease and one cue for every enabled OBS layout.
//! Media players have no control endpoints.
use super::{id, Action, App};
use axum::{
    body::{to_bytes, Bytes},
    http::StatusCode,
    Router,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::time::{sleep, timeout, Instant};

#[path = "welcome.rs"]
pub(in crate::models) mod welcome;

#[path = "manual.rs"]
pub(crate) mod manual;

#[cfg(unix)]
#[path = "hls.rs"]
pub(crate) mod hls;

pub(super) fn stream_status(state: &super::Runtime) -> Value {
    #[cfg(unix)]
    {
        use crate::models::pets::View;
        let mut status = state.stream.status(&state.assistant.output, &state.pets);
        for view in View::ALL {
            let path = state.assistant.movement[view]
                .walk
                .as_ref()
                .filter(|w| w.moving());
            status[view.name()]["walking"] = json!(path.is_some());
            if let Some(path) = path {
                if path.manual_in_progress() {
                    status["manual_action"] = json!("walk");
                }
                status["walking"] = json!(true);
            }
        }
        status
    }
    #[cfg(not(unix))]
    {
        let mut status = state.assistant.output.status();
        status["supported"] = json!(false);
        status["connected"] = json!(false);
        status["enabled"] = json!(false);
        status["status"] = json!("off");
        status
    }
}

const LEASE: Duration = Duration::from_secs(3);
const CLAIM: Duration = Duration::from_secs(5);
// Allow the 90 s WAV limit, voice release and one partial encoder frame.
#[cfg(any(unix, test))]
const MAX_PLAY: Duration = Duration::from_secs(91);
const MAX_WAV: usize = 16 * 1024 * 1024;

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Playback {
    #[default]
    Idle,
    Muted,
    Offline,
    Preparing,
    Busy,
    Offered,
    #[cfg(any(unix, test))]
    Starting,
    #[cfg(any(unix, test))]
    Playing,
    #[cfg(any(unix, test))]
    Ended,
    Cancelled,
    Failed,
    Unknown,
}

struct Source {
    #[cfg(any(unix, test))]
    client: String,
    generation: String,
    seen: Instant,
}

pub(super) enum Prepared {
    Quiet(Playback),
    Wav { generation: String, bytes: Bytes },
}

struct Clip {
    #[cfg(any(unix, test))]
    wav: Option<Bytes>,
    until: Instant,
    #[cfg(unix)]
    shared: Option<hls::Speech>,
}

#[derive(Default)]
pub(super) struct Output {
    source: Option<Source>,
    frame: String,
    clip: Option<Clip>,
    state: Playback,
    manual: Option<manual::Line>,
}

impl Output {
    pub(super) fn speech_position(&self, _job: Option<&str>) -> Option<Duration> {
        #[cfg(any(unix, test))]
        if self.state == Playback::Playing {
            let _clip = self.clip.as_ref()?;
            #[cfg(unix)]
            if let Some(shared) = &_clip.shared {
                return shared.position(_job);
            }
            return Some(Duration::ZERO);
        }
        None
    }

    pub(super) fn preparing(&self) -> bool {
        self.state == Playback::Preparing
    }
    pub(super) fn online(&self) -> bool {
        self.source
            .as_ref()
            .is_some_and(|s| s.seen.elapsed() < LEASE)
    }
    fn valid(&self, generation: &str) -> bool {
        self.online()
            && self
                .source
                .as_ref()
                .is_some_and(|s| s.generation == generation)
    }
    fn finish(&mut self, state: Playback) {
        self.finish_manual(state);
        self.clip = None;
        self.state = state;
    }
    pub(super) fn disconnect(&mut self) {
        self.source = None;
        self.cancel_waiting_line();
        if self.clip.is_some() || self.preparing() {
            self.finish(Playback::Unknown);
        }
    }
    fn expire(&mut self) {
        if !self.online() {
            self.disconnect();
        } else if self
            .clip
            .as_ref()
            .is_some_and(|c| Instant::now() >= c.until)
        {
            self.finish(Playback::Unknown);
        }
    }
    pub(super) fn status(&self) -> Value {
        json!({"encoding":self.online(),"playback":self.state,"manual_speech":self.manual_status()})
    }
    pub(super) fn reset(&mut self) {
        self.stop();
        self.finish(Playback::Idle);
        self.frame.clear();
    }
    pub(super) fn stop(&mut self) {
        self.cancel_waiting_line();
        if self.clip.is_some() || self.state == Playback::Preparing {
            self.finish(Playback::Cancelled);
        }
        self.frame.clear();
    }
    // An idle turn became obsolete during synthesis. Do not reset the
    // encoder lease or cancel an operator's waiting manual line.
    pub(super) fn discard_prepared(&mut self) {
        if self.preparing() {
            self.state = Playback::Cancelled;
        }
    }
    pub(super) fn present(&mut self, prepared: Option<Prepared>) {
        self.frame = id();
        match prepared {
            None => {}
            Some(Prepared::Quiet(state)) => self.finish(state),
            Some(Prepared::Wav { generation, bytes }) => {
                // A reload during synthesis does not inherit the old offer.
                if !self.valid(&generation) {
                    self.finish(Playback::Cancelled);
                    return;
                }
                self.state = Playback::Offered;
                #[cfg(not(any(unix, test)))]
                drop(bytes);
                self.clip = Some(Clip {
                    #[cfg(any(unix, test))]
                    wav: Some(bytes),
                    until: Instant::now() + CLAIM,
                    #[cfg(unix)]
                    shared: None,
                });
            }
        }
    }
    pub(super) fn pending(&mut self) -> bool {
        self.expire();
        self.clip.is_some()
    }
}

// The HLS encoder is Unix-only. Its lease and playback protocol are
// also exercised by platform-independent unit tests.
#[cfg(any(unix, test))]
impl Output {
    fn owns(&self, client: &str) -> bool {
        self.source.as_ref().is_some_and(|s| s.client == client)
    }
    pub(super) fn encoder_ready(&mut self, client: &str) {
        self.expire();
        if self.owns(client) {
            self.source.as_mut().unwrap().seen = Instant::now();
        } else if self.source.is_none() {
            self.source = Some(Source {
                client: client.into(),
                generation: id(),
                seen: Instant::now(),
            });
        }
    }
    fn take(&mut self, client: &str, frame: &str) -> Option<Bytes> {
        self.expire();
        if !self.owns(client) || frame != self.frame {
            return None;
        }
        let clip = self.clip.as_mut()?;
        let bytes = clip.wav.take()?;
        self.state = Playback::Starting;
        clip.until = Instant::now() + CLAIM;
        Some(bytes)
    }
    fn report(&mut self, client: &str, frame: &str, event: Receipt) {
        self.expire();
        if !self.owns(client) || self.frame != frame {
            return;
        }
        let Some(clip) = self.clip.as_mut() else {
            return;
        };
        if clip.wav.is_some() {
            return;
        }
        match event {
            Receipt::Started if self.state == Playback::Starting => {
                self.state = Playback::Playing;
                clip.until = Instant::now() + MAX_PLAY;
            }
            Receipt::Started => {}
            Receipt::Ended => self.finish(Playback::Ended),
            Receipt::Failed => self.finish(Playback::Failed),
        }
    }
}

// Synthesis never runs for preview-only subscriptions, silence, visual
// gestures or an absent source. Reuse the workbench permit and temporary
// WAV path, without creating a capability link or a history entry.
pub(super) async fn prepare(app: &App, token: &str, action: &Action) -> Option<Prepared> {
    let Action::Speak { text } = action else {
        return None;
    };
    let (generation, voice_id) = {
        let mut s = app.models.inner.lock().ok()?;
        let feed = &mut s.assistant;
        let active = feed.active.as_ref().filter(|a| a.id == token && a.obs)?;
        if !active.feedback.speak {
            return None;
        }
        let Some(voice_id) = active.voice_id.clone() else {
            return Some(Prepared::Quiet(Playback::Muted));
        };
        let output = &mut feed.output;
        output.expire();
        let Some(source) = output.source.as_ref() else {
            return Some(Prepared::Quiet(Playback::Offline));
        };
        output.state = Playback::Preparing;
        (source.generation.clone(), voice_id)
    };
    Some(render_voice(app, token, text, generation, voice_id).await)
}

fn spoken_line(text: &str) -> String {
    let text = text.trim_end();
    if text.ends_with(char::is_alphanumeric) && text.chars().count() < 1000 {
        format!("{text}。")
    } else {
        text.to_owned()
    }
}

// All three callers share the workbench permit and produce private WAVs.
async fn synthesize_wav(
    app: &App,
    voice: crate::data::Voice,
    text: String,
) -> Result<Bytes, Playback> {
    let response = crate::synthesize(app.clone(), voice, text, None)
        .await
        .map_err(|e| {
            if e.0 == StatusCode::CONFLICT {
                Playback::Busy
            } else {
                Playback::Failed
            }
        })?;
    to_bytes(response.into_body(), MAX_WAV)
        .await
        .map_err(|_| Playback::Failed)
}

// The same bounded, temporary synthesis path serves both sources.
async fn render_voice(
    app: &App,
    token: &str,
    text: &str,
    generation: String,
    voice_id: String,
) -> Prepared {
    let voice = app
        .db
        .lock()
        .ok()
        .and_then(|db| db.voices.iter().find(|v| v.id == voice_id).cloned());
    let Some(voice) = voice else {
        return Prepared::Quiet(Playback::Failed);
    };
    // Give the speech engine an end-of-sentence cue without rewriting
    // the control log or the assistant's bubble.
    let spoken = spoken_line(text);
    let render = async {
        let started = Instant::now();
        loop {
            {
                let s = app.models.inner.lock().map_err(|_| Playback::Failed)?;
                if !(s.assistant.owns(token) || s.assistant.output.manual_owns(token))
                    || !s.assistant.output.preparing()
                    || !s.assistant.output.valid(&generation)
                {
                    return Err(Playback::Cancelled);
                }
            }
            match synthesize_wav(app, voice.clone(), spoken.clone()).await {
                Err(Playback::Busy) if started.elapsed() < Duration::from_secs(2) => {
                    sleep(Duration::from_millis(250)).await;
                }
                result => return result,
            }
        }
    };
    match timeout(Duration::from_secs(30), render).await {
        Ok(Ok(bytes)) => Prepared::Wav { generation, bytes },
        Ok(Err(state)) => Prepared::Quiet(state),
        Err(_) => Prepared::Quiet(Playback::Failed),
    }
}

#[cfg(any(unix, test))]
enum Receipt {
    Started,
    Ended,
    Failed,
}

#[cfg(all(test, unix))]
fn frame(feed: &super::Feed, client: &str) -> Option<Value> {
    frame_for(feed, client, None)
}

#[cfg(unix)]
fn frame_for(feed: &super::Feed, client: &str, job: Option<&str>) -> Option<Value> {
    if feed.output.manual_live() {
        feed.output.speech_position(job)?;
        return feed.output.manual_frame(client);
    }
    let active = feed.active.as_ref()?;
    if !active.obs {
        return None;
    }
    let started = feed.displayed?;
    let row = feed.cue_row().filter(|r| !r.manual)?;
    if !active.feedback.allows(&row.action) {
        return None;
    }
    let output = &feed.output;
    let mut public = serde_json::to_value(&row.action).ok()?;
    public["id"] = json!(output.frame);
    let speech = matches!(row.action, Action::Speak { .. });
    let elapsed = if speech {
        // No visual fallback for a failed, silent, or cancelled spoken
        // cue. A standalone bubble still follows its own display clock.
        output.speech_position(job)?
    } else {
        started.elapsed()
    };
    public["elapsed_ms"] = json!(elapsed.as_millis());
    let step = row
        .playback_motion(elapsed, speech)
        .filter(|_| active.feedback.animate);
    if let Some((index, motion, offset)) = step {
        public["gesture"] = json!(motion);
        public["gesture_index"] = json!(index);
        public["gesture_elapsed_ms"] = json!(offset);
    }
    if speech {
        public["caption"] = json!(active.feedback.bubble);
        public["motion"] = json!(active.feedback.animate);
        if !active.feedback.bubble {
            public["text"] = Value::Null;
        }
        public["audio"] = json!(output.clip.is_some() && output.owns(client));
        public["playback"] = json!(output.state);
    }
    Some(public)
}

pub(crate) fn router() -> Router<App> {
    #[cfg(unix)]
    {
        hls::router()
    }
    #[cfg(not(unix))]
    {
        Router::new()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn offered() -> Output {
        let mut out = Output::default();
        out.encoder_ready("first");
        out.present(Some(Prepared::Wav {
            generation: out.source.as_ref().unwrap().generation.clone(),
            bytes: Bytes::from_static(b"temporary"),
        }));
        out
    }

    #[test]
    fn only_one_encoder_can_claim_once_and_report() {
        let mut out = offered();
        let frame = out.frame.clone();
        out.encoder_ready("second");
        assert!(out.take("second", &frame).is_none());
        assert!(out.take("first", "stale").is_none());
        out.report("first", &frame, Receipt::Ended);
        assert_eq!(out.state, Playback::Offered);
        assert!(out.take("first", &frame).is_some());
        assert!(out.take("first", &frame).is_none());
        out.report("second", &frame, Receipt::Failed);
        assert_eq!(out.state, Playback::Starting);
        out.report("first", &frame, Receipt::Started);
        assert_eq!(out.state, Playback::Playing);
        assert!(out.pending());
        out.report("first", &frame, Receipt::Ended);
        assert_eq!(out.state, Playback::Ended);
        assert!(!out.pending());
        assert!(out.take("first", &frame).is_none());
    }

    #[test]
    fn disconnect_restart_and_stop_discard_every_old_clip() {
        let mut out = offered();
        let key = out.frame.clone();
        let old = out.source.as_ref().unwrap().generation.clone();
        out.disconnect();
        out.encoder_ready("second");
        assert!(!out.pending());
        assert!(out.take("second", &key).is_none());
        out.present(Some(Prepared::Wav {
            generation: old,
            bytes: Bytes::new(),
        }));
        assert_eq!(out.state, Playback::Cancelled);
        assert!(!out.pending());
        let mut out = offered();
        out.source.as_mut().unwrap().seen -= LEASE;
        out.encoder_ready("first");
        assert_eq!(out.state, Playback::Unknown);
        assert!(!out.pending());
        let mut out = offered();
        out.clip.as_mut().unwrap().until = Instant::now();
        assert!(!out.pending());
        let mut out = offered();
        out.stop();
        assert!(out.frame.is_empty() && !out.pending());
        assert!(out.online());
    }

    #[cfg(unix)]
    #[test]
    fn active_agent_owns_silence_and_chooses_the_motion_sequence() -> anyhow::Result<()> {
        use crate::models::pets::{Canvas, WalkArea};
        let (app, _temp) = fixture()?;
        let mut guard = app.models.inner.lock().unwrap();
        let s = &mut *guard;
        let layout = Canvas {
            free_walk: true,
            walk_area: Some(WalkArea {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            }),
            ..Default::default()
        };
        let view = crate::models::pets::View::Landscape;
        s.assistant.movement[view].next_roam = Some(Instant::now());
        assert!(s.assistant.stream_walk(view, layout, false, &[]).is_null());
        assert!(s.assistant.rows.is_empty());
        s.assistant.publish_cue(
            Action::Bubble {
                text: "合成气泡".into(),
            },
            vec!["wave".into(), "happy".into()],
            &s.pets,
            1,
            None,
        );
        let first = frame(&s.assistant, "test").unwrap();
        assert_eq!(first["gesture"], "wave");
        assert_eq!(first["gesture_index"], 0);
        s.assistant.displayed = Some(Instant::now() - Duration::from_millis(1510));
        let next = frame(&s.assistant, "test").unwrap();
        assert_eq!(next["gesture"], "happy");
        assert_eq!(next["gesture_index"], 1);
        assert_eq!(next["text"], first["text"]);
        assert_eq!(next["id"], first["id"]);
        assert!(next["gesture_elapsed_ms"].as_u64().unwrap() < 500);
        s.assistant.active.as_mut().unwrap().feedback.animate = false;
        assert!(frame(&s.assistant, "test")
            .unwrap()
            .get("gesture")
            .is_none());
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_or_cancelled_speech_never_displays_a_caption_or_gesture() -> anyhow::Result<()>
    {
        let (app, _temp) = fixture()?;
        let mut guard = app.models.inner.lock().unwrap();
        let s = &mut *guard;
        s.assistant.output.encoder_ready("test");
        for state in [Playback::Busy, Playback::Failed, Playback::Cancelled] {
            s.assistant.publish_cue(
                Action::Speak {
                    text: "模拟".into(),
                },
                vec!["wave".into()],
                &s.pets,
                1,
                Some(Prepared::Quiet(state)),
            );
            assert!(frame(&s.assistant, "test").is_none());
            assert!(s.assistant.rows.is_empty());
            let panel = app.models.assistant_view(s);
            assert!(panel["active"]["display"].is_null());
            assert_eq!(panel["rows"], json!([]));
        }
        let generation = s
            .assistant
            .output
            .source
            .as_ref()
            .unwrap()
            .generation
            .clone();
        s.assistant.publish_cue(
            Action::Speak {
                text: "模拟".into(),
            },
            vec!["wave".into()],
            &s.pets,
            1,
            Some(Prepared::Wav {
                generation,
                bytes: Bytes::from_static(b"fake"),
            }),
        );
        let key = s.assistant.output.frame.clone();
        assert!(s.assistant.output.take("test", &key).is_some());
        assert!(frame(&s.assistant, "test").is_none());
        s.assistant.output.stop();
        s.assistant.output.report("test", &key, Receipt::Started);
        assert!(s.assistant.rows.is_empty());
        assert!(frame(&s.assistant, "test").is_none());
        s.assistant.publish_cue(
            Action::Bubble {
                text: "独立气泡".into(),
            },
            vec!["happy".into()],
            &s.pets,
            2,
            None,
        );
        let shown = frame(&s.assistant, "test").unwrap();
        assert_eq!(shown["type"], "bubble");
        assert_eq!(shown["gesture"], "happy");
        assert_eq!(s.assistant.rows.len(), 1);
        Ok(())
    }

    #[cfg(unix)]
    pub(in crate::models::assistant) fn fixture() -> anyhow::Result<(App, tempfile::TempDir)> {
        use crate::{engine::Engine, managed::Setup, models::Models, Db, Inner, Paths};
        use std::sync::{Arc, Mutex};
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let paths = Paths {
            data: root.into(),
            refs: root.join("refs"),
            outputs: root.join("outputs"),
            weights: root.join("weights"),
            configured: vec![],
        };
        std::fs::create_dir_all(&paths.outputs)?;
        let mut db = Db::load(&paths)?;
        db.voices = vec![serde_json::from_value(json!({
            "id":"voice-only-on-server","name":"模拟音色","engine":"fixture","speed":1.25
        }))?];
        let script = r#"
import sys, json, wave, math, struct
print('{"loaded":true}',flush=True)
for line in sys.stdin:
    j=json.loads(line)
    assert j["text"] in ("模拟播报。", "模拟长句。", "欢迎来直播间呀！", "欢迎小雨！", "欢迎小雨、小林！") and j["speed"] in (1.25, 0.9)
    with wave.open(j["out"],"wb") as f:
        f.setparams((1,2,16000,0,"NONE","NONE"))
        long_line = j["text"] == "模拟长句。"
        if long_line:
            f.writeframes(bytes(2 * 6400))
        f.writeframes(b"".join(struct.pack("<h",int(6000 * math.sin(i*(0.2 if j["speed"]==1.25 else 0.1)))) for i in range(51200 if long_line else 16000)))
    print('{"ok":true}',flush=True)
"#;
        let engine = Engine::fixture(vec![
            "python3".into(),
            "-IBu".into(),
            "-c".into(),
            script.into(),
        ]);
        let app = Arc::new(Inner {
            models: Models::open(root),
            collector: Default::default(),
            paths,
            setup: Setup::configure(false)?,
            db: Mutex::new(db),
            engines: vec![engine],
            gen: Arc::new(tokio::sync::Semaphore::new(1)),
            uploads: Arc::new(tokio::sync::Semaphore::new(1)),
            compute: Default::default(),
            since: std::time::Instant::now(),
        });
        let (tx, _) = tokio::sync::oneshot::channel();
        {
            let mut s = app.models.inner.lock().unwrap();
            s.assistant.active = Some(super::super::Active {
                id: "private-subscription".into(),
                run_id: "private-run".into(),
                pending: false,
                name: "模拟".into(),
                obs: true,
                voice_id: Some("voice-only-on-server".into()),
                feedback: super::super::Feedback::initial(true),
                feedback_version: 0,
                voice_version: 0,
                after: 0,
                skipped: 0,
                _lifetime: tx,
            });
        }
        Ok((app, temp))
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "isolated Python 3 worker, no model or account"]
    async fn offline_speech_uses_one_saved_voice_without_history() -> anyhow::Result<()> {
        let (app, temp) = fixture()?;
        let root = temp.path();
        let client = crate::id();
        let check = || frame(&app.models.inner.lock().unwrap().assistant, &client);
        assert!(check().is_none());
        let text = Action::Speak {
            text: "模拟播报".into(),
        };
        assert!(matches!(
            prepare(&app, "private-subscription", &text).await,
            Some(Prepared::Quiet(Playback::Offline))
        ));
        app.models
            .inner
            .lock()
            .unwrap()
            .assistant
            .output
            .encoder_ready(&client);
        assert!(prepare(
            &app,
            "private-subscription",
            &Action::Bubble {
                text: "气泡".into()
            }
        )
        .await
        .is_none());
        let prepared = prepare(&app, "private-subscription", &text).await;
        assert!(matches!(prepared, Some(Prepared::Wav { .. })));
        {
            let mut s = app.models.inner.lock().unwrap();
            let s = &mut *s;
            s.assistant.publish(text, &s.pets, 1);
            s.assistant.output.present(prepared);
        }
        assert!(check().is_none(), "offered audio is still invisible");
        let frame = app
            .models
            .inner
            .lock()
            .unwrap()
            .assistant
            .output
            .frame
            .clone();
        let get = || {
            app.models
                .inner
                .lock()
                .unwrap()
                .assistant
                .output
                .take(&client, &frame)
        };
        let bytes = get().unwrap();
        assert!(bytes.starts_with(b"RIFF") && bytes.len() > 8000);
        assert!(get().is_none());
        assert!(check().is_none(), "taking a WAV is not a write receipt");
        let report = |event| {
            app.models
                .inner
                .lock()
                .unwrap()
                .assistant
                .output
                .report(&client, &frame, event)
        };
        report(Receipt::Started);
        let visible = json!({"display":check()});
        assert_eq!(visible["display"]["audio"], true);
        for needle in [
            "voice-only-on-server",
            "private-run",
            "private-subscription",
            "provider",
            "rows",
            "role",
            "reference",
        ] {
            assert!(!visible.to_string().contains(needle));
        }
        report(Receipt::Ended);
        assert!(check().is_none());
        assert!(app.db.lock().unwrap().history.is_empty());
        assert_eq!(std::fs::read_dir(&app.paths.outputs)?.count(), 0);
        assert!(!root.join("history.json").exists());
        assert_eq!(app.gen.available_permits(), 1);
        app.models.collection_ended("private-run");
        assert!(check().is_none());
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "isolated Python 3 worker, no model or account"]
    async fn offline_voice_switch() -> anyhow::Result<()> {
        use super::super::{voice, ChangeVoice};
        use axum::{extract::State, Json};
        let (app, _temp) = fixture()?;
        app.db
            .lock()
            .unwrap()
            .voices
            .push(serde_json::from_value(json!({
                "id":"second","name":"另一模拟音色","engine":"fixture","speed":0.9
            }))?);
        let token = "private-subscription";
        let select = |version, key: &str| {
            voice(
                State(app.clone()),
                Json(ChangeVoice {
                    id: token.into(),
                    version,
                    voice_id: key.to_owned(),
                }),
            )
        };
        let client = crate::id();
        let text = Action::Speak {
            text: "模拟播报".into(),
        };
        app.models
            .inner
            .lock()
            .unwrap()
            .assistant
            .output
            .encoder_ready(&client);
        let first = prepare(&app, token, &text).await;
        let key = {
            let mut guard = app.models.inner.lock().unwrap();
            let s = &mut *guard;
            s.assistant.publish(
                Action::Speak {
                    text: "模拟播报".into(),
                },
                &s.pets,
                1,
            );
            s.assistant.output.present(first);
            s.assistant.queued = 1;
            s.assistant.output.frame.clone()
        };
        let first = {
            let mut s = app.models.inner.lock().unwrap();
            let wav = s.assistant.output.take(&client, &key).unwrap();
            s.assistant.output.report(&client, &key, Receipt::Started);
            wav
        };
        assert_eq!(
            select(0, "missing").await.unwrap_err().0,
            StatusCode::BAD_REQUEST
        );
        let changed = select(0, "second").await.unwrap().0;
        assert_eq!(changed["active"]["voice_id"], "second");
        assert_eq!(changed["active"]["feedback"]["speak"], true);
        assert_eq!(changed["active"]["queued"], 1);
        assert_eq!(changed["active"]["feedback_version"], 0);
        assert_eq!(changed["obs"]["playback"], "playing");
        assert_eq!(select(0, "").await.unwrap_err().0, StatusCode::CONFLICT);
        app.models
            .inner
            .lock()
            .unwrap()
            .assistant
            .output
            .report(&client, &key, Receipt::Ended);
        let Some(Prepared::Wav { bytes: second, .. }) = prepare(&app, token, &text).await else {
            anyhow::bail!("second voice not synthesized");
        };
        assert_eq!(first.len(), second.len());
        assert_ne!(&first[1000..2000], &second[1000..2000]);
        let muted = select(1, "").await.unwrap().0;
        assert_eq!(muted["active"]["feedback"]["speak"], false);
        assert!(muted["active"]["voice_id"].is_null());
        let restored = select(2, "second").await.unwrap().0;
        assert_eq!(restored["active"]["feedback"]["speak"], false);
        assert!(prepare(&app, token, &text).await.is_none());
        assert!(app.db.lock().unwrap().history.is_empty());
        app.models
            .inner
            .lock()
            .unwrap()
            .assistant
            .active
            .as_mut()
            .unwrap()
            .obs = false;
        assert_eq!(select(3, "").await.unwrap_err().0, StatusCode::CONFLICT);
        app.models.collection_ended("private-run");
        assert_eq!(
            select(3, "second").await.unwrap_err().0,
            StatusCode::CONFLICT
        );
        Ok(())
    }

    #[cfg(unix)]
    pub(super) async fn enable_stream(app: &App) -> anyhow::Result<()> {
        let revision = app.models.inner.lock().unwrap().pets.revision().to_owned();
        let cmd = serde_json::from_value(json!({"enabled": true, "revision": revision}))?;
        let _ = crate::models::pets::stream(axum::extract::State(app.clone()), axum::Json(cmd))
            .await
            .map_err(|_| anyhow::anyhow!("could not enable test stream"))?;
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn instant_welcome_respects_the_live_switch_and_never_steals_speech() -> anyhow::Result<()>
    {
        use axum::{extract::State, Json};
        let (app, _temp) = fixture()?;
        enable_stream(&app).await?;
        let room = "private-run";
        let cue = || frame(&app.models.inner.lock().unwrap().assistant, "stream");
        {
            let mut guard = app.models.inner.lock().unwrap();
            let s = &mut *guard;
            s.assistant.active.as_mut().unwrap().pending = true;
            s.assistant.output.encoder_ready("stream");
            s.assistant.publish(
                Action::Speak {
                    text: "模拟播报".into(),
                },
                &s.pets,
                1,
            );
            let out = &mut s.assistant.output;
            out.present(Some(Prepared::Wav {
                generation: out.source.as_ref().unwrap().generation.clone(),
                bytes: Bytes::from_static(b"agent voice"),
            }));
        }
        assert!(cue().is_none());
        {
            let mut state = app.models.inner.lock().unwrap();
            let out = &mut state.assistant.output;
            let key = out.frame.clone();
            assert!(out.take("stream", &key).is_some());
            out.report("stream", &key, Receipt::Started);
        }
        let before = cue().unwrap();
        assert_eq!(before["audio"], true);
        let playback = app.models.playback.lock().await;
        app.models.viewer_arrived("previous", 1, &["小雨"]);
        app.models.viewer_arrived(room, 0, &["小雨"]);
        assert_eq!(app.models.inner.lock().unwrap().assistant.rows.len(), 1);
        app.models.viewer_arrived(room, 1, &["小雨"]);
        app.models.viewer_arrived(room, 1, &["小雨"]);
        app.models.viewer_arrived(room, 2, &["小雨"]);
        {
            let s = app.models.inner.lock().unwrap();
            let feed = &s.assistant;
            assert!(feed.active.as_ref().unwrap().pending);
            assert_eq!(feed.rows.len(), 2);
            assert!(feed.rows[0].instant_join);
            assert_eq!(feed.greeting_frame().unwrap()["action"], "wave");
            assert_eq!(feed.greeted_in(0, 2).as_deref(), Some("wave"));
            assert_eq!(feed.greeted_in(2, 3), None);
        }
        drop(playback);
        let after = cue().unwrap();
        assert_eq!(after["id"], before["id"]);
        assert_eq!(after["text"], before["text"]);
        assert_eq!(after["audio"], true);

        for enabled in [false, true] {
            let revision = app
                .models
                .inner
                .lock()
                .unwrap()
                .preferences
                .revision()
                .to_owned();
            let cmd = serde_json::from_value(json!({"revision":revision,"instant_join":enabled}))?;
            let Json(saved) = crate::models::preferences::update(State(app.clone()), Json(cmd))
                .await
                .unwrap();
            assert_eq!(saved["settings"]["instant_join"], enabled);
            assert!(app
                .models
                .inner
                .lock()
                .unwrap()
                .assistant
                .greeting_frame()
                .is_none());
            app.models
                .viewer_arrived(room, if enabled { 4 } else { 3 }, &["小雨"]);
            let s = app.models.inner.lock().unwrap();
            assert_eq!(s.assistant.greeting_frame().is_some(), enabled);
        }
        {
            let mut s = app.models.inner.lock().unwrap();
            s.assistant.cancel_greeting();
            s.assistant.active.as_mut().unwrap().feedback.animate = false;
        }
        app.models.viewer_arrived(room, 5, &["小雨"]);
        assert!(app
            .models
            .inner
            .lock()
            .unwrap()
            .assistant
            .greeting_frame()
            .is_none());
        app.models.collection_ended(room);
        app.models.viewer_arrived(room, 6, &["小雨"]);
        assert!(app.models.inner.lock().unwrap().assistant.rows.is_empty());
        Ok(())
    }

    #[cfg(unix)]
    fn operator_line(app: &App) -> impl std::future::Future<Output = crate::R<axum::Json<Value>>> {
        let cmd = json!({"voice_id":"voice-only-on-server","text":"  模拟播报 "});
        manual::speak(
            axum::extract::State(app.clone()),
            axum::Json(serde_json::from_value(cmd).unwrap()),
        )
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn manual_speech_waits_and_cancels_without_interrupting_agent() -> anyhow::Result<()> {
        use axum::{extract::State, http::StatusCode, Json};
        let (app, _temp) = fixture()?;
        let slot = app.models.playback.lock().await;
        assert_eq!(
            operator_line(&app).await.unwrap_err().0,
            StatusCode::BAD_REQUEST
        );
        enable_stream(&app).await?;
        assert_eq!(
            operator_line(&app).await.unwrap_err().0,
            StatusCode::CONFLICT
        );
        app.models
            .inner
            .lock()
            .unwrap()
            .preferences
            .live_voice(Some("voice-only-on-server"))
            .unwrap();
        assert_eq!(
            operator_line(&app).await.unwrap_err().0,
            StatusCode::SERVICE_UNAVAILABLE
        );
        {
            let mut s = app.models.inner.lock().unwrap();
            let out = &mut s.assistant.output;
            out.encoder_ready("encoder");
            out.present(Some(Prepared::Wav {
                generation: out.source.as_ref().unwrap().generation.clone(),
                bytes: Bytes::from_static(b"agent audio"),
            }));
        }
        let Json(line) = operator_line(&app).await.unwrap();
        let status = || {
            app.models
                .inner
                .lock()
                .unwrap()
                .assistant
                .output
                .manual_status()
                .unwrap()
        };
        assert_eq!(status(), json!({"id":line["id"],"state":"queued"}));
        assert_eq!(
            operator_line(&app).await.unwrap_err().0,
            StatusCode::CONFLICT
        );
        let cancel = |data| {
            manual::stop_speech(
                State(app.clone()),
                Json(serde_json::from_value(data).unwrap()),
            )
        };
        assert_eq!(
            cancel(json!({"id":"stale"})).await.unwrap_err().0,
            StatusCode::CONFLICT
        );
        let _ = cancel(line).await.unwrap();
        drop(slot);
        tokio::task::yield_now().await;
        assert_eq!(status()["state"], "cancelled");
        let mut s = app.models.inner.lock().unwrap();
        let out = &mut s.assistant.output;
        assert_eq!(out.state, Playback::Offered);
        assert_eq!(
            out.take("encoder", &out.frame.clone()).unwrap(),
            b"agent audio"[..]
        );
        assert!(!out.manual_busy());
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "loopback HLS + sandboxed Chromium + FFmpeg + synthetic TTS only"]
    async fn offline_obs_hls_audio_video() -> anyhow::Result<()> {
        check_hls(false).await
    }

    #[cfg(unix)]
    #[tokio::test]
    #[ignore = "loopback HLS + sandboxed Chromium + FFmpeg + synthetic TTS only"]
    async fn offline_manual_speech_hls() -> anyhow::Result<()> {
        check_hls(true).await
    }

    #[cfg(unix)]
    async fn check_hls(operator: bool) -> anyhow::Result<()> {
        use std::process::Stdio;
        use tokio::process::Command;
        let (app, temp) = fixture()?;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/stream.m3u8", listener.local_addr()?);
        let server = router().with_state(app.clone());
        let handle = tokio::spawn(async move { axum::serve(listener, server).await.unwrap() });
        // Exercise the service-owned clock at a non-default rate. No
        // browser or playlist request should be needed to arm the output.
        let revision = app.models.inner.lock().unwrap().pets.revision().to_owned();
        let config = serde_json::from_value(json!({
            "revision":revision,"canvas":{"width":1920,"height":1080,
            "x":1584,"y":744,"size":288,"color":"green","fps":10}
        }))?;
        let _ = crate::models::pets::arrange(axum::extract::State(app.clone()), axum::Json(config))
            .await
            .map_err(|_| anyhow::anyhow!("cannot set test canvas"))?;
        enable_stream(&app).await?;
        if !operator {
            let revision = app.models.inner.lock().unwrap().pets.revision().to_owned();
            let cmd = serde_json::from_value(
                json!({"enabled":true,"revision":revision,"view":"portrait"}),
            )?;
            let _ = crate::models::pets::stream(axum::extract::State(app.clone()), axum::Json(cmd))
                .await
                .map_err(|_| anyhow::anyhow!("cannot activate portrait"))?;
        }
        let web = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let clock = tokio::spawn(hls::supervise(app.clone(), web.local_addr()?));
        hls::wait_for_output(&app, "private-subscription").await;
        {
            let s = app.models.inner.lock().unwrap();
            let state = stream_status(&s);
            assert_eq!(state["connected"], false);
            assert_eq!(state["encoding"], true);
        }
        let record = |url: &str, name: &str| {
            let file = temp.path().join(name);
            let player = Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-threads",
                    "1",
                    "-analyzeduration",
                    "300000",
                    "-probesize",
                    "131072",
                    "-i",
                    url,
                    "-t",
                    "8",
                    "-map",
                    "0:a:0",
                    "-map",
                    "0:v:0",
                    "-c",
                    "copy",
                    "-f",
                    "mpegts",
                ])
                .arg(&file)
                .stdin(Stdio::null())
                .kill_on_drop(true)
                .spawn()?;
            Ok::<_, std::io::Error>((file, player))
        };
        let (file, player) = record(&url, "recording.ts")?;
        let portrait = (!operator)
            .then(|| record(&format!("{url}?streamid=portrait"), "portrait.ts"))
            .transpose()?;
        timeout(Duration::from_secs(15), async {
            loop {
                let status = stream_status(&app.models.inner.lock().unwrap());
                if status["landscape"]["connected"] == true
                    && (operator || status["portrait"]["connected"] == true)
                {
                    break;
                }
                sleep(Duration::from_millis(60)).await;
            }
        })
        .await?;
        if operator {
            // No assistant, room, automatic speech, or open control page.
            app.models.collection_ended("private-run");
            {
                let mut s = app.models.inner.lock().unwrap();
                s.preferences
                    .live_voice(Some("voice-only-on-server"))
                    .unwrap();
                s.preferences
                    .live_feedback(super::super::Feedback::initial(false), true)
                    .unwrap();
            }
            let axum::Json(ticket) = operator_line(&app).await.unwrap();
            assert_eq!(ticket.as_object().unwrap().len(), 1);
        } else {
            let publish = |action, clip| {
                let mut s = app.models.inner.lock().unwrap();
                let s = &mut *s;
                let gestures = match action {
                    Action::Bubble { .. } => vec!["happy".into()],
                    Action::Speak { .. } => vec!["wave".into(), "happy".into()],
                    _ => vec![],
                };
                s.assistant.publish_cue(action, gestures, &s.pets, 1, clip);
            };
            // A real join uses the separate pose channel while the model
            // is pending. No AI reply is involved in these first frames.
            app.models
                .inner
                .lock()
                .unwrap()
                .assistant
                .active
                .as_mut()
                .unwrap()
                .pending = true;
            app.models.viewer_arrived("private-run", 1, &["小雨"]);
            app.models.viewer_arrived("private-run", 2, &["小雨"]);
            {
                let guard = app.models.inner.lock().unwrap();
                let feed = &guard.assistant;
                assert_eq!(feed.rows.len(), 1);
                assert_eq!(feed.greeting_frame().unwrap()["action"], "wave");
                assert!(feed.displayed.is_none());
            }
            sleep(Duration::from_millis(1550)).await;
            publish(
                Action::Bubble {
                    text: "欢迎来到直播间".into(),
                },
                None,
            );
            sleep(Duration::from_millis(1250)).await;
            let speech = Action::Speak {
                text: "模拟播报".into(),
            };
            let prepared = prepare(&app, "private-subscription", &speech).await;
            assert!(matches!(prepared, Some(Prepared::Wav { .. })));
            publish(speech, prepared);
        }
        timeout(Duration::from_secs(5), async {
            loop {
                let playback = app.models.inner.lock().unwrap().assistant.output.state;
                if playback == Playback::Ended {
                    break;
                }
                assert!(!matches!(
                    playback,
                    Playback::Unknown | Playback::Failed | Playback::Cancelled
                ));
                sleep(Duration::from_millis(30)).await;
            }
        })
        .await?;
        app.models.inner.lock().unwrap().assistant.displayed = None;
        let output = timeout(Duration::from_secs(15), player.wait_with_output()).await??;
        assert!(output.status.success());
        verify_recording(&app, &file, operator, false).await?;
        if let Some((file, player)) = portrait {
            let result = timeout(Duration::from_secs(15), player.wait_with_output()).await??;
            assert!(result.status.success());
            verify_recording(&app, &file, false, true).await?;
        }
        assert!(app.db.lock().unwrap().history.is_empty());
        app.models.collection_ended("private-run");
        assert!(app.models.inner.lock().unwrap().assistant.active.is_none());
        assert!(app.models.inner.lock().unwrap().assistant.output.online());
        clock.abort();
        let _ = clock.await;
        handle.abort();
        Ok(())
    }

    #[cfg(unix)]
    async fn verify_recording(
        app: &App,
        file: &std::path::Path,
        operator: bool,
        portrait: bool,
    ) -> anyhow::Result<()> {
        use tokio::process::Command;
        let samples = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(file)
            .args([
                "-map", "0:a:0", "-ar", "48000", "-ac", "1", "-f", "s16le", "pipe:1",
            ])
            .output()
            .await?;
        assert!(samples.status.success());
        let audible: Vec<_> = samples
            .stdout
            .chunks(9600)
            .enumerate()
            .filter_map(|(n, block)| {
                let (samples, _) = block.as_chunks::<2>();
                samples
                    .iter()
                    .any(|&sample| i16::from_le_bytes(sample).unsigned_abs() > 2000)
                    .then_some(n)
            })
            .collect();
        assert!(
            (10..=12).contains(&audible.len()),
            "expected 1s of audio: {audible:?}"
        );
        assert_eq!(
            audible.last().unwrap() - audible.first().unwrap() + 1,
            audible.len()
        );
        // Downsample frames and inspect the separate caption area. The
        // original 288px pet square must be visible even while text is up.
        let (filter, top) = if portrait {
            ("fps=10,scale=180:320", 180 * 264 * 3)
        } else {
            ("fps=10,scale=320:180", 320 * 124 * 3)
        };
        let images = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-threads", "1", "-i"])
            .arg(file)
            .args([
                "-map", "0:v:0", "-vf", filter, "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1",
            ])
            .output()
            .await?;
        assert!(images.status.success());
        let mut with_caption = Vec::new();
        let mut wave = std::collections::HashSet::new();
        let (frames, _) = images.stdout.as_chunks::<{ 320 * 180 * 3 }>();
        for (i, frame) in frames.iter().enumerate() {
            let count = |rows: &[u8]| {
                let (pixels, _) = rows.as_chunks::<3>();
                pixels.iter().filter(|p| p[0] > 120 && p[2] > 120).count()
            };
            assert!(count(&frame[top..]) > 350, "pet missing on frame {i}");
            if count(&frame[..top]) > 80 {
                with_caption.push(i)
            }
            if (13..24).contains(&i) {
                wave.insert(frame[top..].iter().map(|&v| v as usize).sum::<usize>());
            }
        }
        if operator {
            let state = app.models.inner.lock().unwrap();
            let feed = &state.assistant;
            assert!(feed.active.is_none());
            assert_eq!(feed.rows.len(), 1);
            assert!(feed.rows[0].manual);
            let row = serde_json::to_value(&feed.rows[0])?;
            assert_eq!(row["text"], "模拟播报");
            assert_eq!(row["type"], "speak");
            assert_eq!(row["manual"], true);
            assert!(feed
                .stage(
                    crate::models::pets::View::Landscape,
                    state.pets.canvas().unwrap(),
                    state.pets.selected()
                )
                .recent
                .is_empty());
            assert_eq!(feed.output.manual_status().unwrap()["state"], "ended");
            assert!(!feed.output.manual_busy());
            assert!(!feed.output.status().to_string().contains("模拟播报"));
            assert!(
                with_caption.is_empty(),
                "manual speech must never display a bubble"
            );
        } else {
            assert!(wave.len() > 3);
            assert!(with_caption.len() >= 16);
            assert!(audible.iter().filter(|i| with_caption.contains(i)).count() >= 9);
        }
        eprintln!("HLS portrait={portrait} verified, audio in tenths of a second {audible:?}, captions {with_caption:?}");
        if let Some(dir) = std::env::var_os("LIVE_HELPER_TEST_PREVIEW_DIR") {
            let name = if operator {
                "hls-manual-synthetic.ts"
            } else if portrait {
                "hls-portrait-synthetic.ts"
            } else {
                "hls-synthetic.ts"
            };
            let path = std::path::Path::new(&dir).join(name);
            if !path.exists() {
                std::fs::copy(file, path)?;
            }
        }
        Ok(())
    }
}
