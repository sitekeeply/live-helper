//! Paths are local to each canvas. Idle motion never invokes a model,
//! produces a chat row, or blocks a higher-priority interaction.
#[cfg(unix)]
use super::Duration;
use super::{Canvas, Feed, Instant, View};
use crate::models::pets::captions::{self, Caption, Route};
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Assistant,
    Manual,
    #[cfg(unix)]
    Free,
}

pub(super) struct Walk {
    pub(super) from: [u32; 2],
    pub(super) to: [u32; 2],
    pub(super) start: Instant,
    pub(super) duration_ms: u64,
    source: Source,
    route: Route,
}

impl Walk {
    pub(super) fn new(
        canvas: Canvas,
        from: [u32; 2],
        x: u8,
        y: u8,
        lines: &[Caption],
    ) -> Option<Self> {
        // Reporting a position rounds to whole percentages. An echoed
        // position should never introduce a one-off rounding displacement.
        if canvas.relative(from) == Some([x, y]) {
            return None;
        }
        let to = canvas.walk_target(x, y)?;
        Self::between(canvas, from, to, Source::Assistant, lines)
    }

    fn between(
        canvas: Canvas,
        from: [u32; 2],
        to: [u32; 2],
        source: Source,
        lines: &[Caption],
    ) -> Option<Self> {
        let route = captions::route(canvas, lines, from, to)?;
        Some(Self {
            from,
            to: *route.points.last()?,
            duration_ms: route.duration_ms,
            route,
            source,
            start: Instant::now(),
        })
    }

    // Pick a visible stride, including in a one-axis or very small enclosure.
    // Bound both work and speed, even for a tiny pet on a large canvas.
    #[cfg(unix)]
    fn wander(canvas: Canvas, from: [u32; 2], source: Source, lines: &[Caption]) -> Option<Self> {
        let low = canvas.walk_target(0, 0)?;
        let high = canvas.walk_target(100, 100)?;
        let size = canvas.size;
        let random = uuid::Uuid::new_v4().into_bytes();
        let mut best = None;
        let mut stride = 0;
        for xy in random.as_chunks::<2>().0 {
            let target = std::array::from_fn(|i| {
                let lo = low[i].max(from[i].saturating_sub(size * 3));
                let hi = high[i].min(from[i] + size * 3);
                lo + ((hi - lo) * u32::from(xy[i]) + 127) / 255
            });
            if let Some(w) = Self::between(canvas, from, target, source, lines) {
                let distance = w.to[0].abs_diff(from[0]).max(w.to[1].abs_diff(from[1]));
                if distance >= size {
                    return Some(w);
                }
                if distance > stride {
                    stride = distance;
                    best = Some(w);
                }
            }
        }
        best.or_else(|| {
            [low, high, [low[0], high[1]], [high[0], low[1]]]
                .into_iter()
                .find_map(|to| Self::between(canvas, from, to, source, lines))
        })
    }

    fn elapsed(&self) -> u64 {
        self.start
            .elapsed()
            .as_millis()
            .min(u128::from(self.duration_ms)) as u64
    }
    pub(super) fn moving(&self) -> bool {
        self.elapsed() < self.duration_ms
    }
    pub(super) fn manual_in_progress(&self) -> bool {
        self.source == Source::Manual && self.moving()
    }
    // Exact source-pixel position for the stream, a change of destination
    // mid-stride, or a pause to talk. The editor uses the same easing curve.
    fn at(&self, ms: u64) -> ([u32; 2], bool) {
        if ms >= self.duration_ms {
            return (self.to, false);
        }
        let t = ms as f64 / self.duration_ms as f64;
        let k = 0.14;
        let progress = if t < k {
            t * t / (2. * k)
        } else if t > 1. - k {
            1. - k - (1. - t).powi(2) / (2. * k)
        } else {
            t - k / 2.
        } / (1. - k);
        self.route.sample(progress)
    }
    pub(super) fn position(&self) -> [u32; 2] {
        self.at(self.elapsed()).0
    }
    pub(super) fn snapshot(&self) -> Value {
        let ms = self.elapsed();
        let (position, left) = self.at(ms);
        json!({"from":self.from,"to":self.to,"position":position,"left":left,"elapsed_ms":ms,
            "duration_ms":self.duration_ms,"manual":self.source==Source::Manual})
    }
}

#[derive(Default)]
pub(super) struct Movement {
    pub(super) walk: Option<Walk>,
    #[cfg(unix)]
    pub(super) next_roam: Option<Instant>,
}

impl Movement {
    pub(super) fn position(&self, canvas: Canvas) -> [u32; 2] {
        self.walk
            .as_ref()
            .map_or([canvas.x, canvas.y], Walk::position)
    }
}

impl Feed {
    pub(in crate::models) fn reroute(&mut self, view: View, canvas: Canvas, lines: &[Caption]) {
        let movement = &mut self.movement[view];
        #[cfg(unix)]
        {
            movement.next_roam = None;
        }
        let Some(w) = movement.walk.as_ref() else {
            return;
        };
        let at = w.position();
        if !captions::safe(canvas, lines, at) {
            self.reset_view(view);
        } else if at != w.to {
            if let Some(next) = Walk::between(canvas, at, w.to, w.source, lines) {
                movement.walk = Some(next);
            } else {
                let w = movement.walk.as_mut().unwrap();
                w.from = at;
                w.to = at;
                w.duration_ms = 0;
            }
        }
    }
}
#[cfg(unix)]
impl Movement {
    pub(super) fn park(&mut self) {
        if let Some(w) = &mut self.walk {
            w.to = w.position();
            w.from = w.to;
            w.duration_ms = 0;
        }
    }

    pub(super) fn manual_motion(
        &mut self,
        canvas: Canvas,
        action: &str,
        lines: &[Caption],
    ) -> Option<Duration> {
        self.next_roam = None;
        if action == "walk" {
            let path = Walk::wander(canvas, self.position(canvas), Source::Manual, lines)?;
            let duration = Duration::from_millis(path.duration_ms);
            self.walk = Some(path);
            return Some(duration);
        }
        if self
            .walk
            .as_ref()
            .is_some_and(|w| w.source != Source::Assistant && w.moving())
        {
            self.park();
        }
        None
    }
}
#[cfg(unix)]
impl Feed {
    pub(super) fn park(&mut self) {
        for view in View::ALL {
            self.movement[view].park();
        }
    }

    pub(super) fn stream_walk(
        &mut self,
        view: View,
        canvas: Canvas,
        manual_pose: bool,
        lines: &[Caption],
    ) -> Value {
        let permitted = self
            .active
            .as_ref()
            .is_none_or(|a| a.obs && a.feedback.walk);
        // The active agent owns all decisions. Automatic roaming is for
        // an unattended media source only, never a fallback for silence.
        let idle = canvas.free_walk
            && self.active.is_none()
            && !manual_pose
            && self.displayed.is_none()
            && self.queued == 0
            && !self.output.preparing()
            && !self.output.manual_busy();
        let movement = &mut self.movement[view];
        if !idle {
            if movement
                .walk
                .as_ref()
                .is_some_and(|w| w.source == Source::Free && w.moving())
            {
                movement.park();
            }
        } else if movement.walk.as_ref().is_none_or(|w| !w.moving()) {
            let now = Instant::now();
            let due = movement
                .next_roam
                .get_or_insert_with(|| now + Duration::from_secs(2));
            if now >= *due {
                if let Some(route) =
                    Walk::wander(canvas, movement.position(canvas), Source::Free, lines)
                {
                    movement.walk = Some(route);
                }
                let stride = movement.walk.as_ref().map_or(0, |w| w.duration_ms);
                let rest = 5 + u64::from(uuid::Uuid::new_v4().as_bytes()[0] % 6);
                movement.next_roam =
                    Some(now + Duration::from_millis(stride) + Duration::from_secs(rest));
            }
        }
        movement
            .walk
            .as_ref()
            .filter(|w| permitted || w.source == Source::Manual)
            .map(Walk::snapshot)
            .unwrap_or(Value::Null)
    }
}

#[cfg(all(unix, test))]
mod tests {
    use super::*;
    use crate::models::pets::WalkArea;

    #[test]
    fn echoed_percentages_do_not_move_or_publish_a_spurious_step() {
        let c = Canvas {
            x: 1490,
            y: 856,
            size: 176,
            walk_area: Some(WalkArea {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            }),
            ..Default::default()
        };
        let home = [c.x, c.y];
        assert_eq!(c.relative(home), Some([85, 95]));
        assert_ne!(c.walk_target(85, 95), Some(home));
        assert!(Walk::new(c, home, 85, 95, &[]).is_none());
        assert!(Walk::new(c, home, 43, 95, &[]).is_some());
    }

    #[test]
    fn idle_and_manual_walk_are_bounded_and_yield_to_feedback() {
        let mut feed = Feed::default();
        let mut canvas = Canvas {
            x: 60,
            y: 100,
            size: 140,
            width: 640,
            height: 480,
            walk_area: Some(WalkArea {
                x: 60,
                y: 100,
                width: 500,
                height: 140,
            }),
            ..Default::default()
        };
        assert!(feed
            .stream_walk(View::Landscape, canvas, false, &[])
            .is_null());
        assert!(feed.movement[View::Landscape].next_roam.is_none());
        canvas.free_walk = true;
        assert!(feed
            .stream_walk(View::Landscape, canvas, false, &[])
            .is_null());
        feed.movement[View::Landscape].next_roam = Some(Instant::now());
        assert!(feed
            .stream_walk(View::Landscape, canvas, true, &[])
            .is_null());
        let path = feed.stream_walk(View::Landscape, canvas, false, &[]);
        assert_eq!(path["from"], json!([60, 100]));
        assert_ne!(path["from"], path["to"]);
        assert!(path["to"][0].as_u64().unwrap() <= 420);
        assert_eq!(path["to"][1], 100);
        let w = feed.movement[View::Landscape].walk.as_mut().unwrap();
        w.start -= Duration::from_millis(w.duration_ms / 2);
        feed.displayed = Some(Instant::now());
        let parked = feed.stream_walk(View::Landscape, canvas, false, &[]);
        assert_eq!(parked["duration_ms"], 0);
        assert_ne!(parked["position"], path["to"]);
        feed.displayed = None;
        let duration = feed.movement[View::Landscape]
            .manual_motion(canvas, "walk", &[])
            .unwrap();
        let next = feed.stream_walk(View::Landscape, canvas, false, &[]);
        assert_eq!(next["from"], parked["position"]);
        assert_eq!(next["manual"], true);
        assert!(duration >= Duration::from_millis(600));
        assert!(feed.movement[View::Landscape]
            .manual_motion(canvas, "wave", &[])
            .is_none());
        assert!(!feed.movement[View::Landscape]
            .walk
            .as_ref()
            .unwrap()
            .moving());
        assert!(feed.rows.is_empty());
        feed.stream_changed();
        assert!(
            feed.movement[View::Landscape].walk.is_none()
                && feed.movement[View::Landscape].next_roam.is_none()
        );
    }

    #[tokio::test]
    async fn one_walk_decision_follows_each_layout_and_its_own_obstacles() -> anyhow::Result<()> {
        use crate::models::{
            assistant::{obs::tests::fixture, Action},
            pets,
        };
        use axum::{extract::State, Json};
        let (app, _temp) = fixture()?;
        let revision = || app.models.inner.lock().unwrap().pets.revision().to_owned();
        for (view, width, height, x, y, size, obstacle) in [
            ("landscape", 640, 360, 0, 148, 64, [174, 115, 230, 70]),
            ("portrait", 360, 640, 0, 296, 48, [96, 280, 115, 94]),
        ] {
            let [left, top, w, h] = obstacle;
            let layout = serde_json::from_value(json!({
                "revision":revision(),"view":view,
                "canvas":{"width":width, "height":height, "x":x, "y":y, "size":size, "color":"green",
                    "walk_area":{"x":0,"y":0,"width":width,"height":height}},
                "captions":[{"text":"模拟障碍","rect":{"x":left,"y":top,"width":w,"height":h},
                    "enabled":true,"font_size":22,"color":"#ffffff","background":"dark","effect":"still","seconds":2}]
            }))?;
            let _ = pets::arrange(State(app.clone()), Json(layout))
                .await
                .map_err(|_| anyhow::anyhow!("layout rejected"))?;
            let cmd =
                serde_json::from_value(json!({"revision":revision(),"view":view,"enabled":true}))?;
            let _ = pets::stream(State(app.clone()), Json(cmd))
                .await
                .map_err(|_| anyhow::anyhow!("power rejected"))?;
        }
        {
            let mut guard = app.models.inner.lock().unwrap();
            let s = &mut *guard;
            let duration = s
                .assistant
                .publish(Action::Walk { x: 100, y: 50 }, &s.pets, 0);
            assert_eq!(s.assistant.rows.len(), 1);
            let mut longest = 0;
            for view in View::ALL {
                let w = s.assistant.movement[view].walk.as_ref().unwrap();
                let c = s.pets.canvas_for(view);
                assert_eq!(w.from, [c.x, c.y]);
                assert_eq!(w.to, [c.width - c.size, c.y]);
                assert!(w.route.points.len() >= 4);
                for ms in 0..=w.duration_ms {
                    assert!(captions::safe(c, s.pets.captions_for(view), w.at(ms).0));
                }
                longest = longest.max(w.duration_ms);
            }
            assert_eq!(duration, Duration::from_millis(longest));
        }
        let cmd = serde_json::from_value(json!({"revision":revision(),"enabled":false}))?;
        let _ = pets::stream(State(app.clone()), Json(cmd))
            .await
            .map_err(|_| anyhow::anyhow!("landscape not disabled"))?;
        let guard = app.models.inner.lock().unwrap();
        assert_eq!(guard.pets.stage_view(), View::Portrait);
        assert!(guard.assistant.movement[View::Landscape].walk.is_none());
        assert!(guard.assistant.movement[View::Portrait].walk.is_some());
        assert!(guard.assistant.displayed.is_some());
        Ok(())
    }

    #[test]
    fn reroute_live_pet_and_all_motion_sources_around_fixed_text() {
        let c = Canvas {
            width: 640,
            height: 360,
            size: 64,
            x: 0,
            y: 140,
            free_walk: true,
            walk_area: Some(WalkArea {
                x: 0,
                y: 0,
                width: 640,
                height: 360,
            }),
            ..Canvas::default()
        };
        let lines:Vec<Caption>=serde_json::from_value(json!([{
            "text":"模拟字幕","rect":{"x":174,"y":115,"width":230,"height":70},
            "enabled":true,"font_size":32,"color":"#ffffff","background":"dark","effect":"scroll","seconds":2
        }])).unwrap();
        let start = [c.x, c.y];
        let check = |w: &Walk| {
            for i in 0..=w.duration_ms {
                assert!(captions::safe(c, &lines, w.at(i).0));
            }
        };
        let mut feed = Feed::default();
        feed.movement[View::Landscape].walk = Walk::new(c, start, 100, 50, &[]);
        feed.reroute(View::Landscape, c, &lines);
        let detour = feed.movement[View::Landscape].walk.as_ref().unwrap();
        assert!(detour.route.points.len() >= 4);
        check(detour);
        check(&Walk::new(c, start, 100, 50, &lines).unwrap());
        for kind in [Source::Free, Source::Manual] {
            for _ in 0..10 {
                check(&Walk::wander(c, start, kind, &lines).unwrap());
            }
        }
        // A newly enabled frame over a parked pet returns it to safe home.
        let mut parked = Walk::new(c, start, 45, 50, &[]).unwrap();
        parked.start -= Duration::from_millis(parked.duration_ms);
        feed.movement[View::Landscape].walk = Some(parked);
        feed.reroute(View::Landscape, c, &lines);
        assert!(feed.movement[View::Landscape].walk.is_none());
        assert_eq!(feed.movement[View::Landscape].position(c), start);
    }
}
