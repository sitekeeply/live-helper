//! A gesture-only join can change the pose immediately. It never acquires
//! the inference or speech permit and never starts a second model request.
use super::{Action, Duration, Feed, Instant, Models, MotionStep, Row, MAX_ROWS};
use crate::models::pets::Motion;
use serde_json::{json, Value};

pub(super) const MERGE_WINDOW: Duration = Duration::from_secs(5);

pub(super) struct Greeting {
    order: u64,
    last_join: usize,
    started: Instant,
    duration: Duration,
    action: String,
}

fn welcome_motion(actions: &[Motion]) -> Option<&Motion> {
    // Do not fall back to an arbitrary gesture such as crying or anger.
    let choices = ["wave", "hello", "greet", "welcome", "hi", "waving"];
    for id in choices {
        if let Some(action) = actions.iter().find(|m| m.id.eq_ignore_ascii_case(id)) {
            return Some(action);
        }
    }
    actions
        .iter()
        .find(|m| {
            m.is_gesture()
                && ["挥手", "挥鳍", "招手", "问好", "打招呼", "欢迎"]
                    .iter()
                    .any(|word| m.label.contains(word))
        })
        .or_else(|| {
            actions
                .iter()
                .find(|m| m.is_gesture() && (m.id == "happy" || m.label == "开心"))
        })
}

// Resolve again at playback so a changed pet or a manual override cannot
// inherit a gesture from the previous avatar.
pub(super) fn paired_motions(s: &super::Runtime) -> Vec<String> {
    if !s
        .assistant
        .active
        .as_ref()
        .is_some_and(|a| a.feedback.animate)
        || s.assistant.manual_walking()
    {
        return Vec::new();
    }
    #[cfg(unix)]
    if s.stream.manual_pose(s.pets.render_version()) {
        return Vec::new();
    }
    let actions = s.pets.actions();
    let Some(first) = welcome_motion(actions) else {
        return Vec::new();
    };
    let mut motions = vec![first.id.clone()];
    if s.preferences.speech_motion() == crate::models::decision::SpeechMotion::Sequence {
        if let Some(second) = actions
            .iter()
            .find(|m| m.id != first.id && m.is_gesture() && (m.id == "happy" || m.label == "开心"))
        {
            motions.push(second.id.clone());
        }
    }
    motions
}

impl Feed {
    pub(in crate::models) fn cancel_greeting(&mut self) {
        self.greeting = None;
    }

    pub(super) fn greeted_in(&self, after: usize, through: usize) -> Option<String> {
        self.greeting
            .as_ref()
            .filter(|g| after < g.last_join && g.last_join <= through)
            .map(|g| g.action.clone())
    }

    pub(super) fn greeting_frame(&self) -> Option<Value> {
        let g = self.greeting.as_ref()?;
        let elapsed = g.started.elapsed();
        (elapsed < g.duration).then(|| {
            json!({
                "id":format!("join-{}", g.order), "action":g.action,"elapsed_ms":elapsed.as_millis()
            })
        })
    }

    fn make_room_for_welcome(&mut self) {
        // Preserve the exact position on the safe route and let an old
        // gesture or walk release the next turn. Speech must finish normally.
        #[cfg(unix)]
        self.park();
        if self
            .cue_row()
            .is_some_and(|r| matches!(r.action, Action::Walk { .. } | Action::Animate { .. }))
        {
            self.displayed = None;
        }
    }

    fn greet(&mut self, order: usize, action: &Motion, pet_id: &str, name: &str) {
        if let Some(last) = &mut self.greeting {
            if order <= last.last_join {
                return;
            }
            if last.started.elapsed() < MERGE_WINDOW.max(last.duration) {
                // A burst shares the original pose. Never restart its clock.
                last.last_join = order;
                return;
            }
        }
        self.make_room_for_welcome();
        self.sequence += 1;
        self.greeting = Some(Greeting {
            order: self.sequence,
            last_join: order,
            started: Instant::now(),
            duration: Duration::from_millis(action.duration()),
            action: action.id.clone(),
        });
        self.rows.push_front(Row {
            order: self.sequence,
            name: name.into(),
            at: chrono::Utc::now().timestamp_millis(),
            pet_id: pet_id.into(),
            manual: false,
            instant_join: true,
            label: Some(action.label.clone()),
            motions: vec![MotionStep {
                id: action.id.clone(),
                duration_ms: action.duration(),
            }],
            cancelled: false,
            action: Action::Animate {
                action: action.id.clone(),
            },
        });
        self.rows.truncate(MAX_ROWS);
    }
}

impl Models {
    #[cfg(all(test, unix))]
    pub(crate) fn viewer_arrived(&self, run_id: &str, order: usize, names: &[&str]) -> bool {
        self.visitors_arrived(run_id, order, names, Vec::new())
    }

    // Called under the collection lock, before waking the normal decision
    // loop. Only accepted joins supply display names, never chat or viewer IDs.
    pub(crate) fn visitors_arrived(
        &self,
        run_id: &str,
        order: usize,
        names: &[&str],
        visitors: Vec<i64>,
    ) -> bool {
        let Ok(mut guard) = self.inner.lock() else {
            return false;
        };
        let s = &mut *guard;
        let Some(active) = s.assistant.active.as_ref() else {
            return false;
        };
        if active.run_id != run_id
            || order <= active.after
            || !active.obs
            || !s.preferences.instant_join()
            || !s.pets.stream_enabled()
            || !s.assistant.output.online()
        {
            return false;
        }
        let animate = active.feedback.animate;
        let spoken = super::obs::welcome::reserve(s, order, names, visitors);
        if !animate || s.assistant.manual_walking() {
            return spoken;
        }
        #[cfg(unix)]
        if s.stream.manual_pose(s.pets.render_version()) {
            return spoken;
        }
        if spoken {
            // A burst shares one spoken cue. Release any automatic walk now,
            // but do not show or log its wave during TTS or a playback wait.
            if s.assistant.welcome.waiting() {
                s.assistant.make_room_for_welcome();
            }
            return true;
        }
        if let Some(motion) = welcome_motion(s.pets.actions()) {
            s.assistant
                .greet(order, motion, s.pets.selected(), s.preferences.name());
        }
        spoken
    }

    pub(crate) fn voice_changed(&self, voice_id: &str) {
        if let Ok(mut s) = self.inner.lock() {
            if s.assistant
                .active
                .as_ref()
                .and_then(|a| a.voice_id.as_deref())
                == Some(voice_id)
            {
                s.assistant.welcome.reset();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_wave_has_priority_and_cooldown_never_extends() {
        let motion = |id: &str, label: &str| Motion {
            id: id.into(),
            label: label.into(),
            frames: vec![0],
            frame_ms: 150,
        };
        let actions = [
            motion("walk", "开心"),
            motion("sad", "伤心"),
            motion("fin", "挥鳍"),
            motion("wave", "招手"),
        ];
        assert!(welcome_motion(&actions[..2]).is_none());
        assert_eq!(welcome_motion(&actions[..3]).unwrap().id, "fin");
        let wave = welcome_motion(&actions).unwrap();
        assert_eq!(wave.id, "wave");
        let mut feed = Feed::default();
        feed.greet(1, wave, "sample", "模拟");
        let start = feed.greeting.as_ref().unwrap().started;
        feed.greet(2, wave, "sample", "模拟");
        assert_eq!(feed.greeting.as_ref().unwrap().started, start);
        assert_eq!(feed.rows.len(), 1);
        feed.greeting.as_mut().unwrap().started -= MERGE_WINDOW;
        assert!(feed.greeting_frame().is_none());
        feed.greet(2, wave, "sample", "模拟");
        assert_eq!(feed.rows.len(), 1);
        feed.greet(3, wave, "sample", "模拟");
        assert_eq!(feed.rows.len(), 2);
        assert!(feed.greeting_frame().is_some());
        feed.pet_changed();
        assert!(feed.greeting_frame().is_none());
    }
}
