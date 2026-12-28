//! A shared pet can appear on two independently configured canvases.
//! Keep the original flat landscape fields readable on upgrade.
use super::{bad, Canvas, Caption, Library, Store, WalkArea, R};
use serde::{Deserialize, Serialize};
use std::ops::{Index, IndexMut};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(in crate::models) enum View {
    #[default]
    Landscape,
    Portrait,
}

impl View {
    pub(in crate::models) const ALL: [Self; 2] = [Self::Landscape, Self::Portrait];

    #[cfg(unix)]
    pub(in crate::models) fn name(self) -> &'static str {
        match self {
            Self::Landscape => "landscape",
            Self::Portrait => "portrait",
        }
    }
}

#[derive(Default)]
pub(in crate::models) struct Views<T>([T; 2]);

impl<T> Index<View> for Views<T> {
    type Output = T;
    fn index(&self, view: View) -> &T {
        &self.0[view as usize]
    }
}
impl<T> IndexMut<View> for Views<T> {
    fn index_mut(&mut self, view: View) -> &mut T {
        &mut self.0[view as usize]
    }
}

pub(super) fn landscape_id() -> String {
    "landscape".into()
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Portrait {
    pub(super) stream_enabled: bool,
    pub(super) stream_id: String,
    pub(super) canvas: Canvas,
    pub(super) captions: Vec<Caption>,
}

impl Default for Portrait {
    fn default() -> Self {
        Self {
            stream_enabled: false,
            stream_id: "portrait".into(),
            canvas: Canvas {
                width: 1080,
                height: 1920,
                x: 744,
                y: 1584,
                walk_area: Some(WalkArea {
                    x: 0,
                    y: 0,
                    width: 1080,
                    height: 1920,
                }),
                ..Canvas::default()
            },
            captions: Vec::new(),
        }
    }
}

impl Store {
    pub(super) fn validate_outputs(&self) -> R<()> {
        for name in [&self.stream_id, &self.portrait.stream_id] {
            if !(1..=32).contains(&name.len())
                || !name.as_bytes()[0].is_ascii_lowercase()
                || !name.bytes().all(|c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_')
                })
            {
                return Err(bad(
                    "流名称须以小写字母开头，限 1 到 32 位小写字母、数字、连字符或下划线",
                ));
            }
        }
        if self.stream_id == self.portrait.stream_id {
            return Err(bad("两路流名称不能相同"));
        }
        self.portrait.canvas.validate()?;
        super::captions::validate(self.portrait.canvas, &self.portrait.captions)
    }

    pub(super) fn lines(&self, view: View) -> &[Caption] {
        match view {
            View::Landscape => &self.captions,
            View::Portrait => &self.portrait.captions,
        }
    }
}

impl Library {
    pub(in crate::models) fn canvas_for(&self, view: View) -> Canvas {
        match view {
            View::Landscape => self.canvas().unwrap_or_default(),
            View::Portrait => self.saved.portrait.canvas,
        }
    }
    pub(in crate::models) fn enabled(&self, view: View) -> bool {
        match view {
            View::Landscape => self.saved.stream_enabled,
            View::Portrait => self.saved.portrait.stream_enabled,
        }
    }
    #[cfg(unix)]
    pub(in crate::models) fn stream_id(&self, view: View) -> &str {
        match view {
            View::Landscape => &self.saved.stream_id,
            View::Portrait => &self.saved.portrait.stream_id,
        }
    }
    #[cfg(unix)]
    pub(in crate::models) fn view_for(&self, id: &str) -> Option<View> {
        if id.is_empty() {
            // Old OBS sources have no stream ID. Never redirect them to portrait.
            return Some(View::Landscape);
        }
        View::ALL
            .into_iter()
            .find(|&view| self.stream_id(view) == id)
    }

    pub(in crate::models) fn captions_for(&self, view: View) -> &[Caption] {
        self.saved.lines(view)
    }

    // A single decision gets one relative target. Prefer the active landscape
    // stage, but still allow walking if only portrait has a usable area.
    pub(in crate::models) fn stage_view(&self) -> View {
        if self.enabled(View::Portrait)
            && (!self.enabled(View::Landscape)
                || self.canvas_for(View::Landscape).walk_area.is_none())
        {
            View::Portrait
        } else {
            View::Landscape
        }
    }
}
