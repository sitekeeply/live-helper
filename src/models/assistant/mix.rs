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

// Every view has its own send clock. The set is frozen when speech is
// claimed, so a late or restarted encoder cannot replay a line.
struct Cursor {
    id: String,
    delivery: Option<super::srt::Delivery>,
    // Both offsets count PCM bytes in this clip. Until the first audible
    // write is confirmed the view must not publish a pose or caption.
    first: Option<usize>,
    written: usize,
}

pub(in crate::models::assistant::obs) struct Speech {
    audio: Arc<Audio>,
    pending: Vec<Cursor>,
    completed: bool,
}

impl Speech {
    pub(in crate::models::assistant::obs) fn position(
        &self,
        job: Option<&str>,
    ) -> Option<Duration> {
        let end = match self.audio.pcm.get() {
            Some(Some(pcm)) => (pcm.len() / 2).saturating_sub(super::VOICE_TAIL + 1),
            _ => usize::MAX,
        };
        let position = self
            .pending
            .iter()
            .filter(|cursor| job.is_none_or(|wanted| wanted == cursor.id))
            .filter_map(|cursor| {
                // Hold the last pose during the release pad.
                Some(
                    (cursor.written / 2)
                        .min(end)
                        .saturating_sub(cursor.first? / 2),
                )
            })
            .max()?;
        Some(Duration::from_millis(
            position as u64 * 1000 / super::SAMPLE_RATE as u64,
        ))
    }

    pub(super) fn contains(&self, job: &str) -> bool {
        self.pending.iter().any(|p| p.id == job)
    }

    // Called only after the audio write succeeds, never while preparing a frame.
    pub(super) fn advance(&mut self, job: &str, offset: usize, first: u64) -> bool {
        let Some(cursor) = self.pending.iter_mut().find(|c| c.id == job) else {
            return false;
        };
        cursor.written = offset;
        if cursor.first.is_none() && cursor.delivery.as_ref().is_none_or(|tx| tx.covers(first)) {
            cursor.first = Some(offset);
            return true;
        }
        false
    }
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
                    .map(|j| Cursor {
                        id: j.id.clone(),
                        delivery: j.srt.as_ref().and_then(|input| input.delivery()),
                        first: None,
                        written: 0,
                    })
                    .collect(),
                completed: false,
            });
        }
        let speech = output.clip.as_ref()?.shared.as_ref()?;
        speech.contains(id).then(|| speech.audio.clone())
    }
}

pub(super) fn release(output: &mut Output, id: &str, ended: bool) {
    let Some(speech) = output.clip.as_mut().and_then(|c| c.shared.as_mut()) else {
        return;
    };
    let Some(index) = speech.pending.iter().position(|cursor| cursor.id == id) else {
        return;
    };
    let cursor = speech.pending.swap_remove(index);
    speech.completed |= ended && cursor.first.is_some();
    if speech.pending.is_empty() {
        let event = if speech.completed {
            Receipt::Ended
        } else {
            Receipt::Failed
        };
        output.report(MIX, &output.frame.clone(), event);
    }
}
