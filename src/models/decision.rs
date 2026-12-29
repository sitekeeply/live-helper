//! One decision format for connection checks and manually started live previews.
//! Only validated, visible actions can be projected into the assistant feed.
use super::{Failure, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

pub const RULES: &str = include_str!("assistant-system.txt");

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub handle: Option<String>,
    pub turns: u64,
    // A bounded summary, never the model output text.
    pub last_actions: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(from = "FeedbackInput")]
pub(super) struct Feedback {
    pub speak: bool,
    pub bubble: bool,
    pub animate: bool,
    pub walk: bool,
}

// Before the separate switch, disabling gestures also disabled walking.
// Preserve that choice when reading an older file or starting from an old tab.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FeedbackInput {
    speak: bool,
    bubble: bool,
    animate: bool,
    walk: Option<bool>,
}
impl From<FeedbackInput> for Feedback {
    fn from(v: FeedbackInput) -> Self {
        Self {
            speak: v.speak,
            bubble: v.bubble,
            animate: v.animate,
            walk: v.walk.unwrap_or(v.animate),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FeedbackWeights {
    walk: u16,
    animate: u16,
    speak: u16,
    bubble: u16,
}
impl Default for FeedbackWeights {
    fn default() -> Self {
        Self {
            walk: 50,
            animate: 30,
            speak: 10,
            bubble: 10,
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Draw {
    pub primary: &'static str,
    pub walk: bool,
}

impl FeedbackWeights {
    pub(super) fn valid(self) -> bool {
        [self.walk, self.animate, self.speak, self.bubble]
            .into_iter()
            .all(|w| w <= 100)
    }
    // Only on disk: keep the proportions of older 1..=1000 configurations.
    // New API writes must be within the slider bounds without conversion.
    pub(super) fn migrate_legacy(&mut self) {
        let max = self.walk.max(self.animate).max(self.speak).max(self.bubble);
        if (101..=1000).contains(&max)
            && self.walk.min(self.animate).min(self.speak).min(self.bubble) > 0
        {
            let max = u32::from(max);
            for w in [
                &mut self.walk,
                &mut self.animate,
                &mut self.speak,
                &mut self.bubble,
            ] {
                *w = ((u32::from(*w) * 100 + max / 2) / max).max(1) as u16;
            }
        }
    }
    // The visual hello has already played. Prefer one short welcome on an enabled channel.
    pub(super) fn welcome_primary(self, enabled: Feedback) -> Option<&'static str> {
        if enabled.speak && self.speak > 0 {
            Some("speak")
        } else if enabled.bubble && self.bubble > 0 {
            Some("bubble")
        } else {
            None
        }
    }

    // The two rolls are independent: changing the primary weights can never
    // dilute a walk, and a walk can never displace a primary response.
    pub(super) fn draw(self, enabled: Feedback, primary_roll: u32, walk_roll: u32) -> Option<Draw> {
        let walk = enabled.walk && walk_roll % 100 < u32::from(self.walk);
        let primary = self
            .select_primary(enabled, primary_roll)
            .or_else(|| walk.then_some("walk"))?;
        Some(Draw { primary, walk })
    }

    fn select_primary(self, enabled: Feedback, random: u32) -> Option<&'static str> {
        let entries = [
            ("animate", self.animate, enabled.animate),
            ("speak", self.speak, enabled.speak),
            ("bubble", self.bubble, enabled.bubble),
        ];
        let mut available = entries.into_iter().filter(|(_, w, on)| *on && *w > 0);
        let total: u32 = available.clone().map(|(_, w, _)| u32::from(w)).sum();
        let mut ticket = random.checked_rem(total)?;
        available.find_map(|(kind, w, _)| {
            if ticket < u32::from(w) {
                Some(kind)
            } else {
                ticket -= u32::from(w);
                None
            }
        })
    }
}

impl Feedback {
    pub(super) fn initial(speak: bool) -> Self {
        Self {
            speak,
            bubble: true,
            animate: true,
            walk: true,
        }
    }
    pub(super) fn any(self) -> bool {
        self.speak || self.bubble || self.animate || self.walk
    }
    pub(super) fn allows(self, a: &Action) -> bool {
        match a {
            Action::Speak { .. } => self.speak,
            Action::Bubble { .. } => self.bubble,
            Action::Animate { .. } => self.animate,
            Action::Walk { .. } => self.walk,
        }
    }
}
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum SpeechMotion {
    #[default]
    Auto,
    Repeat,
    Sequence,
}

pub struct Batch {
    speech_motion: SpeechMotion,
    id: String,
    ids: Vec<String>,
    welcomed: Vec<String>,
    pub input: String,
    pub(super) image: Option<String>,
    allowed: Vec<String>,
    feedback: Feedback,
    can_walk: bool,
    primary: Option<&'static str>,
    join_gesture: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    batch_id: String,
    event_ids: Vec<String>,
    cancel_pending: Vec<String>,
    actions: Vec<DecisionItem>,
    walk_target: Option<[u8; 2]>,
}

// Use a single constrained object per reply, with an explicit choice of
// channel before its payload. Some clients consistently selected the last
// nested anyOf variant even when it would only echo the current position.
#[derive(Deserialize)]
#[serde(untagged)]
enum DecisionItem {
    Group(Group),
    // Older compatible endpoints can still send the validated flat form.
    Legacy(Proposal),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    kind: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    motions: Vec<String>,
    #[serde(default)]
    target: Vec<u8>,
}
impl DecisionItem {
    fn into_proposal(self) -> Result<Proposal> {
        let Group {
            kind,
            text,
            mut motions,
            target,
        } = match self {
            Self::Legacy(p) => return Ok(p),
            Self::Group(group) => group,
        };
        let action = match (kind.as_str(), target.as_slice()) {
            ("speak", []) => Action::Speak { text },
            ("bubble", []) => Action::Bubble { text },
            ("animate", []) if text.is_empty() && !motions.is_empty() => Action::Animate {
                action: motions.remove(0),
            },
            ("walk", [x, y]) if text.is_empty() && motions.is_empty() => {
                Action::Walk { x: *x, y: *y }
            }
            _ => return Err(Failure::InvalidOutput),
        };
        Ok(Proposal { action, motions })
    }
}

// Grouping belongs to the agent. Flat legacy actions stay independent, and
// explicit motions use the same allow-list and budget as single gestures.
#[derive(Deserialize, Debug, PartialEq)]
pub(super) struct Proposal {
    #[serde(default)]
    pub motions: Vec<String>,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Default)]
pub(super) struct Stage {
    pub speech_motion: SpeechMotion,
    pub position: Option<[u8; 2]>,
    pub primary: Option<&'static str>,
    pub recent: Vec<Value>,
    pub snapshot: Option<super::vision::Snapshot>,
    pub observation: Option<Value>,
    pub join_gesture: Option<String>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Action {
    Bubble { text: String },
    Speak { text: String },
    Animate { action: String },
    Walk { x: u8, y: u8 },
}
impl Action {
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Self::Bubble { .. } => "bubble",
            Self::Speak { .. } => "speak",
            Self::Animate { .. } => "animate",
            Self::Walk { .. } => "walk",
        }
    }
}
fn walk_after(primary: Option<&str>, can_walk: bool) -> bool {
    can_walk && primary.is_some_and(|kind| kind != "walk")
}

impl Batch {
    pub fn sample(session: &Session) -> Self {
        let id = uuid::Uuid::new_v4().to_string();
        let input = json!({
            "batch_id":id,
            "mode":"connection_check",
            "output":{"obs":false,"voice":true,"bubble":true,"animate":true,"walk":false},
            "available_actions":[{"id":"wave","label":"挥手"},{"id":"idle","label":"待机"},{"id":"happy","label":"开心"}],
            "history":{"completed_turns":session.turns,"last_actions":session.last_actions},
            "events":[
                {"id":"join-1","type":"join","viewer":"模拟观众"},
                {"id":"chat-1","type":"chat","viewer":"模拟观众","text":"可以挥挥手吗？"}
            ],
            "pending":[]
        })
        .to_string();
        Self {
            image: None,
            id,
            ids: vec!["join-1".into(), "chat-1".into()],
            welcomed: Vec::new(),
            allowed: vec!["idle".into(), "happy".into(), "wave".into()],
            feedback: Feedback::initial(true),
            can_walk: false,
            primary: None,
            speech_motion: SpeechMotion::default(),
            join_gesture: None,
            input,
        }
    }

    pub(super) fn live(
        session: &Session,
        role: &str,
        events: &[crate::collection::Interaction],
        motions: &[super::pets::Motion],
        obs: bool,
        feedback: Feedback,
        stage: Stage,
    ) -> Self {
        let id = uuid::Uuid::new_v4().to_string();
        let position = stage.position.filter(|_| feedback.walk);
        let motions = motions
            .iter()
            .filter(|m| feedback.animate && m.is_gesture());
        let ids = events.iter().map(|e| e.id.clone()).collect();
        let input = json!({
            "batch_id":id,"mode":"live_preview","role":role,
            "trigger":if !events.is_empty() { "interaction" } else if stage.observation.is_some() { "vision" } else { "timer" },
            "snapshot":stage.snapshot,
            "observation":stage.observation,
            "events":events,
            "output":{"obs":obs,"voice":feedback.speak,"bubble":feedback.bubble,"animate":feedback.animate,"walk":position.is_some()},
            "primary_kind":stage.primary,
            "speech_motion":stage.speech_motion,
            "join_gesture":stage.join_gesture,
            "walk_after":walk_after(stage.primary,position.is_some()),
            "current_position_percent":position,
            "available_actions":motions.clone().map(|m|json!({"id":m.id,"label":m.label,"duration_ms":m.duration()})).collect::<Vec<_>>(),
            "history":{"completed_turns":session.turns,"last_actions":session.last_actions,
                "recent_feedback":stage.recent},
            "pending":[]
        })
        .to_string();
        Self {
            image: None,
            id,
            ids,
            welcomed: events
                .iter()
                .filter(|e| e.welcome_queued)
                .map(|e| e.id.clone())
                .collect(),
            input,
            allowed: motions.map(|m| m.id.clone()).collect(),
            feedback,
            can_walk: position.is_some(),
            primary: stage.primary,
            speech_motion: stage.speech_motion,
            join_gesture: stage.join_gesture,
        }
    }
    // Live timer batches have no event IDs. Connection checks and
    // interactions always have at least one real, batch-scoped ID.
    pub(super) fn is_timer(&self) -> bool {
        self.ids.is_empty()
    }

    fn walk_after(&self) -> bool {
        walk_after(self.primary, self.can_walk)
    }

    pub(super) fn validate(&self, text: &str) -> Result<Vec<Proposal>> {
        if text.len() > 8192 {
            return Err(Failure::InvalidOutput);
        }
        let d: Decision = serde_json::from_str(text).map_err(|_| Failure::InvalidOutput)?;
        let mut actions = d
            .actions
            .into_iter()
            .map(DecisionItem::into_proposal)
            .collect::<Result<Vec<_>>>()?;
        let mut seen = HashSet::new();
        if d.batch_id != self.id
            || !d.cancel_pending.is_empty()
            || actions.iter().map(|p| 1 + p.motions.len()).sum::<usize>()
                + usize::from(d.walk_target.is_some())
                > 4
            || (!self.is_timer()
                && (!actions.is_empty() || d.walk_target.is_some())
                && d.event_ids.is_empty())
            || d.event_ids
                .iter()
                .any(|s| !self.ids.contains(s) || !seen.insert(s))
        {
            return Err(Failure::InvalidOutput);
        }
        for Proposal { action, motions } in &actions {
            if !self.feedback.allows(action)
                || (!motions.is_empty()
                    && (!self.feedback.animate || matches!(action, Action::Walk { .. })))
                || motions.iter().any(|id| !self.allowed.contains(id))
                || matches!(action,Action::Walk{x,y} if !self.can_walk||*x>100||*y>100)
            {
                return Err(Failure::InvalidOutput);
            }
            if matches!(action,Action::Animate{action} if !self.allowed.contains(action)) {
                return Err(Failure::InvalidOutput);
            }
            if let Action::Speak { text } | Action::Bubble { text } = action {
                if text.trim().is_empty()
                    || text.chars().count() > 120
                    || text.chars().any(|c| {
                        c.is_control()
                            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                    })
                {
                    return Err(Failure::InvalidOutput);
                }
            }
        }
        // Constrain even endpoints that do not enforce the JSON schema.
        // The optional walk is separate so it never crowds out a greeting.
        if let Some(kind) = self.primary {
            actions.retain(|p| p.action.kind() == kind);
            actions.truncate(1);
        }
        if let Some(played) = &self.join_gesture {
            actions.retain_mut(|p| {
                p.motions.retain(|m| m != played);
                if let Action::Animate { action } = &mut p.action {
                    if action == played {
                        if p.motions.is_empty() {
                            return false;
                        }
                        *action = p.motions.remove(0);
                    }
                }
                true
            });
        }
        // Compatible endpoints may ignore maxItems. Never discard the audio
        // or choose a different gesture when the user requested one loop.
        if self.speech_motion == SpeechMotion::Repeat {
            for item in &mut actions {
                if matches!(item.action, Action::Speak { .. }) {
                    item.motions.truncate(1);
                }
            }
        }
        if let Some([x, y]) = d.walk_target {
            if !self.walk_after() || x > 100 || y > 100 {
                return Err(Failure::InvalidOutput);
            }
            actions.push(Proposal {
                action: Action::Walk { x, y },
                motions: Vec::new(),
            });
        }
        // A model can see every new event, including a quick welcome.
        // Accept follow-ups only when they refer to an unhandled event.
        if !self.welcomed.is_empty() && d.event_ids.iter().all(|id| self.welcomed.contains(id)) {
            actions.clear();
        }
        Ok(actions)
    }
    pub fn schema(&self) -> Value {
        let mut kinds = Vec::new();
        if self.feedback.speak {
            kinds.push("speak");
        }
        if self.feedback.bubble {
            kinds.push("bubble");
        }
        if !self.allowed.is_empty() {
            kinds.push("animate");
        }
        if self.can_walk {
            kinds.push("walk");
        }
        if let Some(primary) = self.primary {
            kinds.retain(|kind| *kind == primary);
        }
        let mut fields = json!({"kind":{"type":"string","enum":kinds}});
        let mut required = vec!["kind"];
        if kinds.iter().any(|kind| matches!(*kind, "speak" | "bubble")) {
            fields["text"] = json!({"type":"string"});
            required.push("text");
        }
        if !self.allowed.is_empty() && self.primary != Some("walk") {
            let max_motions = 4
                - usize::from(matches!(self.primary, Some("speak" | "bubble")))
                - usize::from(self.walk_after());
            let (min, max) = match (self.primary, self.speech_motion) {
                (Some("speak"), SpeechMotion::Repeat) => (1, 1),
                (Some("speak"), SpeechMotion::Sequence) => (2.min(self.allowed.len()), max_motions),
                _ => (usize::from(self.primary == Some("animate")), max_motions),
            };
            fields["motions"] = json!({"type":"array","minItems":min,"maxItems":max,"items":{"type":"string","enum":self.allowed}});
            required.push("motions");
        }
        if kinds.contains(&"walk") {
            fields["target"] = json!({"type":"array","minItems":if self.primary.is_some() {2} else {0},"maxItems":2,
                "items":{"type":"integer","minimum":0,"maximum":100}});
            required.push("target");
        }
        // An empty enum is not valid JSON Schema. The timer still requires
        // the field so all clients can use the same response structure.
        let event_ids = if self.is_timer() {
            json!({"type":"array","maxItems":0,"items":{"type":"string"}})
        } else {
            json!({"type":"array","items":{"type":"string","enum":self.ids}})
        };
        let mut schema = json!({
            "type":"object","additionalProperties":false,
            "properties":{
                "batch_id":{"type":"string","enum":[self.id]},
                "event_ids":event_ids,
                "cancel_pending":{"type":"array","items":{"type":"string"}},
                "actions":{"type":"array","maxItems":if self.primary.is_some(){1}else{4},"items":{"type":"object","additionalProperties":false,
                    "properties":fields,"required":required}}
            },"required":["batch_id","event_ids","cancel_pending","actions"]
        });
        if self.walk_after() {
            schema["properties"]["walk_target"] = json!({"type":["array","null"],"minItems":2,"maxItems":2,
                "items":{"type":"integer","minimum":0,"maximum":100}});
            schema["required"]
                .as_array_mut()
                .unwrap()
                .push(json!("walk_target"));
        }
        schema
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walking_only_uses_the_absolute_percentage_even_without_a_primary() {
        let all = Feedback::initial(true);
        let zero = FeedbackWeights {
            walk: 0,
            animate: 0,
            speak: 0,
            bubble: 0,
        };
        assert!(zero.valid());
        assert!(!FeedbackWeights { walk: 101, ..zero }.valid());
        for walk in [0, 1, 30, 50, 99, 100] {
            let weights = FeedbackWeights { walk, ..zero };
            let mut hits = 0;
            for roll in 0..100 {
                let draw = weights.draw(all, 17, roll);
                if let Some(d) = draw {
                    assert_eq!(
                        d,
                        Draw {
                            primary: "walk",
                            walk: true
                        }
                    );
                    hits += 1;
                }
                assert_eq!(
                    weights.draw(Feedback { walk: false, ..all }, 17, roll),
                    None
                );
            }
            assert_eq!(hits, walk);
        }
    }

    #[test]
    fn changing_walk_chance_never_changes_the_primary_distribution() {
        let all = Feedback::initial(true);
        for walk in [0, 1, 30, 50, 99, 100] {
            let weights = FeedbackWeights {
                walk,
                ..FeedbackWeights::default()
            };
            let mut counts = [0u32; 3];
            let mut with_walk = [0u32; 3];
            for main in 0..50 {
                for step in 0..100 {
                    let draw = weights.draw(all, main, step).unwrap();
                    let index = match draw.primary {
                        "animate" => 0,
                        "speak" => 1,
                        "bubble" => 2,
                        _ => panic!("walk displaced the primary"),
                    };
                    counts[index] += 1;
                    with_walk[index] += u32::from(draw.walk);
                    let off = weights
                        .draw(Feedback { walk: false, ..all }, main, step)
                        .unwrap();
                    assert_eq!(off.primary, draw.primary);
                    assert!(!off.walk);
                }
            }
            assert_eq!(counts, [3000, 1000, 1000]);
            assert_eq!(with_walk, [30, 10, 10].map(|w| w * u32::from(walk)));
        }
    }

    #[test]
    fn disabled_primary_channels_preserve_the_walk_chance() {
        let weights = FeedbackWeights {
            walk: 33,
            animate: 100,
            speak: 100,
            bubble: 100,
        };
        let mut enabled = Feedback {
            bubble: false,
            ..Feedback::initial(true)
        };
        for main in 0..200 {
            let draw = weights.draw(enabled, main, 32).unwrap();
            assert_eq!(draw.primary, if main < 100 { "animate" } else { "speak" });
            assert!(draw.walk);
            assert!(!weights.draw(enabled, main, 33).unwrap().walk);
        }
        enabled.animate = false;
        for n in 0..100 {
            let draw = weights.draw(enabled, n, n).unwrap();
            assert_eq!(draw.primary, "speak");
            assert_eq!(draw.walk, n < 33);
        }
        enabled.speak = false;
        assert_eq!(weights.draw(enabled, 0, 33), None);
        assert_eq!(weights.draw(enabled, 0, 32).unwrap().primary, "walk");
        for animate in [false, true] {
            let old: Feedback =
                serde_json::from_value(json!({"speak":false,"bubble":false,"animate":animate}))
                    .unwrap();
            assert_eq!(old.walk, animate);
        }
    }

    #[test]
    fn welcomed_join_prioritizes_enabled_channels_and_never_repeats_the_wave() {
        let mut weights = FeedbackWeights::default();
        let all = Feedback::initial(true);
        assert_eq!(weights.welcome_primary(all), Some("speak"));
        assert_eq!(
            weights.welcome_primary(Feedback::initial(false)),
            Some("bubble")
        );
        weights.speak = 0;
        assert_eq!(weights.welcome_primary(all), Some("bubble"));
        weights.bubble = 0;
        assert_eq!(weights.welcome_primary(all), None);

        let mut b = Batch::sample(&Session::default());
        b.join_gesture = Some("wave".into());
        let check = |actions: Value| {
            b.validate(
                &json!({"batch_id":b.id,"event_ids":["join-1"],
                "cancel_pending":[],"actions":actions})
                .to_string(),
            )
            .unwrap()
        };
        let cue = check(json!([{"kind":"speak","text":"欢迎！","motions":["wave","happy"]}]));
        assert_eq!(cue.len(), 1);
        assert_eq!(cue[0].motions, vec!["happy"]);
        assert!(check(json!([{"kind":"animate","motions":["wave"]}])).is_empty());
    }

    #[test]
    fn a_handled_join_does_not_trigger_a_second_welcome_or_hide_a_chat() {
        let mut batch = Batch::sample(&Session::default());
        batch.welcomed.push("join-1".into());
        let response = |id: &str| {
            batch.validate(
                &json!({
                    "batch_id":batch.id,"event_ids":[id],"cancel_pending":[],
                    "actions":[{"kind":"speak","text":"模拟回复"}]
                })
                .to_string(),
            )
        };
        assert!(response("join-1").unwrap().is_empty());
        assert_eq!(response("chat-1").unwrap().len(), 1);
        assert!(response("unknown").is_err());
    }

    #[test]
    fn speech_motion_modes_are_limited_to_enabled_speech_gestures() {
        let pets = tempfile::tempdir().unwrap();
        let library = super::super::pets::Library::open(pets.path());
        let batch = |mode, animate| {
            Batch::live(
                &Session::default(),
                "",
                &[],
                library.actions(),
                true,
                Feedback {
                    animate,
                    ..Feedback::initial(true)
                },
                Stage {
                    primary: Some("speak"),
                    speech_motion: mode,
                    ..Stage::default()
                },
            )
        };
        for (mode, label, min, max) in [
            (SpeechMotion::Auto, "auto", 0, 3),
            (SpeechMotion::Repeat, "repeat", 1, 1),
            (SpeechMotion::Sequence, "sequence", 2, 3),
        ] {
            let b = batch(mode, true);
            let input: Value = serde_json::from_str(&b.input).unwrap();
            assert_eq!(input["speech_motion"], label);
            let schema = b.schema();
            let motions = &schema["properties"]["actions"]["items"]["properties"]["motions"];
            assert_eq!(motions["minItems"], min);
            assert_eq!(motions["maxItems"], max);
            let msg = json!({"batch_id":b.id,"event_ids":[],"cancel_pending":[],
                "actions":[{"kind":"speak","text":"模拟播报","motions":["wave","happy"]}]});
            let result = b.validate(&msg.to_string()).unwrap();
            assert_eq!(result[0].motions.len(), max.min(2));
            assert_eq!(result[0].motions[0], "wave");
            let disabled = batch(mode, false).schema();
            assert!(disabled["properties"]["actions"]["items"]["properties"]
                .get("motions")
                .is_none());
        }
    }

    #[test]
    fn timer_allows_an_unprompted_gesture_and_walk_but_never_invented_ids() {
        let b = Batch::live(
            &Session::default(),
            "",
            &[],
            &[super::super::pets::Motion {
                id: "wave".into(),
                label: "挥手".into(),
                frames: vec![0],
                frame_ms: 120,
            }],
            true,
            Feedback::initial(true),
            Stage {
                position: Some([10, 20]),
                primary: Some("animate"),
                ..Stage::default()
            },
        );
        let input: Value = serde_json::from_str(&b.input).unwrap();
        assert_eq!(input["trigger"], "timer");
        assert_eq!(input["snapshot"], Value::Null);
        assert_eq!(input["events"], json!([]));
        let schema = b.schema();
        assert_eq!(schema["properties"]["event_ids"]["maxItems"], 0);
        assert!(!schema.to_string().contains(r#""enum":[]"#));
        let mut reply = json!({
            "batch_id": b.id, "event_ids": [], "cancel_pending": [],
            "actions": [{"kind":"animate","motions":["wave"]}], "walk_target": [55,45]
        });
        assert_eq!(b.validate(&reply.to_string()).unwrap().len(), 2);
        reply["actions"] = json!([]);
        assert_eq!(b.validate(&reply.to_string()).unwrap().len(), 1);
        reply["event_ids"] = json!(["event-1"]);
        assert!(b.validate(&reply.to_string()).is_err());
        reply["event_ids"] = json!([]);
        reply["actions"] = json!([{"kind":"animate","motions":["unknown"]}]);
        assert!(b.validate(&reply.to_string()).is_err());
    }

    #[test]
    fn selected_primary_restricts_each_turn_but_keeps_optional_gestures() {
        let motion = super::super::pets::Motion {
            id: "wave".into(),
            label: "挥手".into(),
            frames: vec![0],
            frame_ms: 100,
        };
        for primary in ["walk", "animate", "speak", "bubble"] {
            let mut b = Batch::live(
                &Session::default(),
                "",
                &[],
                std::slice::from_ref(&motion),
                true,
                Feedback::initial(true),
                Stage {
                    position: Some([0, 0]),
                    primary: Some(primary),
                    ..Stage::default()
                },
            );
            b.ids.push("e".into());
            let input: Value = serde_json::from_str(&b.input).unwrap();
            assert_eq!(input["primary_kind"], primary);
            let schema = b.schema();
            let group = &schema["properties"]["actions"];
            assert_eq!(group["maxItems"], 1);
            let props = &group["items"]["properties"];
            assert_eq!(props["kind"]["enum"], json!([primary]));
            assert_eq!(props.get("target").is_some(), primary == "walk");
            assert_eq!(props.get("motions").is_some(), primary != "walk");
            assert_eq!(
                props.get("text").is_some(),
                matches!(primary, "bubble" | "speak")
            );
            let parse = |actions: Value| {
                b.validate(&json!({"batch_id":b.id,"event_ids":["e"],"cancel_pending":[],"actions":actions}).to_string()).unwrap()
            };
            assert!(parse(json!([])).is_empty());
            let mut group = json!({"kind":primary});
            if primary == "walk" {
                group["target"] = json!([81, 40]);
            } else {
                group["motions"] = json!(["wave"]);
            }
            if matches!(primary, "bubble" | "speak") {
                group["text"] = json!("嗨");
            }
            let result = parse(json!([group, group]));
            assert_eq!(result.len(), 1);
            assert_eq!(result[0].action.kind(), primary);
            if matches!(primary, "bubble" | "speak") {
                assert_eq!(result[0].motions, ["wave"]);
            }
            if primary != "walk" {
                assert!(parse(json!([{"type":"walk","x":50,"y":30}])).is_empty());
            }
        }
    }

    #[test]
    fn independent_walk_is_scoped_and_queued_after_the_allowed_primary() {
        let motion = super::super::pets::Motion {
            id: "wave".into(),
            label: "挥手".into(),
            frames: vec![0],
            frame_ms: 100,
        };
        for primary in ["speak", "bubble", "animate"] {
            for eligible in [true, false] {
                let mut b = Batch::live(
                    &Session::default(),
                    "",
                    &[],
                    std::slice::from_ref(&motion),
                    true,
                    Feedback {
                        walk: eligible,
                        ..Feedback::initial(true)
                    },
                    Stage {
                        position: Some([10, 20]),
                        primary: Some(primary),
                        ..Stage::default()
                    },
                );
                b.ids.push("e".into());
                let input: Value = serde_json::from_str(&b.input).unwrap();
                assert_eq!(input["primary_kind"], primary);
                assert_eq!(input["walk_after"], eligible);
                assert_eq!(input["output"]["walk"], eligible);
                let schema = b.schema();
                assert_eq!(schema["properties"].get("walk_target").is_some(), eligible);
                assert_eq!(
                    schema["required"]
                        .as_array()
                        .unwrap()
                        .contains(&json!("walk_target")),
                    eligible
                );
                let mut group = json!({"kind":primary,"motions":["wave"]});
                if primary != "animate" {
                    group["text"] = json!("欢迎");
                }
                let parse = |target: Value, ids: Value, actions: Value| {
                    b.validate(&json!({"batch_id":b.id,"event_ids":ids,"cancel_pending":[],"actions":actions,"walk_target":target}).to_string())
                };
                let single = parse(Value::Null, json!(["e"]), json!([group])).unwrap();
                assert_eq!(single.len(), 1);
                assert_eq!(single[0].action.kind(), primary);
                let pair = parse(json!([100, 0]), json!(["e"]), json!([group]));
                if eligible {
                    let result = pair.unwrap();
                    assert_eq!(result.len(), 2);
                    assert_eq!(result[0].action.kind(), primary);
                    assert_eq!(result[1].action, Action::Walk { x: 100, y: 0 });
                    assert!(result[1].motions.is_empty());
                    let solo = parse(json!([80, 0]), json!(["e"]), json!([])).unwrap();
                    assert_eq!(solo[0].action.kind(), "walk");
                } else {
                    assert!(pair.is_err());
                }
                assert!(parse(json!([80, 0]), json!([]), json!([])).is_err());
                assert!(parse(json!([80, 0]), json!(["stale"]), json!([group])).is_err());
                for invalid in [
                    json!([101, 0]),
                    json!([90, 150]),
                    json!([-1, 80]),
                    json!([40]),
                    json!([10, 20, 30]),
                ] {
                    assert!(parse(invalid, json!(["e"]), json!([group])).is_err());
                }
            }
        }
    }

    #[test]
    fn only_the_current_pet_vocabulary_is_exposed_and_accepted() {
        use crate::models::pets::Motion;
        let motion = Motion {
            id: "heart".into(),
            label: "比心".into(),
            frames: vec![3, 2, 1],
            frame_ms: 440,
        };
        let mut b = Batch::live(
            &Session::default(),
            "",
            &[],
            &[motion],
            true,
            Feedback::initial(false),
            Stage::default(),
        );
        b.ids.push("event-1".into());
        let input: Value = serde_json::from_str(&b.input).unwrap();
        assert_eq!(
            input["available_actions"],
            json!([{"id":"heart","label":"比心","duration_ms":1320}])
        );
        assert_eq!(
            b.schema()["properties"]["actions"]["items"]["properties"]["motions"]["items"]["enum"],
            json!(["heart"])
        );
        let mut d = json!({"batch_id":b.id,"event_ids":["event-1"],"cancel_pending":[],
            "actions":[{"type":"animate","action":"heart"}]});
        assert_eq!(b.validate(&d.to_string()).unwrap().len(), 1);
        for bad in ["wave", "../image", "<svg>", "HEART", ""] {
            d["actions"][0]["action"] = json!(bad);
            assert!(b.validate(&d.to_string()).is_err());
        }
    }

    #[test]
    fn feedback_permissions_gate_model_schema_and_replies() {
        let motion = super::super::pets::Motion {
            id: "wave".into(),
            label: "挥手".into(),
            frames: vec![0],
            frame_ms: 120,
        };
        for mask in 0..16 {
            let feedback = Feedback {
                speak: mask & 1 != 0,
                bubble: mask & 2 != 0,
                animate: mask & 4 != 0,
                walk: mask & 8 != 0,
            };
            assert_eq!(feedback.any(), mask != 0);
            if !feedback.any() {
                continue;
            }
            for pos in [None, Some([81, 22])] {
                let mut b = Batch::live(
                    &Session::default(),
                    "",
                    &[],
                    std::slice::from_ref(&motion),
                    true,
                    feedback,
                    Stage {
                        position: pos,
                        ..Stage::default()
                    },
                );
                b.ids.push("one".into());
                let input: Value = serde_json::from_str(&b.input).unwrap();
                let can_walk = feedback.walk && pos.is_some();
                assert_eq!(input["output"]["walk"], can_walk);
                assert_eq!(input["output"]["voice"], feedback.speak);
                assert_eq!(
                    input["available_actions"].as_array().unwrap().len(),
                    usize::from(feedback.animate)
                );
                let schema = b.schema();
                let item = &schema["properties"]["actions"]["items"];
                assert!(item.get("anyOf").is_none());
                assert_eq!(item["properties"].get("target").is_some(), can_walk);
                assert_eq!(
                    item["properties"].get("motions").is_some(),
                    feedback.animate
                );
                let forms = item["properties"]["kind"]["enum"].as_array().unwrap();
                let check = |a: Value| {
                    let reply = json!({"batch_id":b.id,"event_ids":["one"],"cancel_pending":[],"actions":[a]});
                    b.validate(&reply.to_string()).is_ok()
                };
                for (enabled, a) in [
                    (feedback.speak, json!({"type":"speak","text":"你好"})),
                    (feedback.bubble, json!({"type":"bubble","text":"你好"})),
                    (feedback.animate, json!({"type":"animate","action":"wave"})),
                    (can_walk, json!({"type":"walk","x":0,"y":100})),
                ] {
                    assert_eq!(forms.iter().any(|s| s == &a["type"]), enabled);
                    assert_eq!(check(a), enabled);
                }
                assert_eq!(
                    check(json!({"type":"speak","text":"hi","motions":["wave"]})),
                    feedback.animate && feedback.speak
                );
                assert_eq!(
                    check(json!({"type":"bubble","text":"hi","motions":["wave"]})),
                    feedback.animate && feedback.bubble
                );
                for a in [
                    json!({"type":"walk","x":10,"y":0,"motions":["wave"]}),
                    json!({"type":"walk","x":101,"y":0}),
                    json!({"type":"walk","x":20,"y":255}),
                    json!({"type":"walk","x":-1,"y":0}),
                    json!({"type":"walk","x":0,"y":0,"speed":42}),
                    json!({"type":"animate","action":"walk"}),
                ] {
                    assert!(!check(a));
                }
            }
        }
    }

    #[test]
    fn all_channels_remain_available_on_a_walkable_canvas() {
        let mut batch = Batch::sample(&Session::default());
        batch.can_walk = true;
        let parse = |group: Value| {
            batch.validate(
                &json!({"batch_id":batch.id,"event_ids":["chat-1"],
            "cancel_pending":[],"actions":[group]})
                .to_string(),
            )
        };
        for (kind, text, motions, target) in [
            ("speak", "欢迎", json!(["wave", "happy"]), json!([])),
            ("bubble", "来啦", json!(["happy"]), json!([])),
            ("animate", "", json!(["wave", "happy"]), json!([])),
            ("walk", "", json!([]), json!([24, 90])),
        ] {
            let reply =
                parse(json!({"kind":kind,"text":text,"motions":motions,"target":target})).unwrap();
            assert_eq!(reply.len(), 1);
            assert_eq!(reply[0].action.kind(), kind);
            let skip = usize::from(kind == "animate");
            assert_eq!(
                reply[0].motions.len() + skip,
                motions.as_array().unwrap().len()
            );
        }
        for bad in [
            json!({"kind":"speak","text":"hi","motions":["missing"],"target":[]}),
            json!({"kind":"walk","text":"hi","motions":[],"target":[10,20]}),
            json!({"kind":"walk","text":"","motions":[],"target":[101,50]}),
            json!({"kind":"walk","text":"","motions":[],"target":[]}),
            json!({"kind":"animate","text":"","motions":[],"target":[]}),
            json!({"kind":"bubble","text":"hi","motions":["wave"],"target":[89,95]}),
            json!({"kind":"bubble","text":"hi","file":"abc"}),
            json!({"kind":"shell","text":"hello"}),
        ] {
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn agent_selects_grouping_and_order_without_implicit_pairing() {
        let batch = Batch::sample(&Session::default());
        let parse = |actions: Value| {
            batch.validate(
                &json!({"batch_id":batch.id,"event_ids":["chat-1"],
            "cancel_pending":[],"actions":actions})
                .to_string(),
            )
        };
        let group =
            parse(json!([{"type":"speak","text":"hi","motions":["wave","happy"]}])).unwrap();
        assert_eq!(group.len(), 1);
        assert_eq!(group[0].motions, ["wave", "happy"]);
        let separate = parse(json!([{"type":"animate","action":"wave","motions":[]},
            {"type":"bubble","text":"hi","motions":[]}]))
        .unwrap();
        assert_eq!(separate.len(), 2);
        assert!(separate.iter().all(|p| p.motions.is_empty()));
        for bad in [
            json!(["other"]),
            json!(["walk"]),
            json!(["wave", "wave", "happy", "idle"]),
            json!([1]),
        ] {
            assert!(parse(json!([{"type":"speak","text":"ok","motions":bad}])).is_err());
        }
        assert!(parse(
            json!([{"type":"animate","action":"wave","motions":["happy"]},
            {"type":"bubble","text":"hello","motions":["happy","wave"]}])
        )
        .is_err());
        assert!(parse(json!([{"type":"animate","action":"wave","motions":["happy"]}])).is_ok());
        assert!(parse(json!([{"type":"bubble","text":"hello","motions":["wave"]}])).is_ok());
    }

    #[test]
    fn decisions_are_bounded_and_tied_to_one_batch() {
        let b = Batch::sample(&Session::default());
        let mut d =
            json!({"batch_id":b.id,"event_ids":["chat-1"],"actions":[],"cancel_pending":[]});
        assert!(b.validate(&d.to_string()).unwrap().is_empty());
        d["actions"] = json!([{"type":"animate","action":"wave"},{"type":"bubble","text":"你好"}]);
        assert_eq!(
            b.validate(&d.to_string())
                .unwrap()
                .iter()
                .map(|p| p.action.kind())
                .collect::<Vec<_>>(),
            ["animate", "bubble"]
        );
        assert!(Batch::sample(&Session::default())
            .validate(&d.to_string())
            .is_err());
        for (k, v) in [
            ("actions", json!([{"type":"shell","text":"test"}])),
            (
                "actions",
                json!([{"type":"speak","text":"x","path":"file"}]),
            ),
            ("actions", json!([{"type":"animate","action":"other"}])),
            ("actions", json!([{"type":"bubble","text":"x".repeat(121)}])),
            ("cancel_pending", json!(["arbitrary"])),
            ("event_ids", json!(["old"])),
            ("event_ids", json!([])),
            ("event_ids", json!(["join-1", "join-1"])),
            ("extra", json!(true)),
        ] {
            let mut bad = d.clone();
            bad[k] = v;
            assert!(b.validate(&bad.to_string()).is_err());
        }
    }
}
