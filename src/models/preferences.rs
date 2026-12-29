//! Desk preferences and room-scoped start rules. Never save credentials,
//! live run IDs, model sessions or audience events here.
use super::{
    bad, conflict,
    decision::{Feedback, FeedbackWeights, SpeechMotion},
    id, internal, App, R,
};
use axum::{extract::State, Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

const FILE: &str = "live-settings.json";
const DEFAULT_NAME: &str = "小满";
const DEFAULT_PROMPT:&str = "你是主播身边的宠物搭档，温和、机灵，有点俏皮。\n说话像跟熟人聊天，爱用短句。遇到下班来放松的观众，你会轻声说“辛苦啦，先坐会儿”。";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Target {
    pub provider: String,
    pub model: String,
}

impl Target {
    fn matches(&self, saved: &super::storage::Saved) -> bool {
        saved.selected.as_deref() == Some(&self.provider)
            && saved
                .connections
                .get(&self.provider)
                .is_some_and(|p| p.model == self.model)
            && self.tested(saved)
    }
    pub(super) fn tested(&self, saved: &super::storage::Saved) -> bool {
        !saved.blocked
            && saved
                .connections
                .get(&self.provider)
                .and_then(|profile| profile.sessions.get(&self.model))
                .is_some_and(|v| v.turns > 0)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Role {
    name: String,
    prompt: String,
}

#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Tab {
    #[default]
    All,
    Join,
    Chat,
    Gift,
    Assistant,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    room_id: String,
    room_check_enabled: bool,
    room_check_seconds: u64,
    auto_collect: bool,
    auto_assistant: Option<Target>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vision: Option<super::vision::Config>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vision_target: Option<Target>,
    // Only the stopped broadcast is held. Neither field leaves the server.
    #[serde(skip_serializing_if = "Option::is_none")]
    collect_hold: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    assistant_hold: Option<String>,
    role: Option<Role>,
    voice_id: String,
    obs: bool,
    feedback: Feedback,
    feedback_weights: FeedbackWeights,
    speech_motion: SpeechMotion,
    instant_join: bool,
    pet_prompt: Option<String>,
    key_preview: bool,
    preview_muted: bool,
    preview_volume: u8,
    tab: Tab,
    audition_voice_id: String,
    audition_emotion: String,
    voice_studio: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    visitor_page: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            room_id: String::new(),
            room_check_enabled: true,
            room_check_seconds: crate::collection::DEFAULT_SECONDS,
            auto_collect: false,
            auto_assistant: None,
            vision: None,
            vision_target: None,
            collect_hold: None,
            assistant_hold: None,
            role: None,
            voice_id: String::new(),
            obs: false,
            feedback: Feedback::initial(true),
            feedback_weights: FeedbackWeights::default(),
            speech_motion: SpeechMotion::default(),
            instant_join: true,
            pet_prompt: None,
            key_preview: false,
            preview_muted: false,
            preview_volume: 100,
            tab: Tab::All,
            audition_voice_id: String::new(),
            audition_emotion: crate::data::EMOTIONS[0].0.into(),
            voice_studio: false,
            visitor_page: false,
        }
    }
}
impl Settings {
    fn grants_valid(&self, saved: &super::storage::Saved) -> bool {
        let (Some(main), Some(cfg)) = (&self.vision_target, &self.vision) else {
            return false;
        };
        main.matches(saved)
            && match &cfg.observer {
                Some(dst) => super::vision::supported(&dst.provider) && dst.tested(saved),
                None => super::vision::supported(&main.provider),
            }
    }
    fn disable_vision(&mut self) {
        if let Some(v) = self.vision.as_mut() {
            v.enabled = false;
        }
        self.vision_target = None;
    }
    fn schedule(&self) -> crate::collection::Schedule {
        crate::collection::Schedule {
            enabled: self.room_check_enabled,
            seconds: self.room_check_seconds,
            auto_collect: self.auto_collect,
            held_session: self.collect_hold.clone(),
        }
    }

    fn validate(&self) -> R<()> {
        if !(15..=3600).contains(&self.room_check_seconds) {
            return Err(bad("检测间隔应为 15 至 3600 秒的整数"));
        }
        if self.room_id.is_empty() && (self.auto_collect || self.auto_assistant.is_some()) {
            return Err(bad("自动启动前请先设置房间号"));
        }
        if let Some(config) = &self.vision {
            config.validate()?;
            if config.enabled && (self.room_id.is_empty() || self.vision_target.is_none()) {
                return Err(bad("开启视觉感知前请确认房间和模型"));
            }
        }
        if !self.feedback_weights.valid() {
            return Err(bad("反馈权重须为 0 至 100 的整数"));
        }
        if self.preview_volume > 100 {
            return Err(bad("预览音量须在 0 到 100 之间"));
        }
        if self.room_id.len() > 24 || !self.room_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(bad("直播间 ID 仅限 1 至 24 位数字"));
        }
        if let Some(role) = &self.role {
            if role.name.trim().is_empty()
                || role.name.chars().count() > 16
                || role.name.chars().any(char::is_control)
                || role.prompt.trim().is_empty()
                || role.prompt.chars().count() > 1980
                || role.prompt.contains('\0')
            {
                return Err(bad("角色名称或提示词无效"));
            }
        }
        if self
            .pet_prompt
            .as_ref()
            .is_some_and(|p| p.chars().count() > 16000 || p.contains('\0'))
        {
            return Err(bad("制作提示词最多 16000 字"));
        }
        if !crate::data::EMOTIONS
            .iter()
            .any(|(name, _)| *name == self.audition_emotion)
        {
            return Err(bad("无效的试听情感"));
        }
        for voice in [&self.voice_id, &self.audition_voice_id] {
            if !voice.is_empty() && !crate::identifier(voice) {
                return Err(bad("无效的音色"));
            }
        }
        Ok(())
    }
}

pub(super) struct Preferences {
    dir: PathBuf,
    settings: Settings,
    revision: String,
    blocked: bool,
}

fn check(path: &Path) -> std::io::Result<bool> {
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if !meta.is_file() || meta.len() > 128 * 1024 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & 0o077 != 0 || meta.nlink() != 1 {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
    }
    Ok(true)
}

impl Preferences {
    pub(super) fn open(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let loaded = match check(&path) {
            Ok(false) => Some(Settings::default()),
            Ok(true) => fs::read(path)
                .ok()
                .and_then(|raw| serde_json::from_slice::<Settings>(&raw).ok())
                .map(|mut s| {
                    s.feedback_weights.migrate_legacy();
                    s
                })
                .filter(|s| s.validate().is_ok()),
            Err(_) => None,
        };
        Self {
            dir: dir.to_owned(),
            revision: id(),
            blocked: loaded.is_none(),
            settings: loaded.unwrap_or_default(),
        }
    }
    pub(super) fn revision(&self) -> &str {
        &self.revision
    }
    pub(super) fn voice_id(&self) -> &str {
        &self.settings.voice_id
    }
    pub(super) fn feedback(&self) -> Feedback {
        self.settings.feedback
    }
    pub(super) fn vision(&self, saved: &super::storage::Saved) -> Option<&super::vision::Config> {
        if self.blocked || !self.settings.grants_valid(saved) {
            return None;
        }
        self.settings.vision.as_ref().filter(|v| v.enabled)
    }
    #[cfg(all(test, unix))]
    pub(super) fn fixture_vision_room(&mut self, room: &str) {
        self.settings.room_id = room.to_owned();
    }
    pub(super) fn vision_room(&self, room: &str) -> bool {
        !room.is_empty() && room == self.settings.room_id
    }
    pub(super) fn feedback_weights(&self) -> FeedbackWeights {
        self.settings.feedback_weights
    }
    pub(super) fn speech_motion(&self) -> SpeechMotion {
        self.settings.speech_motion
    }
    pub(super) fn instant_join(&self) -> bool {
        self.settings.instant_join
    }
    #[cfg(unix)]
    pub(super) fn role_name(&self) -> Option<&str> {
        self.settings.role.as_ref().map(|r| r.name.trim())
    }
    pub(super) fn role_text(&self) -> Option<String> {
        self.settings
            .role
            .as_ref()
            .map(|r| format!("你叫{}。\n{}", r.name, r.prompt))
    }
    pub(super) fn name(&self) -> &str {
        self.settings
            .role
            .as_ref()
            .map_or(DEFAULT_NAME, |r| r.name.as_str())
    }
    fn view(&self) -> R<Json<Value>> {
        if self.blocked {
            return Err(internal());
        }
        let mut settings = json!(&self.settings);
        if let Some(fields) = settings.as_object_mut() {
            fields.remove("collect_hold");
            fields.remove("assistant_hold");
            fields.remove("vision_target");
        }
        Ok(Json(json!({"revision":self.revision,"settings":settings,
            "room_monitor_available":crate::collection::monitoring_available(),
            "default_role":{"name":DEFAULT_NAME,"prompt":DEFAULT_PROMPT}})))
    }
    pub(super) fn output_enabled(&self) -> bool {
        self.settings.obs
    }
    pub(super) fn auto_target(&self, run: &crate::collection::Run) -> Option<&Target> {
        let (room, session) = run.target();
        if self.blocked
            || self.settings.room_id != room
            || self.settings.assistant_hold.as_deref() == Some(session)
        {
            return None;
        }
        self.settings.auto_assistant.as_ref()
    }
    pub(super) fn startup_role(&self) -> String {
        self.role_text()
            .unwrap_or_else(|| format!("你叫{DEFAULT_NAME}。\n{DEFAULT_PROMPT}"))
    }
    // Replacing a credential clears test sessions. Neither a different
    // destination nor a newly authorized account inherits a prior grant.
    pub(super) fn check_target(&mut self, saved: &super::storage::Saved) -> R<()> {
        let clear_auto = self
            .settings
            .auto_assistant
            .as_ref()
            .is_some_and(|a| !a.matches(saved));
        let clear_vision =
            self.settings.vision_target.is_some() && !self.settings.grants_valid(saved);
        if clear_auto || clear_vision {
            let mut next = self.settings.clone();
            if clear_auto {
                next.auto_assistant = None;
                next.assistant_hold = None;
            }
            if clear_vision {
                next.disable_vision();
            }
            self.save(next)?;
        }
        Ok(())
    }

    pub(super) fn hold(&mut self, run: &crate::collection::Run, assistant: bool) {
        let (room, session) = run.target();
        if self.settings.room_id != room || self.blocked {
            return;
        }
        let mut next = self.settings.clone();
        if assistant && next.auto_assistant.is_some() {
            next.assistant_hold = Some(session.to_owned());
        } else if !assistant && next.auto_collect {
            next.collect_hold = Some(session.to_owned());
        } else {
            return;
        }
        // Stopping must still succeed if the preference file becomes read-only.
        if self.save(next.clone()).is_err() {
            self.settings = next;
            self.revision = id();
            eprintln!("Could not persist manual stop for the current broadcast");
        }
    }
    fn save(&mut self, next: Settings) -> R<()> {
        if self.blocked {
            return Err(internal());
        }
        next.validate()?;
        if next == self.settings {
            return Ok(());
        }
        check(&self.dir.join(FILE)).map_err(|_| internal())?;
        crate::data::save(&self.dir, FILE, &next).map_err(|_| internal())?;
        self.settings = next;
        self.revision = id();
        Ok(())
    }
    // Persist a live change before applying it, so a failed write cannot
    // leave the running assistant and the next start with different settings.
    pub(super) fn live_feedback(&mut self, feedback: Feedback, can_speak: bool) -> R<()> {
        let mut next = self.settings.clone();
        next.feedback = Feedback {
            speak: if can_speak {
                feedback.speak
            } else {
                next.feedback.speak
            },
            ..feedback
        };
        self.save(next)
    }
    pub(super) fn live_voice(&mut self, voice: Option<&str>) -> R<()> {
        let mut next = self.settings.clone();
        next.voice_id = voice.unwrap_or_default().to_owned();
        if voice.is_none() {
            next.feedback.speak = false;
        }
        self.save(next)
    }
    pub(super) fn start(&mut self, obs: bool, voice: Option<&str>, feedback: Feedback) -> R<()> {
        let mut next = self.settings.clone();
        next.obs = obs;
        if obs {
            next.voice_id = voice.unwrap_or_default().to_owned();
        }
        next.feedback = Feedback {
            speak: if obs && voice.is_some() {
                feedback.speak
            } else {
                next.feedback.speak
            },
            ..feedback
        };
        self.save(next)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    revision: String,
    room_id: Option<String>,
    room_check_enabled: Option<bool>,
    room_check_seconds: Option<u64>,
    auto_collect: Option<bool>,
    auto_assistant: Option<bool>,
    vision: Option<super::vision::Config>,
    model_revision: Option<String>,
    role: Option<Role>,
    voice_id: Option<String>,
    obs: Option<bool>,
    feedback: Option<Feedback>,
    feedback_weights: Option<FeedbackWeights>,
    speech_motion: Option<SpeechMotion>,
    instant_join: Option<bool>,
    pet_prompt: Option<String>,
    key_preview: Option<bool>,
    preview_muted: Option<bool>,
    preview_volume: Option<u8>,
    tab: Option<Tab>,
    audition_voice_id: Option<String>,
    audition_emotion: Option<String>,
    voice_studio: Option<bool>,
    visitor_page: Option<bool>,
}

pub(crate) fn restore_room(app: &App) -> R<()> {
    let mut s = app.models.inner.lock().map_err(|_| internal())?;
    s.sync_vision();
    let cfg = &s.preferences.settings;
    app.collector.configure_room(&cfg.room_id, cfg.schedule())
}

pub(crate) fn hold_collection(app: &App, run: &crate::collection::Run) {
    if let Ok(mut s) = app.models.inner.lock() {
        s.preferences.hold(run, false);
    }
}

pub async fn status(State(app): State<App>) -> R<Json<Value>> {
    app.models
        .inner
        .lock()
        .map_err(|_| internal())?
        .preferences
        .view()
}

pub async fn update(State(app): State<App>, Json(cmd): Json<Patch>) -> R<Json<Value>> {
    for key in [cmd.voice_id.as_ref(), cmd.audition_voice_id.as_ref()]
        .into_iter()
        .flatten()
    {
        if !key.is_empty()
            && (!crate::identifier(key)
                || !app
                    .db
                    .lock()
                    .map_err(|_| internal())?
                    .voices
                    .iter()
                    .any(|v| &v.id == key))
        {
            return Err(bad("所选音色不存在"));
        }
    }
    let _room_guard = cmd
        .room_id
        .as_deref()
        .map(|room| app.collector.room_edit(room))
        .transpose()?;
    let mut s = app.models.inner.lock().map_err(|_| internal())?;
    if cmd.revision != s.preferences.revision
        || (s.assistant.running() && (cmd.feedback.is_some() || cmd.obs.is_some()))
        || (s.assistant.uses_obs() && cmd.voice_id.is_some())
    {
        return Err(conflict());
    }
    let changes_room = cmd.room_id.is_some()
        || cmd.room_check_enabled.is_some()
        || cmd.room_check_seconds.is_some()
        || cmd.auto_collect.is_some();
    let enabling_vision = cmd.vision.as_ref().is_some_and(|v| v.enabled);
    if cmd.auto_assistant != Some(true) && !enabling_vision && cmd.model_revision.is_some() {
        return Err(bad("请核对自动启动的模型配置"));
    }
    if (cmd.auto_collect == Some(true) || cmd.auto_assistant == Some(true))
        && cmd.room_id.as_deref().is_none_or(str::is_empty)
    {
        return Err(bad("请同时确认自动启动的房间号"));
    }
    let mut next = s.preferences.settings.clone();
    if let Some(room) = cmd.room_id {
        if room != next.room_id {
            next.disable_vision();
            next.auto_collect = false;
            next.auto_assistant = None;
            next.collect_hold = None;
            next.assistant_hold = None;
        }
        next.room_id = room;
    }
    if let Some(enabled) = cmd.room_check_enabled {
        next.room_check_enabled = enabled
    }
    if let Some(seconds) = cmd.room_check_seconds {
        next.room_check_seconds = seconds
    }
    if let Some(enabled) = cmd.auto_collect {
        if enabled != next.auto_collect {
            next.collect_hold = None
        }
        next.auto_collect = enabled;
    }
    let mut start_now = false;
    if let Some(enabled) = cmd.auto_assistant {
        next.assistant_hold = None;
        next.auto_assistant = if enabled {
            if cmd.model_revision.as_deref() != Some(&s.revision) {
                return Err(conflict());
            }
            let hint = app.models.assistant_hint(&s);
            if !hint.is_empty() {
                return Err(bad(hint));
            }
            let provider = s.saved.selected.as_ref().ok_or_else(conflict)?;
            let profile = s.saved.connections.get(provider).ok_or_else(conflict)?;
            start_now = !s.assistant.running();
            Some(Target {
                provider: provider.clone(),
                model: profile.model.clone(),
            })
        } else {
            None
        };
    }
    if let Some(vision) = cmd.vision {
        vision.validate()?;
        if vision.enabled {
            if changes_room || cmd.model_revision.as_deref() != Some(&s.revision) {
                return Err(conflict());
            }
            if next.room_id.is_empty() {
                return Err(bad("请先在房间设置中填写房间号"));
            }
            let provider = s.saved.selected.as_ref().ok_or_else(conflict)?;
            if let Some(dst) = &vision.observer {
                app.models.observer_request(&s, dst)?;
            } else if !super::vision::supported(provider) {
                return Err(bad("当前模型接入暂不支持视觉感知"));
            }
            let hint = app.models.assistant_hint(&s);
            if !hint.is_empty() {
                return Err(bad(hint));
            }
            let model = s
                .saved
                .connections
                .get(provider)
                .ok_or_else(conflict)?
                .model
                .clone();
            next.vision_target = Some(Target {
                provider: provider.clone(),
                model,
            });
        } else {
            next.vision_target = None;
        }
        next.vision = Some(vision);
    }
    if let Some(role) = cmd.role {
        next.role = Some(role)
    }
    if let Some(key) = cmd.voice_id {
        next.voice_id = key
    }
    if let Some(obs) = cmd.obs {
        next.obs = obs
    }
    if let Some(flags) = cmd.feedback {
        next.feedback = flags
    }
    if let Some(weights) = cmd.feedback_weights {
        next.feedback_weights = weights
    }
    if let Some(mode) = cmd.speech_motion {
        next.speech_motion = mode;
    }
    if let Some(enabled) = cmd.instant_join {
        next.instant_join = enabled;
    }
    if let Some(prompt) = cmd.pet_prompt {
        next.pet_prompt = Some(prompt)
    }
    if let Some(show) = cmd.key_preview {
        next.key_preview = show
    }
    if let Some(muted) = cmd.preview_muted {
        next.preview_muted = muted
    }
    if let Some(volume) = cmd.preview_volume {
        next.preview_volume = volume
    }
    if let Some(tab) = cmd.tab {
        next.tab = tab
    }
    if let Some(key) = cmd.audition_voice_id {
        next.audition_voice_id = key
    }
    if let Some(emotion) = cmd.audition_emotion {
        next.audition_emotion = emotion
    }
    if let Some(studio) = cmd.voice_studio {
        next.voice_studio = studio;
        if studio {
            next.visitor_page = false;
        }
    }
    if let Some(show) = cmd.visitor_page {
        next.visitor_page = show;
        if show {
            next.voice_studio = false;
        }
    }
    s.preferences.save(next)?;
    s.sync_vision();
    if !s.preferences.instant_join() {
        s.assistant.cancel_greeting();
    }
    if cmd.instant_join == Some(false) {
        s.assistant.welcome.reset();
    } else if cmd.feedback_weights.is_some() && !super::assistant::obs::welcome::enabled(&s) {
        s.assistant.welcome.cancel();
    }
    let prefs = &s.preferences;
    if changes_room {
        app.collector
            .configure_room(&prefs.settings.room_id, prefs.settings.schedule())?;
    }
    let response = prefs.view()?;
    drop(s);
    drop(_room_guard);
    if start_now {
        if let Some(run) = app.collector.active_id()? {
            super::assistant::start_if_enabled(&app, &run);
        }
    }
    Ok(response)
}
