//! Desk preferences only. Never persist consent, run state, credentials or events.
use super::{
    bad, conflict,
    decision::{Feedback, FeedbackWeights},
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
    Assistant,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    room_id: String,
    role: Option<Role>,
    voice_id: String,
    obs: bool,
    feedback: Feedback,
    feedback_weights: FeedbackWeights,
    instant_join: bool,
    pet_prompt: Option<String>,
    key_preview: bool,
    preview_muted: bool,
    preview_volume: u8,
    tab: Tab,
    audition_voice_id: String,
    audition_emotion: String,
    voice_studio: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            room_id: String::new(),
            role: None,
            voice_id: String::new(),
            obs: false,
            feedback: Feedback::initial(true),
            feedback_weights: FeedbackWeights::default(),
            instant_join: true,
            pet_prompt: None,
            key_preview: false,
            preview_muted: false,
            preview_volume: 100,
            tab: Tab::All,
            audition_voice_id: String::new(),
            audition_emotion: crate::data::EMOTIONS[0].0.into(),
            voice_studio: false,
        }
    }
}
impl Settings {
    fn validate(&self) -> R<()> {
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
    #[cfg(unix)]
    pub(super) fn feedback(&self) -> Feedback {
        self.settings.feedback
    }
    pub(super) fn feedback_weights(&self) -> FeedbackWeights {
        self.settings.feedback_weights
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
            .map_or("小满", |r| r.name.as_str())
    }
    fn view(&self) -> R<Json<Value>> {
        if self.blocked {
            return Err(internal());
        }
        Ok(Json(
            json!({"revision":self.revision,"settings":self.settings}),
        ))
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
    role: Option<Role>,
    voice_id: Option<String>,
    obs: Option<bool>,
    feedback: Option<Feedback>,
    feedback_weights: Option<FeedbackWeights>,
    instant_join: Option<bool>,
    pet_prompt: Option<String>,
    key_preview: Option<bool>,
    preview_muted: Option<bool>,
    preview_volume: Option<u8>,
    tab: Option<Tab>,
    audition_voice_id: Option<String>,
    audition_emotion: Option<String>,
    voice_studio: Option<bool>,
}

pub(crate) fn restore_room(app: &App) -> R<()> {
    let s = app.models.inner.lock().map_err(|_| internal())?;
    app.collector
        .configure_room(&s.preferences.settings.room_id)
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
    let prefs = &mut s.preferences;
    let mut next = prefs.settings.clone();
    if let Some(room) = cmd.room_id {
        next.room_id = room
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
        next.voice_studio = studio
    }
    prefs.save(next)?;
    if !prefs.instant_join() {
        s.assistant.cancel_greeting();
    }
    if cmd.instant_join == Some(false) {
        s.assistant.welcome.reset();
    } else if cmd.feedback_weights.is_some() && !super::assistant::obs::welcome::enabled(&s) {
        s.assistant.welcome.cancel();
    }
    let prefs = &s.preferences;
    if _room_guard.is_some() {
        app.collector.configure_room(&prefs.settings.room_id)?;
    }
    prefs.view()
}
