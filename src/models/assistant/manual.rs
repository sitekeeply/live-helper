//! A single operator line, independent of the agent and of room collection.
//! A ticket exposes only playback state. Only the first audio frame adds a feed row.
use super::{render_voice, App, Output, Playback};
use crate::{bad, id, internal, Fault, R};
use axum::{extract::State, http::StatusCode, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::time::{sleep, timeout};

pub(super) struct Line {
    id: String,
    stage: Stage,
}

enum Stage {
    Waiting,
    Live {
        #[cfg(unix)]
        text: String,
        #[cfg(unix)]
        motion: bool,
    },
    Done(Playback),
}

impl Output {
    pub(in crate::models::assistant) fn manual_busy(&self) -> bool {
        self.manual
            .as_ref()
            .is_some_and(|l| !matches!(l.stage, Stage::Done(_)))
    }
    pub(in crate::models::assistant) fn manual_live(&self) -> bool {
        matches!(
            self.manual.as_ref().map(|l| &l.stage),
            Some(Stage::Live { .. })
        )
    }
    pub(super) fn manual_owns(&self, ticket: &str) -> bool {
        self.manual_live() && self.manual.as_ref().is_some_and(|l| l.id == ticket)
    }
    pub(super) fn manual_status(&self) -> Option<Value> {
        let line = self.manual.as_ref()?;
        let state = match line.stage {
            Stage::Waiting => json!("queued"),
            Stage::Live { .. } => json!(self.state),
            Stage::Done(state) => json!(state),
        };
        Some(json!({"id":line.id,"state":state}))
    }
    pub(super) fn finish_manual(&mut self, state: Playback) {
        if let Some(line) = self
            .manual
            .as_mut()
            .filter(|l| matches!(l.stage, Stage::Live { .. }))
        {
            line.stage = Stage::Done(state);
        }
    }
    pub(super) fn cancel_waiting_line(&mut self) {
        if let Some(line) = self
            .manual
            .as_mut()
            .filter(|l| matches!(l.stage, Stage::Waiting))
        {
            line.stage = Stage::Done(Playback::Cancelled);
        }
    }
    #[cfg(unix)]
    pub(super) fn manual_text(&self) -> Option<&str> {
        match &self.manual.as_ref()?.stage {
            Stage::Live { text, .. } => Some(text),
            _ => None,
        }
    }
    #[cfg(unix)]
    pub(super) fn manual_frame(&self, client: &str) -> Option<Value> {
        let Stage::Live { motion, .. } = &self.manual.as_ref()?.stage else {
            return None;
        };
        self.clip.as_ref()?;
        Some(
            json!({"id":self.frame,"type":"speak","text":null,"caption":false,
            "motion":motion,"audio":self.owns(client),"playback":self.state}),
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Speak {
    voice_id: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StopSpeech {
    id: String,
}

pub(crate) async fn speak(State(app): State<App>, Json(cmd): Json<Speak>) -> R<Json<Value>> {
    let text = cmd.text.trim();
    if text.is_empty()
        || text.chars().count() > 120
        || text.chars().any(|c| {
            c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
    {
        return Err(bad("请输入 1 至 120 字的单行发言"));
    }
    if cmd.voice_id.is_empty() {
        return Err(bad("请先选择助理音色"));
    }
    super::super::validate_assistant_voice(&app, true, Some(&cmd.voice_id))?;
    let ticket = id();
    let generation = {
        let mut s = app.models.inner.lock().map_err(|_| internal())?;
        if !cfg!(unix) || !s.pets.stream_enabled() {
            return Err(bad("请先开启 OBS 视频流"));
        }
        if cmd.voice_id != s.preferences.voice_id() {
            return Err(Fault(StatusCode::CONFLICT, "助理音色已变化，请重新确认"));
        }
        let output = &mut s.assistant.output;
        output.expire();
        if output.manual_busy() {
            return Err(Fault(StatusCode::CONFLICT, "上一条手动发言尚未结束"));
        }
        let generation = output
            .source
            .as_ref()
            .ok_or(Fault(StatusCode::SERVICE_UNAVAILABLE, "OBS 编码器尚未就绪"))?
            .generation
            .clone();
        output.manual = Some(Line {
            id: ticket.clone(),
            stage: Stage::Waiting,
        });
        generation
    };
    let reply = json!({"id":ticket});
    tokio::spawn(play(app, ticket, generation, cmd.voice_id, text.to_owned()));
    Ok(Json(reply))
}

pub(crate) async fn stop_speech(
    State(app): State<App>,
    Json(cmd): Json<StopSpeech>,
) -> R<Json<Value>> {
    let mut s = app.models.inner.lock().map_err(|_| internal())?;
    let output = &mut s.assistant.output;
    if output.manual.as_ref().is_none_or(|l| l.id != cmd.id) {
        return Err(Fault(StatusCode::CONFLICT, "这条发言已失效"));
    }
    // A waiting line must never stop the automatic cue that owns the stream.
    if output.manual_live() {
        output.stop()
    } else {
        output.cancel_waiting_line()
    }
    Ok(Json(json!({"manual_speech":output.manual_status()})))
}

async fn play(app: App, ticket: String, generation: String, voice: String, text: String) {
    let slot = timeout(Duration::from_secs(30), app.models.playback.lock()).await;
    {
        let Ok(mut s) = app.models.inner.lock() else {
            return;
        };
        #[cfg(unix)]
        let feedback = s.preferences.feedback();
        let output = &mut s.assistant.output;
        let valid = output.valid(&generation);
        let Some(line) = output
            .manual
            .as_mut()
            .filter(|l| l.id == ticket && matches!(l.stage, Stage::Waiting))
        else {
            return;
        };
        if !valid {
            line.stage = Stage::Done(Playback::Cancelled);
            return;
        }
        if slot.is_err() {
            line.stage = Stage::Done(Playback::Busy);
            return;
        }
        line.stage = Stage::Live {
            #[cfg(unix)]
            text: text.clone(),
            #[cfg(unix)]
            motion: feedback.animate,
        };
        output.state = Playback::Preparing;
    }
    let prepared = render_voice(&app, &ticket, &text, generation, voice).await;
    {
        let Ok(mut s) = app.models.inner.lock() else {
            return;
        };
        let output = &mut s.assistant.output;
        if !output.manual_owns(&ticket) || !output.preparing() {
            return;
        }
        output.present(Some(prepared));
    }
    // Keep the FIFO permit until the encoder ends/cancels the clip or its
    // lease expires. No room, model, or controller connection is required.
    loop {
        {
            let Ok(mut s) = app.models.inner.lock() else {
                return;
            };
            let output = &mut s.assistant.output;
            if !output.manual_owns(&ticket) || !output.pending() {
                break;
            }
        }
        sleep(Duration::from_millis(50)).await;
    }
    drop(slot);
}
