//! One speech offer, decoder and receipt for both output clocks.
use super::{Hub, Output, Receipt, MIX};
use axum::body::Bytes;
use std::{sync::Arc, time::Duration};
use tokio::{sync::OnceCell, time::timeout};

pub(super) struct Audio {
    wav: Bytes,
    pcm: OnceCell<Option<Bytes>>,
}

impl Audio {
    pub(super) async fn samples(&self) -> Option<Bytes> {
        self.pcm
            .get_or_init(|| async {
                timeout(Duration::from_secs(3), super::decode(self.wav.clone()))
                    .await
                    .ok()?
                    .ok()
            })
            .await
            .clone()
    }
}

// The set is frozen when speech starts. A restarted or newly enabled
// encoder can display the current pose but must not replay this line.
pub(in crate::models::assistant::obs) struct Speech {
    audio: Arc<Audio>,
    pending: Vec<String>,
    completed: bool,
}

impl Hub {
    pub(super) fn speech(&self, output: &mut Output, id: &str, key: &str) -> Option<Arc<Audio>> {
        if !self.jobs().any(|j| j.id == id && j.ready) || output.frame != key {
            return None;
        }
        if let Some(wav) = output.take(MIX, key) {
            output.clip.as_mut()?.shared = Some(Speech {
                audio: Arc::new(Audio {
                    wav,
                    pcm: OnceCell::new(),
                }),
                pending: self
                    .jobs()
                    .filter(|j| j.ready)
                    .map(|j| j.id.clone())
                    .collect(),
                completed: false,
            });
        }
        let speech = output.clip.as_ref()?.shared.as_ref()?;
        speech
            .pending
            .iter()
            .any(|p| p == id)
            .then(|| speech.audio.clone())
    }
}

pub(super) fn release(output: &mut Output, id: &str, ended: bool) {
    let Some(speech) = output.clip.as_mut().and_then(|c| c.shared.as_mut()) else {
        return;
    };
    let Some(index) = speech.pending.iter().position(|who| who == id) else {
        return;
    };
    speech.pending.swap_remove(index);
    speech.completed |= ended;
    if speech.pending.is_empty() {
        let event = if speech.completed {
            Receipt::Ended
        } else {
            Receipt::Failed
        };
        output.report(MIX, &output.frame.clone(), event);
    }
}
