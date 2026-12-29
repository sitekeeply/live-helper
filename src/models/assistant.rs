//! One explicitly authorized subscription per capture. The player monitors the HLS mix.
//! Only the current, explicitly enabled feedback can reach the OBS display.
mod greeting;
pub mod obs;
mod wording;
pub(crate) use obs::manual::{speak, stop_speech};
mod walking;
use super::{
    bad, conflict,
    decision::{Action, Feedback, Proposal, Stage},
    id, internal,
    pets::{Canvas, View, Views},
    App, Batch, Failure, Models, Operation, Outcome, Request, Runtime, R,
};
use axum::{extract::State, Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::VecDeque, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    time::{sleep, timeout, Instant},
};
use walking::{Movement, Walk};

#[cfg(unix)]
impl Runtime {
    pub(super) fn restart_view(&mut self, view: View) {
        self.stream.power_changed(view, &mut self.assistant.output);
    }
}

const MAX_ROWS: usize = crate::collection::DISPLAY_LIMIT;
const TURN_TIMEOUT: Duration = Duration::from_secs(75);

// A real interaction can advance the next turn. The next quiet interval
// starts at dispatch, not after playback. Do not accumulate missed ticks.
struct TurnClock {
    anchor: Instant,
    burst: Option<Instant>,
    timer: bool,
}

impl Default for TurnClock {
    fn default() -> Self {
        Self {
            anchor: Instant::now(),
            burst: None,
            timer: false,
        }
    }
}

impl TurnClock {
    fn remaining(&self, now: Instant, interval: u64) -> Duration {
        Duration::from_secs(interval).saturating_sub(now.duration_since(self.anchor))
    }

    fn delay(&mut self, now: Instant, interval: u64, has_new: bool) -> Duration {
        let due = self.remaining(now, interval);
        if !has_new {
            self.burst = None;
            return due;
        }
        // Bound the burst from the first new event. A busy chat cannot
        // keep extending the wait, and a due timer never adds a second call.
        let first = *self.burst.get_or_insert(now);
        due.min(Duration::from_millis(180).saturating_sub(now.duration_since(first)))
    }

    fn advance(&mut self, now: Instant, timer: bool) {
        self.anchor = now;
        self.burst = None;
        self.timer = timer;
    }
}

#[derive(Default)]
pub(super) struct Feed {
    clock: TurnClock,
    greeting: Option<greeting::Greeting>,
    pub(super) welcome: obs::welcome::Welcome,
    active: Option<Active>,
    output: obs::Output,
    rows: VecDeque<Row>,
    pub(super) notice: Option<String>,
    sequence: u64,
    displayed: Option<Instant>,
    queued: usize,
    // Local row keys only, never serialized into the model request.
    turn_visitors: Vec<i64>,
    movement: Views<Movement>,
}
struct Active {
    id: String,
    run_id: String,
    pending: bool,
    name: String,
    obs: bool,
    voice_id: Option<String>,
    feedback: Feedback,
    feedback_version: u64,
    voice_version: u64,
    after: usize,
    skipped: usize,
    // Dropping the sender interrupts the wait or model future on either stop.
    _lifetime: oneshot::Sender<()>,
}
#[derive(Serialize)]
struct Row {
    order: u64,
    name: String,
    at: i64,
    pet_id: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    manual: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    instant_join: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    motions: Vec<MotionStep>,
    #[serde(skip)]
    cancelled: bool,
    #[serde(flatten)]
    action: Action,
}

#[derive(Serialize)]
struct MotionStep {
    id: String,
    duration_ms: u64,
}

impl Row {
    // One absolute clock drives both the gesture chain and the audio track.
    // Missed frames skip forward instead of replaying earlier gestures.
    fn motion_at(&self, elapsed: Duration) -> Option<(usize, &str, u64)> {
        if self.cancelled {
            return None;
        }
        let mut remaining = elapsed.as_millis() as u64;
        for (index, step) in self.motions.iter().enumerate() {
            if remaining < step.duration_ms {
                return Some((index, &step.id, remaining));
            }
            remaining -= step.duration_ms;
        }
        None
    }
}

impl Feed {
    // A welcome can be inserted while a spoken line is playing. The newest
    // log entry must never replace that line's audio or timing information.
    fn cue_row(&self) -> Option<&Row> {
        self.rows.iter().find(|row| !row.instant_join)
    }
    fn cue_row_mut(&mut self) -> Option<&mut Row> {
        self.rows.iter_mut().find(|row| !row.instant_join)
    }
    fn stage(&self, view: View, canvas: Canvas, pet: &str) -> Stage {
        // Only successful public actions from the current pet. No utterances,
        // audience identifiers or manual preview events enter this summary.
        let recent = self
            .rows
            .iter()
            .filter(|row| !row.manual && row.pet_id == pet)
            .take(6)
            .map(|row| {
                json!({"type":row.action.kind(),
                "motions":row.motions.iter().map(|m| m.id.as_str()).collect::<Vec<_>>()})
            })
            .collect();
        Stage {
            position: canvas.relative(self.movement[view].position(canvas)),
            primary: None,
            join_gesture: None,
            recent,
        }
    }
    pub(super) fn running(&self) -> bool {
        self.active.is_some()
    }
    pub(super) fn uses_obs(&self) -> bool {
        self.active.as_ref().is_some_and(|a| a.obs)
    }
    fn owns(&self, token: &str) -> bool {
        self.active.as_ref().is_some_and(|a| a.id == token)
    }
    fn manual_walking(&self) -> bool {
        View::ALL.into_iter().any(|v| {
            self.movement[v]
                .walk
                .as_ref()
                .is_some_and(Walk::manual_in_progress)
        })
    }
    pub(super) fn reset_view(&mut self, view: View) {
        let moved = self.movement[view].walk.is_some();
        self.movement[view] = Movement::default();
        if moved
            && View::ALL
                .into_iter()
                .all(|v| self.movement[v].walk.is_none())
            && self
                .cue_row()
                .is_some_and(|row| matches!(row.action, Action::Walk { .. }))
        {
            self.displayed = None;
        }
    }
    pub(super) fn reset_walk(&mut self) {
        for view in View::ALL {
            self.reset_view(view);
        }
    }
    pub(super) fn stream_changed(&mut self) {
        self.welcome.cancel();
        self.cancel_greeting();
        self.output.stop();
        self.output.disconnect();
        self.reset_walk();
        if let Some(a) = self.active.as_mut().filter(|a| a.obs) {
            a.feedback_version += 1;
            self.queued = 0;
            self.displayed = None;
        }
    }
    pub(super) fn pet_changed(&mut self) {
        self.welcome.cancel();
        self.cancel_greeting();
        // Old turns were validated against the previous action vocabulary.
        // Invalidate queued actions, but let a playing line finish.
        self.reset_walk();
        if let Some(row) = self.cue_row_mut() {
            row.cancelled = true;
        }
        if let Some(a) = self.active.as_mut() {
            a.feedback_version += 1;
            self.queued = 0;
        }
        if self
            .cue_row()
            .is_some_and(|row| matches!(row.action, Action::Animate { .. }))
        {
            self.displayed = None;
        }
        if self.output.preparing() {
            self.output.stop();
        }
    }
    fn accepts(&self, token: &str, version: u64, action: &Action) -> bool {
        self.active.as_ref().is_some_and(|a| {
            a.id == token && a.feedback_version == version && a.feedback.allows(action)
        })
    }
    fn set_feedback(&mut self, cmd: &ChangeFeedback, after: usize) -> R<()> {
        let a = self
            .active
            .as_mut()
            .filter(|a| a.id == cmd.id && a.feedback_version == cmd.version)
            .ok_or_else(conflict)?;
        if cmd.feedback.speak && !(a.obs && a.voice_id.is_some()) {
            return Err(bad("请先选择音色并在启动助理时开启 OBS 输出"));
        }
        if a.feedback == cmd.feedback {
            return Ok(());
        }
        if !a.feedback.any() || !cmd.feedback.any() {
            self.clock = TurnClock::default();
            a.after = after
        }
        self.welcome.cancel();
        a.feedback = cmd.feedback;
        a.feedback_version += 1;
        self.queued = 0;
        if !cmd.feedback.walk {
            self.reset_walk();
        }
        if !cmd.feedback.animate {
            self.cancel_greeting();
            if let Some(row) = self.cue_row_mut() {
                row.cancelled = true;
            }
        }
        if self.displayed.is_some()
            && self
                .cue_row()
                .is_some_and(|r| !cmd.feedback.allows(&r.action))
        {
            self.displayed = None;
            self.output.stop();
        }
        if self.output.preparing() && !self.output.manual_live() {
            self.output.stop()
        }
        Ok(())
    }
    fn end(&mut self, notice: Option<String>) {
        self.welcome = Default::default();
        self.cancel_greeting();
        self.reset_walk();
        self.output.stop();
        self.active = None;
        self.displayed = None;
        self.queued = 0;
        self.turn_visitors.clear();
        self.notice = notice;
    }
    // Manual speech shares the public log only. Never schedule a model turn,
    // claim another display slot or send it back through voice synthesis.
    #[cfg(unix)]
    fn log_manual(&mut self, text: String, name: Option<&str>, pet_id: &str) {
        self.sequence += 1;
        self.rows.push_front(Row {
            order: self.sequence,
            name: name
                .or_else(|| self.active.as_ref().map(|a| a.name.as_str()))
                .unwrap_or_default()
                .into(),
            at: chrono::Utc::now().timestamp_millis(),
            pet_id: pet_id.into(),
            manual: true,
            instant_join: false,
            label: None,
            motions: Vec::new(),
            cancelled: false,
            action: Action::Speak { text },
        });
        self.rows.truncate(MAX_ROWS);
    }

    #[cfg(test)]
    fn publish(&mut self, action: Action, pet: &super::pets::Library, at: i64) -> Duration {
        self.queued = self.queued.saturating_sub(1);
        self.publish_cue(action, Vec::new(), pet, at)
    }
    fn publish_cue(
        &mut self,
        action: Action,
        mut gestures: Vec<String>,
        pet: &super::pets::Library,
        at: i64,
    ) -> Duration {
        let mut labels = Vec::new();
        let mut motions = Vec::new();
        let mut minimum = Duration::ZERO;
        match &action {
            Action::Animate { action } => gestures.insert(0, action.clone()),
            Action::Walk { x, y } => {
                if self.manual_walking() {
                    return Duration::ZERO;
                }
                for view in View::ALL {
                    if !pet.enabled(view) && (pet.stream_enabled() || view != View::Landscape) {
                        continue;
                    }
                    let canvas = pet.canvas_for(view);
                    let movement = &mut self.movement[view];
                    if let Some(walk) = Walk::new(
                        canvas,
                        movement.position(canvas),
                        *x,
                        *y,
                        pet.captions_for(view),
                    ) {
                        minimum = minimum.max(Duration::from_millis(walk.duration_ms));
                        movement.walk = Some(walk);
                    }
                }
                if minimum.is_zero() {
                    return Duration::ZERO;
                }
                labels.push(format!("行走至 X {}% · Y {}%", x, y));
            }
            _ => {}
        }
        for id in gestures {
            let Some((name, duration)) = pet.action(&id) else {
                return Duration::ZERO;
            };
            minimum += duration;
            labels.push(name.to_owned());
            motions.push(MotionStep {
                id,
                duration_ms: duration.as_millis() as u64,
            });
        }
        let label = (!labels.is_empty()).then(|| labels.join(" → "));
        self.sequence += 1;
        self.displayed = Some(Instant::now());
        self.rows.push_front(Row {
            order: self.sequence,
            name: self
                .active
                .as_ref()
                .map(|a| a.name.clone())
                .unwrap_or_default(),
            at,
            action,
            motions,
            cancelled: false,
            label,
            pet_id: pet.selected().into(),
            manual: false,
            instant_join: false,
        });
        self.rows.truncate(MAX_ROWS);
        minimum
    }
}

impl Models {
    pub(crate) fn visitor_changed(&self, run_id: &str, visitor: i64) {
        let Ok(mut s) = self.inner.lock() else { return };
        let feed = &mut s.assistant;
        let Some(active) = feed.active.as_mut().filter(|a| a.run_id == run_id) else {
            return;
        };
        feed.welcome.visitor_changed(visitor);
        if feed.turn_visitors.contains(&visitor) && (active.pending || feed.queued > 0) {
            // A reply to a mixed batch may refer to any of its visitors.
            // Retire the whole unpublished batch without interrupting live audio.
            active.feedback_version += 1;
            feed.queued = 0;
            feed.turn_visitors.clear();
        }
    }

    pub(crate) fn collection_ended(&self, run_id: &str) {
        if let Ok(mut s) = self.inner.lock() {
            if s.assistant
                .active
                .as_ref()
                .is_some_and(|a| a.run_id != run_id)
            {
                return;
            }
            if s.assistant.running() {
                s.revision = id();
            }
            // The encoder lease belongs to the service. Clear all room data
            // and the current clip without disconnecting the media source.
            let mut output = std::mem::take(&mut s.assistant.output);
            output.reset();
            s.assistant = Feed {
                output,
                ..Feed::default()
            };
        }
    }
    pub(super) fn assistant_hint(&self, s: &Runtime) -> &'static str {
        let provider = s
            .saved
            .selected
            .as_ref()
            .and_then(|name| self.provider(name).ok());
        let profile = provider.and_then(|p| s.saved.connections.get(p.id));
        let checked = profile.is_some_and(|p| {
            p.sessions
                .get(&p.model)
                .is_some_and(|session| session.turns > 0)
        });
        let enabled = provider.is_some_and(|p| {
            if p.base.is_some() {
                profile.is_some_and(|saved| saved.key.is_some())
            } else {
                super::agent::Client::installed(p.id, &self.data).is_some()
            }
        });
        if s.saved.blocked {
            "模型配置暂不可用"
        } else if s.current.is_some() {
            "请等待模型操作结束"
        } else if provider.is_none() {
            "请先在「模型接入」中保存并选用模型"
        } else if !enabled {
            "请先检查所选模型的接入配置"
        } else if !checked {
            "请先在「模型接入」中测试当前模型"
        } else {
            ""
        }
    }

    fn assistant_view(&self, s: &Runtime) -> Value {
        let provider = s
            .saved
            .selected
            .as_ref()
            .and_then(|name| self.provider(name).ok());
        let profile = provider.and_then(|p| s.saved.connections.get(p.id));
        let feed = &s.assistant;
        let active = feed.active.as_ref().map(|a| {
            json!({
                "id":a.id,"run_id":a.run_id,"pending":a.pending,
                "timer_turn":a.pending && feed.clock.timer,
                "join_gesture":feed.greeting_frame(),
                "instant_voice":if obs::welcome::enabled(s) {feed.welcome.status()} else {"off"},
                "last_welcome_ms":feed.welcome.latency_ms(),
                "timer_in_ms":feed.clock.remaining(Instant::now(),s.pets.timing().interval).as_millis(),
                "obs":a.obs,"voice_id":a.voice_id,"voice_version":a.voice_version,"feedback":a.feedback,"feedback_version":a.feedback_version,"walk":feed.movement[s.pets.stage_view()].walk.as_ref().map(Walk::snapshot),"skipped":a.skipped,"queued":feed.queued,
                "display":feed.displayed.map(|start| {
                    let elapsed = start.elapsed();
                    let row = feed.cue_row();
                    let gesture = row.and_then(|r| r.motion_at(elapsed)).map(|(_, id, _)| id);
                    json!({"order":row.map(|r| r.order),"elapsed_ms":elapsed.as_millis(),"gesture":gesture})
                })
            })
        });
        let model = profile.map(|p| p.model.as_str());
        let hint = self.assistant_hint(s);
        let ready = hint.is_empty();
        json!({"revision":s.revision,"provider":provider.map(|p|p.id),"name":provider.map(|p|p.name),
            "model":model,"ready":ready,"hint":hint,"active":active,"notice":feed.notice,"obs":obs::stream_status(s),
            "canvas":s.pets.canvas().unwrap_or_default(),"portrait_canvas":s.pets.canvas_for(View::Portrait),"has_gestures":s.pets.has_gestures(),
            "interval":s.pets.timing().interval,"gap_ms":s.pets.timing().gap_ms,"pet_revision":s.pets.revision(),"max_events":crate::collection::ASSISTANT_WINDOW,"preferences_revision":s.preferences.revision(),"rows":feed.rows})
    }
}

pub async fn status(State(app): State<App>) -> R<Json<Value>> {
    let s = app.models.inner.lock().map_err(|_| internal())?;
    Ok(Json(app.models.assistant_view(&s)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    run_id: String,
    revision: String,
    provider: String,
    model: String,
    #[serde(default)]
    role: String,
    preferences_revision: Option<String>,
    #[serde(default)]
    obs: bool,
    voice_id: Option<String>,
    feedback: Option<Feedback>,
    consent: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeFeedback {
    id: String,
    version: u64,
    feedback: Feedback,
}
pub async fn feedback(State(app): State<App>, Json(cmd): Json<ChangeFeedback>) -> R<Json<Value>> {
    let run_id = {
        let s = app.models.inner.lock().map_err(|_| internal())?;
        s.assistant
            .active
            .as_ref()
            .filter(|a| a.id == cmd.id)
            .ok_or_else(conflict)?
            .run_id
            .clone()
    };
    // Keep lock ordering consistent with publication and stop. A full
    // pause discards the backlog, including events received on cooldown.
    app.collector.with_active(&run_id, |run| {
        let mut s = app.models.inner.lock().map_err(|_| internal())?;
        let a = s
            .assistant
            .active
            .as_ref()
            .filter(|a| a.id == cmd.id && a.feedback_version == cmd.version)
            .ok_or_else(conflict)?;
        let can_speak = a.obs && a.voice_id.is_some();
        if cmd.feedback.speak && !can_speak {
            return Err(bad("语音需要选择音色并开启 OBS 输出"));
        }
        s.preferences.live_feedback(cmd.feedback, can_speak)?;
        s.assistant.set_feedback(&cmd, run.position())?;
        Ok(Json(app.models.assistant_view(&s)))
    })
}

fn validate_assistant_voice(app: &App, obs: bool, voice_id: Option<&str>) -> R<()> {
    if let Some(voice_id) = voice_id {
        if !obs || !crate::identifier(voice_id) {
            return Err(bad("请确认 OBS 输出和助理音色"));
        }
        let db = app.db.lock().map_err(|_| internal())?;
        let voice = db
            .voices
            .iter()
            .find(|v| v.id == voice_id)
            .ok_or_else(|| bad("请重新选择已保存的助理音色"))?;
        app.validate_voice(voice)?;
        app.engine(&voice.engine)?
            .validate_files(voice, &app.paths)
            .map_err(|_| bad("助理音色缺少参考音频或权重，请检查音色配置"))?;
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangeVoice {
    id: String,
    version: u64,
    // An explicit empty selection removes the voice and mutes speech.
    voice_id: String,
}

pub async fn voice(State(app): State<App>, Json(cmd): Json<ChangeVoice>) -> R<Json<Value>> {
    let selected = (!cmd.voice_id.is_empty()).then_some(cmd.voice_id);
    let current = |a: &Active| a.id == cmd.id && a.voice_version == cmd.version && a.obs;
    {
        let s = app.models.inner.lock().map_err(|_| internal())?;
        if !s.assistant.active.as_ref().is_some_and(current) {
            return Err(conflict());
        }
    }
    // Do not hold the assistant lock across database or file access.
    validate_assistant_voice(&app, true, selected.as_deref())?;
    let mut s = app.models.inner.lock().map_err(|_| internal())?;
    let s = &mut *s;
    let feed = &mut s.assistant;
    let a = feed
        .active
        .as_mut()
        .filter(|a| current(a))
        .ok_or_else(conflict)?;
    if a.voice_id != selected {
        s.preferences.live_voice(selected.as_deref())?;
        feed.welcome.reset();
        a.voice_id = selected;
        a.voice_version += 1;
        // Switching between voices must not discard a pending model result,
        // interrupt speech or enable a muted channel. prepare() snapshots
        // the current voice independently for each new utterance.
        if a.voice_id.is_none() && a.feedback.speak {
            let change = ChangeFeedback {
                id: cmd.id,
                version: a.feedback_version,
                feedback: Feedback {
                    speak: false,
                    ..a.feedback
                },
            };
            let after = a.after;
            feed.set_feedback(&change, after)?;
        }
    }
    Ok(Json(app.models.assistant_view(s)))
}

pub async fn start(State(app): State<App>, Json(cmd): Json<Start>) -> R<Json<Value>> {
    activate(app, cmd)
}

// Called once when a source becomes active or the operator explicitly
// enables the rule on an active capture. No polling loop can revive a stop.
pub(crate) fn start_if_enabled(app: &App, run_id: &str) {
    let draft = app.collector.with_active(run_id, |run| {
        let s = app.models.inner.lock().map_err(|_| internal())?;
        let prefs = &s.preferences;
        let Some(target) = prefs.auto_target(run).filter(|_| !s.assistant.running()) else {
            return Ok(None);
        };
        let obs = prefs.output_enabled();
        let voice_id = (obs && !prefs.voice_id().is_empty()).then(|| prefs.voice_id().to_owned());
        let mut feedback = prefs.feedback();
        feedback.speak &= voice_id.is_some();
        Ok(Some(Start {
            run_id: run_id.to_owned(),
            revision: s.revision.clone(),
            provider: target.provider.clone(),
            model: target.model.clone(),
            role: prefs.startup_role(),
            preferences_revision: Some(prefs.revision().to_owned()),
            obs,
            voice_id,
            feedback: Some(feedback),
            consent: true,
        }))
    });
    let Ok(Some(cmd)) = draft else { return };
    if let Err(error) = activate(app.clone(), cmd) {
        let _ = app.collector.with_active(run_id, |run| {
            let mut s = app.models.inner.lock().map_err(|_| internal())?;
            if !s.assistant.running() && s.preferences.auto_target(run).is_some() {
                s.assistant.notice = Some(format!("自动启动助理失败，{}", error.1));
            }
            Ok(())
        });
    }
}

fn activate(app: App, cmd: Start) -> R<Json<Value>> {
    if !cmd.consent {
        return Err(bad("请确认发送范围"));
    }
    if cmd.obs && !cfg!(unix) {
        return Err(bad("此服务器暂不支持 HLS 输出"));
    }
    let feedback = cmd
        .feedback
        .unwrap_or_else(|| Feedback::initial(cmd.obs && cmd.voice_id.is_some()));
    if feedback.speak && (!cmd.obs || cmd.voice_id.is_none()) {
        return Err(bad("语音需要选择音色并开启 OBS 输出"));
    }
    validate_assistant_voice(&app, cmd.obs, cmd.voice_id.as_deref())?;
    if cmd.role.chars().count() > 2000 || cmd.role.contains('\0') {
        return Err(bad("角色设定过长或格式无效"));
    }
    let models = &app.models;
    let provider = models.provider(&cmd.provider)?;
    let model = provider.model(&cmd.model).ok_or_else(conflict)?;
    let (response, req, token, cursor, stop) = app.collector.with_active(&cmd.run_id, |run| {
        let mut s = models.writable(&cmd.revision)?;
        if cmd
            .preferences_revision
            .as_deref()
            .is_some_and(|r| r != s.preferences.revision())
        {
            return Err(conflict());
        }
        if s.saved.selected.as_deref() != Some(provider.id) {
            return Err(conflict());
        }
        let profile = s.saved.connections.get(provider.id).ok_or_else(conflict)?;
        if profile.model != model.id {
            return Err(conflict());
        }
        if profile.sessions.get(model.id).is_none_or(|v| v.turns == 0) {
            return Err(bad("请先测试所选模型"));
        }
        // No test thread or previous capture is ever adopted by a live preview.
        let req = models.request(provider, model, Some(profile), Operation::Test, false)?;
        s.preferences
            .start(cmd.obs, cmd.voice_id.as_deref(), feedback)?;
        let (hold, stop) = oneshot::channel();
        let token = id();
        s.assistant.clock = TurnClock::default();
        s.assistant.active = Some(Active {
            id: token.clone(),
            run_id: cmd.run_id.clone(),
            pending: false,
            name: s.preferences.name().to_owned(),
            obs: cmd.obs,
            voice_id: cmd.voice_id.clone(),
            feedback,
            feedback_version: 0,
            voice_version: 0,
            after: run.position(),
            skipped: 0,
            _lifetime: hold,
        });
        s.assistant.reset_walk();
        s.assistant.notice = None;
        // Starting the agent does not interrupt an operator's live line.
        if !s.assistant.output.manual_busy() {
            s.assistant.output.reset();
        }
        s.revision = id();
        Ok((models.assistant_view(&s), req, token, run.position(), stop))
    })?;
    tokio::spawn(async move {
        let task = listen(&app, req, &cmd.run_id, &token, &cmd.role, cursor, infer);
        tokio::select! {
            biased;
            _=stop=>{},
            _=task=>{},
            _=obs::welcome::run(&app, &token)=>{}
        }
    });
    Ok(Json(response))
}
pub async fn stop(State(app): State<App>, Json(cmd): Json<Stop>) -> R<Json<Value>> {
    let run_id = {
        let s = app.models.inner.lock().map_err(|_| internal())?;
        s.assistant
            .active
            .as_ref()
            .filter(|a| a.id == cmd.id)
            .ok_or_else(conflict)?
            .run_id
            .clone()
    };
    app.collector.with_active(&run_id, |run| {
        let mut s = app.models.inner.lock().map_err(|_| internal())?;
        if !s.assistant.owns(&cmd.id) {
            return Err(conflict());
        }
        s.assistant.end(None);
        s.revision = id();
        s.preferences.hold(run, true);
        Ok(Json(app.models.assistant_view(&s)))
    })
}

async fn infer(req: &Request, batch: &Batch) -> super::Result<Outcome> {
    let (tx, _rx) = mpsc::channel(1);
    req.run(tx, batch).await
}

async fn listen(
    app: &App,
    mut req: Request,
    run_id: &str,
    token: &str,
    role: &str,
    mut cursor: usize,
    mut decide: impl AsyncFnMut(&Request, &Batch) -> super::Result<Outcome>,
) {
    #[cfg(unix)]
    obs::hls::wait_for_output(app, token).await;
    loop {
        // Re-read live preferences while waiting. New interactions wake the
        // listener immediately, even for a ten-minute timer.
        let mut pause = Duration::from_millis(250);
        let window = app.collector.with_active(run_id, |run| {
            let mut s = app.models.inner.lock().map_err(|_| internal())?;
            let s = &mut *s;
            let encoder = s.assistant.output.online();
            let interval = s.pets.timing().interval;
            let view = s.pets.stage_view();
            let canvas = s.pets.canvas_for(view);
            let has_gestures = s.pets.has_gestures();
            let weights = s.preferences.feedback_weights();
            let a = s
                .assistant
                .active
                .as_mut()
                .filter(|a| a.id == token)
                .ok_or_else(conflict)?;
            cursor = cursor.max(a.after);
            let mut feedback = a.feedback;
            feedback.speak &= a.obs && a.voice_id.is_some() && encoder;
            feedback.walk &= canvas.walk_area.is_some();
            feedback.animate &= has_gestures;
            let now = Instant::now();
            let clock = &mut s.assistant.clock;
            if !feedback.any() {
                cursor = run.position();
                clock.advance(now, false);
                return Ok(None);
            }
            let has_new = run.has_interactions(cursor);
            if !has_new && !run.permits_timer() {
                // Disconnection is not a quiet room. Wait for fresh contact.
                clock.advance(now, false);
                return Ok(None);
            }
            let delay = clock.delay(now, interval, has_new);
            if !delay.is_zero() {
                pause = pause.min(delay);
                return Ok(None);
            }
            let after = cursor;
            let events = run.interactions(after);
            // Consume the opportunity even if a walk-only roll misses. Do
            // not repeat a failed roll on every preferences check.
            clock.advance(now, events.is_empty());
            // No eligible weight means pause, never an unrestricted model turn.
            // The high and low words of v4 contain disjoint random bits.
            let random = uuid::Uuid::new_v4();
            let Some(draw) = weights.draw(feedback, random.as_fields().0, random.as_u128() as u32)
            else {
                cursor = run.position();
                return Ok(None);
            };
            a.skipped += run.position().saturating_sub(cursor + events.len());
            cursor = run.position();
            a.pending = true;
            a.name = s.preferences.name().to_owned();
            let prompt = s.preferences.role_text();
            let (obs, version) = (a.obs, a.feedback_version);
            let mut stage = s.assistant.stage(view, canvas, s.pets.selected());
            feedback.walk = draw.walk;
            s.assistant.turn_visitors = events.iter().map(|e| e.visitor_id).collect();
            stage.join_gesture = s.assistant.greeted_in(after, cursor);
            stage.primary = Some(
                if stage.join_gesture.is_some() && !events.iter().any(|e| e.welcome_queued) {
                    weights.welcome_primary(feedback).unwrap_or(draw.primary)
                } else {
                    draw.primary
                },
            );
            Ok(Some((
                Batch::live(
                    &req.session,
                    prompt.as_deref().unwrap_or(role),
                    &events,
                    s.pets.actions(),
                    obs,
                    feedback,
                    stage,
                ),
                version,
            )))
        });
        let (batch, version) = match window {
            Ok(Some(batch)) => batch,
            Ok(None) => {
                tokio::select! {
                    _ = app.collector.wait_for_interaction() => {}
                    _ = sleep(pause) => {}
                }
                continue;
            }
            Err(_) => return,
        };
        // New viewers supersede any unpresented idle choices. Already
        // visible gestures and playing audio always get to finish.
        let stale = |run: &crate::collection::Run| {
            batch.is_timer() && (run.has_interactions(cursor) || !run.permits_timer())
        };
        let result = timeout(TURN_TIMEOUT, decide(&req, &batch))
            .await
            .unwrap_or(Err(Failure::Timeout));
        // Hold both guards in the same order as stop. A late reply can never
        // populate a new capture or a replacement subscription in the same run.

        let actions = app.collector.with_active(run_id, |run| {
            let mut s = app.models.inner.lock().map_err(|_| internal())?;
            if !s.assistant.owns(token) {
                return Err(conflict());
            }
            let notice = match result {
                Ok(Outcome::Inferred {
                    session,
                    mut actions,
                    ..
                }) => {
                    req.session = session;
                    let current = s.assistant.active.as_mut().unwrap();
                    current.pending = false;
                    if current.feedback_version != version || stale(run) {
                        return Ok(Some(Vec::new()));
                    }
                    wording::remove_role_name(&mut actions, &current.name);
                    s.assistant.queued = actions.len();
                    return Ok(Some(actions));
                }
                Err(failure) => failure.report()["message"]
                    .as_str()
                    .unwrap_or("模型暂不可用")
                    .to_owned(),
                _ => "模型授权无效，请重新检查授权。".to_owned(),
            };
            s.assistant.end(Some(notice));
            s.revision = id();
            Ok(None)
        });
        let Ok(Some(actions)) = actions else { return };
        // The subscription owns the only queue. Never publish an entire turn
        // in a single update, nor hold a lock while a frame is on screen.
        for Proposal { action, motions } in actions {
            let _playing = app.models.playback.lock().await;
            let ready = app.collector.with_active(run_id, |run| {
                let mut s = app.models.inner.lock().map_err(|_| internal())?;
                if !s.assistant.accepts(token, version, &action) {
                    return Ok(false);
                }
                if stale(run) {
                    s.assistant.queued = 0;
                    return Ok(false);
                }
                Ok(true)
            });
            if !matches!(ready, Ok(true)) {
                break;
            }
            let prepared = obs::prepare(app, token, &action).await;
            let minimum = app.collector.with_active(run_id, |run| {
                let mut state = app.models.inner.lock().map_err(|_| internal())?;
                let s = &mut *state;
                if !s.assistant.owns(token) {
                    return Err(conflict());
                }
                if !s.assistant.accepts(token, version, &action) || stale(run) {
                    s.assistant.queued = 0;
                    if prepared.is_some() {
                        s.assistant.output.discard_prepared();
                    }
                    return Ok(None);
                }
                s.assistant.queued = s.assistant.queued.saturating_sub(1);
                let before = s.assistant.sequence;
                let minimum = s.assistant.publish_cue(
                    action,
                    motions,
                    &s.pets,
                    chrono::Utc::now().timestamp_millis(),
                );
                if before == s.assistant.sequence {
                    return Ok(None);
                }
                s.assistant.output.present(prepared);
                Ok(Some(minimum))
            });
            let duration = match minimum {
                Ok(Some(v)) => v,
                Ok(None) => continue,
                Err(_) => return,
            };
            if !wait_for_feedback(&app.models, token, duration).await {
                return;
            }
            let Ok(mut s) = app.models.inner.lock() else {
                return;
            };
            if !s.assistant.owns(token) {
                return;
            }
            s.assistant.displayed = None;
        }
    }
}

fn feedback_duration(minimum: Duration, timing: super::pets::Timing) -> Duration {
    Duration::from_millis(timing.gap_ms).max(minimum)
}

async fn wait_for_feedback(models: &Models, token: &str, minimum: Duration) -> bool {
    let started = Instant::now();
    loop {
        let remaining = {
            let Ok(mut s) = models.inner.lock() else {
                return false;
            };
            if !s.assistant.owns(token) {
                return false;
            }
            if s.assistant.displayed.is_none() {
                return true;
            }
            let left =
                feedback_duration(minimum, s.pets.timing()).saturating_sub(started.elapsed());
            if s.assistant.output.pending() {
                left.max(Duration::from_millis(90))
            } else {
                left
            }
        };
        if remaining.is_zero() {
            return true;
        }
        // Changes to the display gap still take effect during a gesture.
        sleep(remaining.min(Duration::from_millis(250))).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::pets::{Library, Timing};

    #[test]
    fn a_saved_connection_has_no_automatic_subscription_or_test_rows() {
        let tmp = tempfile::tempdir().unwrap();
        let models = Models::open(tmp.path());
        let mut s = models.inner.lock().unwrap();
        let mut profile = super::super::storage::Profile {
            model: "gpt-4.1-mini".into(),
            key: Some(id()),
            ..Default::default()
        };
        profile.sessions.insert(
            profile.model.clone(),
            super::super::Session {
                turns: 1,
                handle: Some(id()),
                last_actions: vec!["bubble".into()],
            },
        );
        profile
            .params
            .insert(profile.model.clone(), Default::default());
        s.saved.selected = Some("openai".into());
        s.saved.connections.insert("openai".into(), profile.clone());
        let v = models.assistant_view(&s);
        assert!(v["active"].is_null());
        assert_eq!(v["ready"], true);
        assert_eq!(v["rows"], json!([]));
        assert!(!v.to_string().contains(profile.key.as_ref().unwrap()));
        let provider = models.provider("openai").unwrap();
        let model = provider.model(&profile.model).unwrap();
        let live = models
            .request(provider, model, Some(&profile), Operation::Test, false)
            .unwrap();
        assert!(live.session.handle.is_none());
        assert_eq!(live.session.turns, 0);
        assert!(live.session.last_actions.is_empty());
    }

    #[test]
    fn follows_explicit_motion_order_and_keeps_history_private() {
        let temp = tempfile::tempdir().unwrap();
        let pets = Library::open(temp.path());
        let mut feed = Feed::default();
        let duration = feed.publish_cue(
            Action::Speak {
                text: "private-test-text".into(),
            },
            vec!["wave".into(), "happy".into()],
            &pets,
            1,
        );
        assert_eq!(
            duration,
            Duration::from_millis(1500) + pets.action("happy").unwrap().1
        );
        let row = &feed.rows[0];
        assert_eq!(row.motion_at(Duration::ZERO), Some((0, "wave", 0)));
        assert_eq!(
            row.motion_at(Duration::from_millis(1501)),
            Some((1, "happy", 1))
        );
        assert!(row.motion_at(duration).is_none());
        assert_eq!(row.label.as_deref(), Some("挥手 → 开心"));
        let summary = feed
            .stage(View::Landscape, Canvas::default(), pets.selected())
            .recent;
        assert_eq!(
            summary[0],
            json!({"type":"speak","motions":["wave","happy"]})
        );
        assert!(!format!("{summary:?}").contains("private-test-text"));
        assert!(feed
            .stage(View::Landscape, Canvas::default(), "another")
            .recent
            .is_empty());
        feed.pet_changed();
        assert!(feed.rows[0].motion_at(Duration::ZERO).is_none());
        assert!(feed.displayed.is_some());
    }

    #[test]
    fn publishes_one_visible_row_at_a_time_with_its_original_label() {
        let tmp = tempfile::tempdir().unwrap();
        let pet = Library::open(tmp.path());
        let mut feed = Feed::default();
        for i in 0..55 {
            feed.publish(
                Action::Speak {
                    text: format!("item-{i}"),
                },
                &pet,
                i,
            );
        }
        assert_eq!(feed.rows.len(), MAX_ROWS);
        assert_eq!(feed.rows.front().unwrap().at, 54);
        assert_eq!(feed.rows.back().unwrap().at, 5);
        feed.queued = 2;
        let duration = feed.publish(
            Action::Animate {
                action: "wave".into(),
            },
            &pet,
            57,
        );
        assert_eq!(feed.queued, 1);
        assert_eq!(duration, Duration::from_millis(1500));
        assert_eq!(feed.rows[1].at, 54);
        feed.publish(
            Action::Speak {
                text: "欢迎".into(),
            },
            &pet,
            3057,
        );
        let rows = serde_json::to_value(&feed.rows).unwrap();
        assert_eq!(rows[0]["text"], "欢迎");
        assert_eq!(rows[1]["type"], "animate");
        assert_eq!(rows[1]["action"], "wave");
        assert_eq!(rows[1]["label"], "挥手");
        assert_eq!(rows[1]["pet_id"], "builtin");
        assert_eq!(rows[2]["text"], "item-54");
        assert!(rows[0].get("event_ids").is_none());
        assert!(rows[1].get("reasoning").is_none());
        assert_eq!(rows.as_array().unwrap().len(), MAX_ROWS);
        feed.end(None);
        assert!(feed.displayed.is_none());
        assert_eq!(feed.queued, 0);
    }

    #[test]
    fn next_turn_uses_the_live_interval_and_never_catches_up_missed_ticks() {
        let mut clock = TurnClock::default();
        let start = clock.anchor;
        let now = start + Duration::from_secs(2);
        assert_eq!(clock.delay(now, 3, false), Duration::from_secs(1));
        assert_eq!(clock.delay(now, 12, false), Duration::from_secs(10));
        assert_eq!(clock.delay(now, 2, false), Duration::ZERO);
        let late = start + Duration::from_secs(14);
        assert_eq!(clock.delay(late, 3, false), Duration::ZERO);
        clock.advance(late, true);
        assert_eq!(clock.delay(late, 3, false), Duration::from_secs(3));
    }

    #[test]
    fn a_burst_wakes_early_and_a_simultaneous_tick_is_consumed_once() {
        let mut clock = TurnClock::default();
        let first = clock.anchor + Duration::from_secs(1);
        assert_eq!(clock.delay(first, 600, true), Duration::from_millis(180));
        let later = first + Duration::from_millis(125);
        assert_eq!(clock.delay(later, 600, true), Duration::from_millis(55));
        let ready = first + Duration::from_millis(180);
        assert_eq!(clock.delay(ready, 600, true), Duration::ZERO);
        clock.advance(ready, false);
        let due = ready + Duration::from_secs(3);
        assert_eq!(clock.delay(due, 3, true), Duration::ZERO);
        clock.advance(due, false);
        assert_eq!(clock.delay(due, 3, false), Duration::from_secs(3));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn quiet_turn_publishes_but_an_arrival_supersedes_a_late_timer_reply(
    ) -> anyhow::Result<()> {
        let (app, _dir) = obs::tests::fixture()?;
        let room = "private-run";
        app.collector.fixture_room(room, false);
        {
            let mut s = app.models.inner.lock().unwrap();
            s.assistant.active.as_mut().unwrap().feedback = Feedback {
                speak: false,
                bubble: true,
                animate: false,
                walk: false,
            };
            s.assistant.clock.anchor -= Duration::from_secs(600);
        }
        let request = Request {
            provider: "codex",
            model: "default",
            params: Default::default(),
            key: None,
            session: Default::default(),
            operation: Operation::Test,
            client: None,
        };
        let mut calls = 0;
        let decide = async |req: &Request, batch: &Batch| {
            let input: Value = serde_json::from_str(&batch.input).unwrap();
            calls += 1;
            assert_eq!(req.session.turns, calls - 1);
            {
                let mut s = app.models.inner.lock().unwrap();
                let state = app.models.assistant_view(&s);
                assert_eq!(state["active"]["timer_turn"], calls != 3);
                if calls == 1 || calls == 3 {
                    // Simulate elapsed wall time while the model is working.
                    s.assistant.clock.anchor -= Duration::from_secs(600);
                }
            }
            let mut reply = json!({"batch_id":input["batch_id"], "event_ids":[],
                "cancel_pending":[], "actions":[{"kind":"bubble","text":"模拟定时"}]});
            match calls {
                1 | 2 | 4 => {
                    assert_eq!(input["trigger"], "timer");
                    assert_eq!(input["events"], json!([]));
                    if calls == 2 {
                        app.collector.fixture_room(room, true);
                        reply["actions"][0]["text"] = json!("过期反馈");
                    }
                    if calls == 4 {
                        return Err(Failure::InvalidOutput);
                    }
                }
                3 => {
                    assert_eq!(input["trigger"], "interaction");
                    assert_eq!(input["events"].as_array().unwrap().len(), 2);
                    assert_eq!(input["events"][0]["type"], "join");
                    assert_eq!(input["events"][1]["type"], "chat");
                    assert!(batch.validate(&reply.to_string()).is_err());
                    reply["event_ids"] = json!(["event-1", "event-2"]);
                    reply["actions"][0]["text"] = json!("模拟互动");
                }
                _ => panic!("unexpected call"),
            }
            req.checked(
                batch,
                super::super::Reply {
                    text: reply.to_string(),
                    actual: None,
                    handle: None,
                },
            )
        };
        timeout(
            Duration::from_secs(10),
            listen(
                &app,
                request,
                room,
                "private-subscription",
                "模拟角色",
                0,
                decide,
            ),
        )
        .await?;
        assert_eq!(calls, 4);
        let s = app.models.inner.lock().unwrap();
        let rows = &s.assistant.rows;
        assert_eq!(rows.len(), 2);
        assert!(matches!(&rows[0].action, Action::Bubble {text} if text == "模拟互动"));
        assert!(matches!(&rows[1].action, Action::Bubble {text} if text == "模拟定时"));
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn visitor_edit_retires_a_pending_reply_and_suppresses_only_that_visitor(
    ) -> anyhow::Result<()> {
        use crate::collection::visitors;
        let (app, _dir) = obs::tests::fixture()?;
        let room = "private-run";
        app.collector.fixture_room(room, true);
        let load = async || {
            visitors::list(State(app.clone()), Json(Default::default()))
                .await
                .unwrap()
                .0
        };
        let data = load().await;
        let person = &data["rows"][0];
        let mut rule = json!({"room_id":data["room_id"],"id":person["id"],"alias":"青竹",
            "is_host":true,"ignored":false,"shared":false,"revision":person["revision"]});
        let _ = visitors::edit(
            State(app.clone()),
            Json(serde_json::from_value(rule.clone())?),
        )
        .await
        .unwrap();
        rule["revision"] = load().await["rows"][0]["revision"].clone();
        {
            let mut s = app.models.inner.lock().unwrap();
            s.assistant.active.as_mut().unwrap().feedback = Feedback {
                speak: false,
                bubble: true,
                animate: false,
                walk: false,
            };
        }
        let request = Request {
            provider: "codex",
            model: "default",
            params: Default::default(),
            key: None,
            session: Default::default(),
            operation: Operation::Test,
            client: None,
        };
        let mut calls = 0;
        let decide = async |req: &Request, batch: &Batch| {
            calls += 1;
            let input: Value = serde_json::from_str(&batch.input).unwrap();
            if calls == 2 {
                assert_eq!(input["trigger"], "timer");
                assert_eq!(input["events"], json!([]));
                return Err(Failure::InvalidOutput);
            }
            assert_eq!(
                input["events"],
                json!([{"id":"event-2","type":"chat","viewer":"青竹","text":"模拟聊天","is_host":true}])
            );
            rule["ignored"] = json!(true);
            let _ = visitors::edit(
                State(app.clone()),
                Json(serde_json::from_value(rule.clone()).unwrap()),
            )
            .await
            .unwrap();
            app.collector.fixture_room(room, true);
            app.models.inner.lock().unwrap().assistant.clock.anchor -= Duration::from_secs(600);
            let value = json!({"batch_id":input["batch_id"],"event_ids":["event-2"],"cancel_pending":[],
                "actions":[{"kind":"bubble","text":"这条过期反馈不能发布"}]});
            req.checked(
                batch,
                super::super::Reply {
                    text: value.to_string(),
                    actual: None,
                    handle: None,
                },
            )
        };
        timeout(
            Duration::from_secs(4),
            listen(
                &app,
                request,
                room,
                "private-subscription",
                "测试角色",
                0,
                decide,
            ),
        )
        .await?;
        assert_eq!(calls, 2);
        assert!(app.models.inner.lock().unwrap().assistant.rows.is_empty());
        Ok(())
    }

    #[test]
    fn feedback_respects_a_long_animation_and_the_user_gap() {
        let timing = Timing {
            interval: 8,
            gap_ms: 2500,
        };
        assert_eq!(
            feedback_duration(Duration::from_secs(1), timing),
            Duration::from_millis(2500)
        );
        assert_eq!(
            feedback_duration(Duration::from_secs(4), timing),
            Duration::from_secs(4)
        );
    }
    #[test]
    fn walk_targets_are_bounded_and_use_the_last_destination() {
        let c = Canvas {
            width: 1280,
            height: 720,
            x: 540,
            y: 240,
            size: 160,
            walk_area: Some(crate::models::pets::WalkArea {
                x: 510,
                y: 180,
                width: 480,
                height: 310,
            }),
            ..Default::default()
        };
        let mut feed = Feed::default();
        let home = feed.movement[View::Landscape].position(c);
        assert_eq!(home, [540, 240]);
        let mut walk = Walk::new(c, home, 100, 100, &[]).unwrap();
        assert_eq!(walk.to, [830, 330]);
        assert_eq!(c.relative(walk.to), Some([100, 100]));
        assert!(walk.duration_ms >= 600 && walk.duration_ms <= 8000);
        walk.start -= Duration::from_millis(walk.duration_ms);
        feed.movement[View::Landscape].walk = Some(walk);
        assert!(Walk::new(c, feed.movement[View::Landscape].position(c), 100, 100, &[]).is_none());
        let next = Walk::new(c, feed.movement[View::Landscape].position(c), 0, 0, &[]).unwrap();
        assert_eq!(next.from, [830, 330]);
        assert_eq!(next.to, [510, 180]);
        assert!(Walk::new(c, home, 200, 0, &[]).is_none());
        assert!(Walk::new(Canvas::default(), home, 50, 50, &[]).is_none());
        feed.reset_walk();
        assert_eq!(feed.movement[View::Landscape].position(c), home);
    }
    #[test]
    fn switches_invalidate_old_results_and_skip_paused_events() {
        let (tx, _rx) = oneshot::channel();
        let mut feed = Feed {
            active: Some(Active {
                id: "session".into(),
                run_id: "run".into(),
                pending: true,
                name: "测试".into(),
                obs: true,
                voice_id: Some("voice".into()),
                feedback: Feedback::initial(true),
                feedback_version: 0,
                voice_version: 0,
                after: 10,
                skipped: 0,
                _lifetime: tx,
            }),
            queued: 2,
            ..Default::default()
        };
        let speech = Action::Speak {
            text: "你好".into(),
        };
        let action = Action::Animate {
            action: "wave".into(),
        };
        let voice = Feedback {
            speak: true,
            bubble: false,
            animate: false,
            walk: false,
        };
        let mute = Feedback {
            speak: false,
            ..voice
        };
        let change = |version, feedback| ChangeFeedback {
            id: "session".into(),
            version,
            feedback,
        };
        assert!(feed.accepts("session", 0, &action));
        assert!(feed.set_feedback(&change(0, voice), 12).is_ok());
        assert_eq!(feed.queued, 0);
        assert!(!feed.accepts("session", 0, &speech));
        assert!(feed.accepts("session", 1, &speech));
        assert!(!feed.accepts("session", 1, &action));
        assert!(feed.set_feedback(&change(0, mute), 13).is_err());
        assert!(feed.set_feedback(&change(1, mute), 15).is_ok());
        assert!(!feed.active.as_ref().unwrap().feedback.any());
        assert!(feed.set_feedback(&change(2, voice), 22).is_ok());
        assert_eq!(feed.active.as_ref().unwrap().after, 22);
        feed.active.as_mut().unwrap().voice_id = None;
        assert!(feed.set_feedback(&change(3, voice), 24).is_err());
        feed.end(None);
        assert!(feed.set_feedback(&change(3, voice), 24).is_err());
    }

    #[test]
    fn ending_a_capture_cancels_only_its_own_subscription() {
        let temp = tempfile::tempdir().unwrap();
        let models = Models::open(temp.path());
        let (tx, mut rx) = oneshot::channel();
        {
            let mut s = models.inner.lock().unwrap();
            s.assistant.active = Some(Active {
                id: "active".into(),
                run_id: "new".into(),
                pending: true,
                name: "测试".into(),
                obs: false,
                voice_id: None,
                feedback: Feedback::initial(false),
                feedback_version: 0,
                voice_version: 0,
                after: 0,
                skipped: 0,
                _lifetime: tx,
            });
            let state = &mut *s;
            state.assistant.publish(
                Action::Animate {
                    action: "wave".into(),
                },
                &state.pets,
                100,
            );
        }
        models.collection_ended("old");
        assert!(models.inner.lock().unwrap().assistant.owns("active"));
        assert!(matches!(
            rx.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        models.collection_ended("new");
        assert!(matches!(
            rx.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        ));
        let s = models.inner.lock().unwrap();
        assert!(!s.assistant.running());
        assert!(s.assistant.rows.is_empty());
    }
}
