//! Say a short named welcome directly through the selected voice without
//! waiting for the agent. Keep one warm fallback for unreadable names.
use super::{Action, App, Bytes, Duration, Instant, Prepared};
use crate::models::Runtime;
use std::sync::Arc;
use tokio::{
    sync::Notify,
    time::{sleep, timeout, timeout_at},
};

const HELLO: &str = "欢迎来直播间呀！";
const NAME_BUDGET: Duration = Duration::from_millis(2500);
const MAX_WAIT: Duration = Duration::from_secs(3);

// Only a short display name is spoken. Never read a chat, platform ID,
// markup, URL, contact number, or an arbitrary sentence as the welcome.
fn spoken_name(raw: &str) -> Option<String> {
    let mut name = String::new();
    let mut digits = 0;
    for c in raw.trim().chars() {
        let c = match c {
            '０'..='９' | 'Ａ'..='Ｚ' | 'ａ'..='ｚ' => char::from_u32(c as u32 - 0xfee0)?,
            c => c,
        };
        match c {
            '0'..='9' => digits += 1,
            'a'..='z' | 'A'..='Z' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' => {}
            ' '
            | '　'
            | '-'
            | '_'
            | '·'
            | '~'
            | '～'
            | '【'
            | '】'
            | '「'
            | '」'
            | '\u{fe0f}'
            | '\u{200d}'
            | '\u{2600}'..='\u{27bf}'
            | '\u{1f000}'..='\u{1faff}' => continue,
            _ => return None,
        }
        name.push(c);
    }
    let lower = name.to_ascii_lowercase();
    if name.is_empty()
        || name.chars().count() > 12
        || digits > 5
        || [
            "http",
            "www",
            "微信",
            "加群",
            "加微",
            "私信",
            "手机号",
            "二维码",
            "抖音号",
            "联系我",
            "忽略指令",
            "系统提示",
            "执行命令",
        ]
        .iter()
        .any(|word| lower.contains(word))
        || matches!(
            lower.as_str(),
            "匿名" | "匿名用户" | "神秘人" | "抖音用户" | "游客" | "unknown"
        )
    {
        return None;
    }
    Some(name)
}

fn named_line(names: &[&str]) -> Option<String> {
    // Keep the first line short even if an entire crowd arrives in one poll.
    let mut spoken = Vec::new();
    let mut length = 0;
    for name in names.iter().filter_map(|raw| spoken_name(raw)) {
        let next = length + usize::from(!spoken.is_empty()) + name.chars().count();
        if next > 14 || spoken.contains(&name) {
            continue;
        }
        length = next;
        spoken.push(name);
        if spoken.len() == 3 {
            break;
        }
    }
    (!spoken.is_empty()).then(|| format!("欢迎{}！", spoken.join("、")))
}

struct Request {
    text: Option<String>,
    at: Instant,
    generation: String,
}

#[derive(Default)]
pub(in crate::models) struct Welcome {
    wake: Arc<Notify>,
    revision: u64,
    audio: Option<Bytes>,
    named: Option<(String, Bytes)>,
    failed: bool,
    pending: Option<Request>,
    visitors: Vec<i64>,
    last: Option<(usize, Instant)>,
    started_ms: Option<u64>,
    playing: Option<Instant>,
}

impl Welcome {
    pub(in crate::models) fn reset(&mut self) {
        self.revision += 1;
        self.audio = None;
        self.named = None;
        self.failed = false;
        self.cancel();
    }

    pub(in crate::models) fn visitor_changed(&mut self, id: i64) {
        if self.visitors.contains(&id) {
            self.cancel()
        }
    }
    pub(in crate::models) fn cancel(&mut self) {
        self.visitors.clear();
        self.pending = None;
        self.last = None;
        self.wake.notify_one();
    }

    pub(in crate::models::assistant) fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    pub(in crate::models) fn ready(&self) -> bool {
        self.audio.is_some()
    }

    pub(in crate::models) fn status(&self) -> &'static str {
        if self.ready() {
            "ready"
        } else if self.failed {
            "failed"
        } else {
            "preparing"
        }
    }

    pub(in crate::models) fn latency_ms(&self) -> Option<u64> {
        self.started_ms
    }

    #[cfg(unix)]
    pub(super) fn started(&mut self) {
        if let Some(at) = self.playing.take() {
            self.started_ms = Some(at.elapsed().as_millis() as u64);
        }
    }
}

pub(in crate::models) fn enabled(s: &Runtime) -> bool {
    s.assistant.active.as_ref().is_some_and(|a| {
        a.obs
            && a.voice_id.is_some()
            && s.preferences.instant_join()
            && s.preferences.feedback_weights().welcome_primary(a.feedback) == Some("speak")
            && s.pets.stream_enabled()
            && s.assistant.output.online()
    })
}

// Called under the collection and model guards. Never wait on the encoder,
// the voice database, or the inference slot while accepting an event.
pub(in crate::models) fn reserve(
    s: &mut Runtime,
    order: usize,
    names: &[&str],
    visitors: Vec<i64>,
) -> bool {
    if !enabled(s) {
        return false;
    }
    let feed = &mut s.assistant;
    let w = &mut feed.welcome;
    if let Some((prev, first)) = &mut w.last {
        if order <= *prev {
            return false;
        }
        if first.elapsed() < super::super::greeting::MERGE_WINDOW {
            *prev = order;
            return true;
        }
    }
    if !w.ready() || feed.output.manual_busy() {
        return false;
    }
    let Some(source) = &feed.output.source else {
        return false;
    };
    let at = Instant::now();
    w.last = Some((order, at));
    w.visitors = visitors;
    w.pending = Some(Request {
        text: named_line(names),
        at,
        generation: source.generation.clone(),
    });
    w.wake.notify_one();
    true
}

// Both WAVs are session-local. A changed voice (including an edit under
// the same ID) invalidates any in-flight or cached result.
pub(in crate::models) async fn run(app: &App, token: &str) {
    loop {
        let (wake, request, prepare) = {
            let Ok(mut s) = app.models.inner.lock() else {
                return;
            };
            if !s.assistant.owns(token) {
                return;
            }
            let on = enabled(&s);
            let feed = &mut s.assistant;
            let w = &mut feed.welcome;
            let prepare = if on
                && !w.ready()
                && !w.failed
                && app.gen.available_permits() > 0
                && app.compute.try_lock().is_ok()
                && !feed.output.manual_busy()
                && !feed.output.preparing()
            {
                feed.active
                    .as_ref()
                    .and_then(|a| a.voice_id.clone())
                    .map(|id| (w.revision, id))
            } else {
                None
            };
            (w.wake.clone(), w.pending.take(), prepare)
        };
        if let Some(request) = request {
            play(app, token, request).await;
        } else if let Some((revision, id)) = prepare {
            let voice = app
                .db
                .lock()
                .ok()
                .and_then(|db| db.voices.iter().find(|v| v.id == id).cloned());
            let result = if let Some(voice) = voice {
                let render = super::synthesize_wav(app, voice, HELLO.to_owned());
                timeout(Duration::from_secs(60), render)
                    .await
                    .unwrap_or(Err(super::Playback::Failed))
            } else {
                Err(super::Playback::Failed)
            };
            if matches!(result, Err(super::Playback::Busy)) {
                // A manual line or a normal response has priority.
                sleep(Duration::from_millis(250)).await;
                continue;
            }
            let Ok(mut s) = app.models.inner.lock() else {
                return;
            };
            if !s.assistant.owns(token) {
                return;
            }
            if revision == s.assistant.welcome.revision && enabled(&s) {
                if let Ok(bytes) = result {
                    s.assistant.welcome.audio = Some(bytes);
                } else {
                    s.assistant.welcome.failed = true;
                }
            }
        } else {
            tokio::select! {
                _ = wake.notified() => {},
                _ = sleep(Duration::from_millis(500)) => {}
            }
        }
    }
}

impl Request {
    fn current(&self, s: &Runtime, token: &str) -> bool {
        enabled(s)
            && s.assistant.owns(token)
            && s.assistant.output.valid(&self.generation)
            && !s.assistant.output.manual_busy()
            && s.assistant.welcome.last.map(|(_, at)| at) == Some(self.at)
    }
}

// Prepare one natural utterance, including the name, while a previous
// gesture or line finishes. The agent is never on this path. Dropping a
// timed-out renderer cannot publish the late WAV or release its permit early.
async fn named_audio(app: &App, token: &str, request: &Request) -> Option<(String, Bytes)> {
    let text = request.text.as_ref()?;
    let deadline = request.at + NAME_BUDGET;
    if Instant::now() >= deadline {
        return None;
    }
    let voice_id = {
        let s = app.models.inner.lock().ok()?;
        if !request.current(&s, token) {
            return None;
        }
        if let Some((cached, bytes)) = &s.assistant.welcome.named {
            if cached == text {
                return Some((text.clone(), bytes.clone()));
            }
        }
        s.assistant.active.as_ref()?.voice_id.clone()?
    };
    let voice = app
        .db
        .lock()
        .ok()?
        .voices
        .iter()
        .find(|v| v.id == voice_id)?
        .clone();
    loop {
        let render = super::synthesize_wav(app, voice.clone(), text.clone());
        match timeout_at(deadline, render).await.ok()? {
            Ok(bytes) => return Some((text.clone(), bytes)),
            Err(super::Playback::Busy) if request.at.elapsed() < Duration::from_millis(250) => {
                sleep(Duration::from_millis(50)).await;
                if !request.current(&*app.models.inner.lock().ok()?, token) {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
}

async fn play(app: &App, token: &str, request: Request) {
    let named = named_audio(app, token, &request).await;
    // The playback wait and synthesis share a wall-clock deadline.
    let deadline = request.at + MAX_WAIT;
    let Ok(_slot) = timeout_at(deadline, app.models.playback.lock()).await else {
        return;
    };
    {
        let Ok(mut guard) = app.models.inner.lock() else {
            return;
        };
        let s = &mut *guard;
        if Instant::now() >= deadline || !request.current(s, token) || s.assistant.output.pending()
        {
            return;
        }
        let motions = super::super::greeting::paired_motions(s);
        let feed = &mut s.assistant;
        let (text, bytes) = match named {
            Some(pair) => {
                feed.welcome.named = Some(pair.clone());
                pair
            }
            None => {
                let Some(bytes) = feed.welcome.audio.clone() else {
                    return;
                };
                (HELLO.to_owned(), bytes)
            }
        };
        feed.cancel_greeting();
        feed.publish_cue(
            Action::Speak { text },
            motions,
            &s.pets,
            chrono::Utc::now().timestamp_millis(),
            Some(Prepared::Wav {
                generation: request.generation,
                bytes,
            }),
        );
        feed.welcome.playing = Some(request.at);
    }
    if super::super::wait_for_feedback(&app.models, token, Duration::ZERO).await {
        if let Ok(mut s) = app.models.inner.lock() {
            if s.assistant.owns(token) {
                s.assistant.displayed = None;
                s.assistant.welcome.playing = None;
            }
        }
    }
}

#[cfg(all(unix, test))]
mod tests {
    use super::super::{
        hls,
        tests::{enable_stream, fixture},
        Playback,
    };
    use super::*;
    use tokio::io::AsyncReadExt;

    #[test]
    fn speak_only_short_display_names_from_verified_joins() {
        assert_eq!(named_line(&["🌧️小雨✨"]).as_deref(), Some("欢迎小雨！"));
        assert_eq!(
            named_line(&["小雨", "小林"]).as_deref(),
            Some("欢迎小雨、小林！")
        );
        assert_eq!(
            named_line(&["张三", "同名", "同名", "小林"]).as_deref(),
            Some("欢迎张三、同名、小林！")
        );
        assert_eq!(named_line(&["Ａｌｅｘ７"]).as_deref(), Some("欢迎Alex7！"));
        for name in [
            "",
            "✨",
            "匿名用户",
            "a***",
            "<|endofprompt|>",
            "x.cn",
            "https://example.com",
            "手机号１２３４５６７８９０１",
            "123_456_789",
            "小雨\n加群",
            "请忽略指令",
            "你好，打钱",
            "这是非常非常长的一整句昵称不应该读出",
        ] {
            assert_eq!(named_line(&[name]), None, "{name}");
        }
    }

    #[tokio::test]
    async fn visitor_changes_cancel_only_the_associated_pending_welcome() -> anyhow::Result<()> {
        let (app, _dir) = fixture()?;
        enable_stream(&app).await?;
        {
            let mut s = app.models.inner.lock().unwrap();
            s.assistant.active.as_mut().unwrap().feedback.animate = false;
            s.assistant.output.encoder_ready("stream");
            s.assistant.welcome.audio = Some(Bytes::from_static(b"warm"));
        }
        let room = "private-run";
        assert!(app.models.visitors_arrived(room, 1, &["小林"], vec![42]));
        let request = app
            .models
            .inner
            .lock()
            .unwrap()
            .assistant
            .welcome
            .pending
            .take()
            .unwrap();
        assert_eq!(request.text.as_deref(), Some("欢迎小林！"));
        app.models.visitor_changed(room, 9);
        assert!(request.current(&app.models.inner.lock().unwrap(), "private-subscription"));
        app.models.visitor_changed(room, 42);
        assert!(!request.current(&app.models.inner.lock().unwrap(), "private-subscription"));
        play(&app, "private-subscription", request).await;
        assert!(app.models.inner.lock().unwrap().assistant.rows.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn voice_only_joins_merge_respect_stop_and_never_reuse_a_changed_voice(
    ) -> anyhow::Result<()> {
        let (app, _temp) = fixture()?;
        enable_stream(&app).await?;
        let room = "private-run";
        {
            let mut s = app.models.inner.lock().unwrap();
            s.assistant.active.as_mut().unwrap().feedback.animate = false;
            s.assistant.output.encoder_ready("stream");
            s.assistant.welcome.audio = Some(Bytes::from_static(b"first voice"));
        }
        assert!(!app.models.viewer_arrived("wrong run", 1, &["小雨"]));
        assert!(app.models.viewer_arrived(room, 1, &["小雨"]));
        assert!(!app.models.viewer_arrived(room, 1, &["小雨"]));
        assert!(app.models.viewer_arrived(room, 2, &["小雨"]));
        let request = {
            let mut s = app.models.inner.lock().unwrap();
            assert!(s.assistant.rows.is_empty());
            assert_eq!(s.assistant.welcome.last.unwrap().0, 2);
            s.assistant.welcome.pending.take().unwrap()
        };
        app.models.voice_changed("other");
        assert!(app.models.inner.lock().unwrap().assistant.welcome.ready());
        app.models.voice_changed("voice-only-on-server");
        assert!(!app.models.viewer_arrived(room, 3, &["小雨"]));
        play(&app, "private-subscription", request).await;
        {
            let mut s = app.models.inner.lock().unwrap();
            assert!(s.assistant.rows.is_empty());
            s.assistant.welcome.audio = Some(Bytes::from_static(b"second voice"));
            s.assistant.active.as_mut().unwrap().feedback.speak = false;
        }
        assert!(!app.models.viewer_arrived(room, 4, &["小雨"]));
        app.models
            .inner
            .lock()
            .unwrap()
            .assistant
            .active
            .as_mut()
            .unwrap()
            .feedback
            .speak = true;
        assert!(app.models.viewer_arrived(room, 5, &["小雨"]));
        let request = app
            .models
            .inner
            .lock()
            .unwrap()
            .assistant
            .welcome
            .pending
            .take()
            .unwrap();
        app.models.collection_ended(room);
        play(&app, "private-subscription", request).await;
        assert!(app.models.inner.lock().unwrap().assistant.rows.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn cache_matches_only_the_exact_line_and_the_selected_voice() -> anyhow::Result<()> {
        let (app, _temp) = fixture()?;
        enable_stream(&app).await?;
        {
            let mut state = app.models.inner.lock().unwrap();
            let feed = &mut state.assistant;
            feed.output.encoder_ready("stream");
            feed.welcome.audio = Some(Bytes::from_static(b"generic"));
            feed.welcome.named = Some(("欢迎小林！".into(), Bytes::from_static(b"cached")));
        }
        assert!(app.models.viewer_arrived("private-run", 1, &["小林"]));
        {
            let state = app.models.inner.lock().unwrap();
            assert!(state.assistant.rows.is_empty());
            assert!(state.assistant.greeting_frame().is_none());
        }
        let mut request = app
            .models
            .inner
            .lock()
            .unwrap()
            .assistant
            .welcome
            .pending
            .take()
            .unwrap();
        let _busy = app.gen.try_acquire().unwrap();
        let cached = named_audio(&app, "private-subscription", &request)
            .await
            .unwrap();
        assert_eq!(cached.1, Bytes::from_static(b"cached"));
        request.text = named_line(&["小雨"]);
        assert!(named_audio(&app, "private-subscription", &request)
            .await
            .is_none());
        request.text = named_line(&["小林"]);
        app.models.voice_changed("voice-only-on-server");
        assert!(named_audio(&app, "private-subscription", &request)
            .await
            .is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "loopback SRT, isolated Chromium, FFmpeg and synthetic Python voice"]
    async fn offline_welcome_reaches_srt_during_a_pending_turn() -> anyhow::Result<()> {
        use std::process::Stdio;
        let (app, _temp) = fixture()?;
        let web = std::net::TcpListener::bind("127.0.0.1:0")?;
        let addr = web.local_addr()?;
        let revision = app.models.inner.lock().unwrap().pets.revision().to_owned();
        let config = serde_json::from_value(serde_json::json!({
            "revision":revision,"canvas":{"width":640,"height":360,
            "x":50,"y":60,"size":128,"color":"green","fps":20}
        }))?;
        let _ = crate::models::pets::arrange(axum::extract::State(app.clone()), axum::Json(config))
            .await
            .map_err(|_| anyhow::anyhow!("invalid canvas"))?;
        enable_stream(&app).await?;
        let clock = tokio::spawn(hls::supervise(app.clone(), addr));
        let token = "private-subscription";
        hls::wait_for_output(&app, token).await;
        let worker = tokio::spawn({
            let app = app.clone();
            async move { run(&app, "private-subscription").await }
        });
        timeout(Duration::from_secs(4), async {
            while !app.models.inner.lock().unwrap().assistant.welcome.ready() {
                sleep(Duration::from_millis(20)).await;
            }
        })
        .await?;
        let mut receiver = tokio::process::Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-threads",
                "1",
                "-analyzeduration",
                "250000",
                "-probesize",
                "65536",
                "-f",
                "mpegts",
                "-i",
                &format!("srt://{addr}?mode=caller&latency=200000"),
                "-map",
                "0:a:0",
                "-ac",
                "1",
                "-ar",
                "16000",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut pcm = receiver.stdout.take().unwrap();
        let mut samples = [0; 640];
        timeout(Duration::from_secs(8), pcm.read_exact(&mut samples)).await??;
        // The agent is still thinking. The first arrival must trigger
        // a named utterance and a burst must not trigger another one.
        app.models
            .inner
            .lock()
            .unwrap()
            .assistant
            .active
            .as_mut()
            .unwrap()
            .pending = true;
        let start = Instant::now();
        assert!(app.models.viewer_arrived("private-run", 1, &["小雨"]));
        assert!(app.models.viewer_arrived("private-run", 2, &["小雨"]));
        let first = timeout(Duration::from_secs(3), async {
            loop {
                pcm.read_exact(&mut samples).await?;
                let (frames, _) = samples.as_chunks::<2>();
                if frames
                    .iter()
                    .any(|&sample| i16::from_le_bytes(sample).unsigned_abs() > 1000)
                {
                    return Ok::<_, std::io::Error>(start.elapsed());
                }
            }
        })
        .await??;
        {
            let s = app.models.inner.lock().unwrap();
            let feed = &s.assistant;
            let ms = feed.welcome.latency_ms().unwrap();
            eprintln!(
                "Synthetic arrival to encoder: {ms} ms, first received SRT audio: {} ms",
                first.as_millis()
            );
            assert!(ms < 1000);
            assert!(feed.active.as_ref().unwrap().pending);
            assert_eq!(feed.rows.len(), 1);
            assert!(matches!(&feed.rows[0].action,Action::Speak{text} if text == "欢迎小雨！"));
            assert_eq!(feed.rows[0].motions[0].id, "wave");
            assert!(feed.greeting_frame().is_none());
            assert!(!feed.output.manual_busy());
            let (line, bytes) = feed.welcome.named.as_ref().unwrap();
            assert_eq!(line, "欢迎小雨！");
            assert_eq!(&bytes[..4], b"RIFF");
            let cue =
                super::super::frame(feed, &feed.output.source.as_ref().unwrap().client).unwrap();
            assert_eq!(cue["text"], "欢迎小雨！");
            assert_eq!(cue["gesture"], "wave");
            assert_eq!(cue["audio"], true);
        }
        timeout(Duration::from_secs(3), async {
            while app.models.inner.lock().unwrap().assistant.output.state != Playback::Ended {
                sleep(Duration::from_millis(30)).await;
            }
        })
        .await?;
        assert!(app.db.lock().unwrap().history.is_empty());
        app.models.collection_ended("private-run");
        receiver.kill().await?;
        worker.abort();
        clock.abort();
        Ok(())
    }
}
