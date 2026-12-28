//! Fixed text has a bounded frame. The editor and renderer clip every effect
//! to that frame, so routing never has to guess glyph widths or animation phases.
use super::{bad, Canvas, Json, Value, WalkArea, R};
use serde::{Deserialize, Serialize};

const LIMIT: usize = 12;
const GAP: i32 = 4;
pub(crate) type Point = [u32; 2];

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Effect {
    Still,
    Scroll,
    Fade,
    Typing,
    Float,
    Pulse,
    Shine,
    Flow,
    Glitch,
    Sparkle,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Background {
    None,
    Dark,
    Light,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Alignment {
    Left,
    #[default]
    Center,
    Right,
}
impl Alignment {
    fn is_center(&self) -> bool {
        *self == Self::Center
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Fill {
    Solid,
    Gradient,
    Hollow,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Direction {
    Horizontal,
    Vertical,
    Diagonal,
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Shade {
    None,
    Shadow,
    Glow,
    Depth,
    Split,
}

// Store only bounded values, never CSS or preset names. Width is a percentage
// of the fitted font size so the border scales with the caption.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LetterStyle {
    fill: Fill,
    end_color: String,
    direction: Direction,
    stroke: String,
    width: u8,
    shade: Shade,
}

fn valid_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Caption {
    // Older layouts centered every line. Retain their on-disk representation.
    #[serde(default, skip_serializing_if = "Alignment::is_center")]
    align: Alignment,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    vertical: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    style: Option<LetterStyle>,
    text: String,
    enabled: bool,
    rect: WalkArea,
    font_size: u32,
    color: String,
    background: Background,
    effect: Effect,
    seconds: u32,
}
pub(super) fn zones(lines: &[Caption]) -> impl Iterator<Item = WalkArea> + '_ {
    lines
        .iter()
        .filter(|line| line.enabled)
        .map(|line| line.rect)
}
pub(super) fn validate(c: Canvas, lines: &[Caption]) -> R<()> {
    if lines.len() > LIMIT {
        return Err(bad("最多设置 12 条固定字幕"));
    }
    for line in lines {
        let r = line.rect;
        if line.text.trim().is_empty()
            || line.text.chars().count() > 120
            || line.text.chars().any(|ch| {
                ch.is_control() || matches!(ch, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
        {
            return Err(bad("字幕内容须为 1 至 120 字的单行文字"));
        }
        if !((48..=c.width).contains(&r.width) && (24..=c.height).contains(&r.height))
            || r.x > c.width - r.width
            || r.y > c.height - r.height
        {
            return Err(bad("字幕框须在画布内，最小为 48 × 24 像素"));
        }
        if !(12..=200).contains(&line.font_size)
            || !(1..=30).contains(&line.seconds)
            || !valid_color(&line.color)
        {
            return Err(bad("请检查字幕字号、颜色和动效时长"));
        }
        if let Some(style) = &line.style {
            if !valid_color(&style.end_color)
                || !valid_color(&style.stroke)
                || style.width > 16
                || (style.fill == Fill::Hollow && style.width == 0)
            {
                return Err(bad("请检查渐变色、描边颜色和粗细，镂空文字须保留描边"));
            }
        }
        if line.enabled && Block::new(c.size, r).contains([c.x, c.y]) {
            return Err(bad("字幕框与宠物起点至少相隔 4 像素，请移动字幕或宠物"));
        }
    }
    Ok(())
}

// Grow the obstacles by the full pet square so only its top-left corner
// needs routing. Borders are usable (the reserved gap is already included).
struct Block {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
impl Block {
    fn new(size: u32, r: WalkArea) -> Self {
        Self {
            left: r.x as i32 - size as i32 - GAP,
            top: r.y as i32 - size as i32 - GAP,
            right: (r.x + r.width) as i32 + GAP,
            bottom: (r.y + r.height) as i32 + GAP,
        }
    }
    fn contains(&self, p: Point) -> bool {
        let [x, y] = p.map(|v| v as i32);
        self.left < x && x < self.right && self.top < y && y < self.bottom
    }
    fn cuts(&self, a: Point, b: Point) -> bool {
        // Separating axes of a segment and rectangle. Integer cross
        // products disambiguate tangents and single-pixel corridors.
        let [x, y] = a.map(|v| v as i32);
        let [u, v] = b.map(|v| v as i32);
        if x.max(u) <= self.left
            || x.min(u) >= self.right
            || y.max(v) <= self.top
            || y.min(v) >= self.bottom
        {
            return false;
        }
        let cross = |i, j| (u - x) * (j - y) - (v - y) * (i - x);
        let corners = [
            cross(self.left, self.top),
            cross(self.left, self.bottom),
            cross(self.right, self.top),
            cross(self.right, self.bottom),
        ];
        corners.iter().any(|&v| v > 0) && corners.iter().any(|&v| v < 0)
    }
}
fn distance(a: Point, b: Point) -> f64 {
    f64::from(a[0].abs_diff(b[0])).hypot(f64::from(a[1].abs_diff(b[1])))
}
#[derive(Serialize)]
pub(crate) struct Route {
    pub(crate) points: Vec<Point>,
    pub(crate) duration_ms: u64,
    #[serde(skip)]
    length: f64,
}
impl Route {
    fn new(points: Vec<Point>, size: u32) -> Self {
        let length = points.windows(2).map(|w| distance(w[0], w[1])).sum::<f64>();
        Self {
            points,
            duration_ms: (length * 950. / f64::from(size)).round().clamp(600., 8000.) as u64,
            length,
        }
    }
    pub(crate) fn sample(&self, progress: f64) -> (Point, bool) {
        let mut remaining = progress * self.length;
        for w in self.points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = distance(a, b);
            if remaining <= len {
                let point = std::array::from_fn(|i| {
                    let start = f64::from(a[i]);
                    (start + (f64::from(b[i]) - start) * remaining / len).round() as u32
                });
                return (point, b[0] < a[0]);
            }
            remaining -= len;
        }
        let n = self.points.len();
        (
            self.points[n - 1],
            self.points[n - 1][0] < self.points[n - 2][0],
        )
    }
}

pub(in crate::models) fn safe(c: Canvas, lines: &[Caption], at: Point) -> bool {
    !zones(lines).any(|r| Block::new(c.size, r).contains(at))
}

// Visibility graph on the outer corners of expanded rectangles. Direct
// paths stay fast. A disconnected destination is never teleported to.
pub(in crate::models) fn route(
    c: Canvas,
    lines: &[Caption],
    from: Point,
    to: Point,
) -> Option<Route> {
    if from == to {
        return None;
    }
    let lo = c.walk_target(0, 0)?;
    let hi = c.walk_target(100, 100)?;
    if (0..2).any(|i| from[i] < lo[i] || from[i] > hi[i] || to[i] < lo[i] || to[i] > hi[i]) {
        return None;
    }
    let blocks: Vec<_> = zones(lines).map(|r| Block::new(c.size, r)).collect();
    let free = |p| !blocks.iter().any(|r| r.contains(p));
    let clear = |a, b| !blocks.iter().any(|r| r.cuts(a, b));
    if !free(from) {
        return None;
    }
    let direct = free(to);
    if direct && clear(from, to) {
        return Some(Route::new(vec![from, to], c.size));
    }

    let mut nodes = vec![from];
    if direct {
        nodes.push(to);
    }
    let mut candidate = |x: i32, y: i32| {
        let p = [
            x.clamp(lo[0] as i32, hi[0] as i32) as u32,
            y.clamp(lo[1] as i32, hi[1] as i32) as u32,
        ];
        if free(p) && !nodes.contains(&p) {
            nodes.push(p);
        }
    };
    for r in &blocks {
        for x in [r.left, r.right] {
            for y in [r.top, r.bottom] {
                candidate(x, y);
            }
            if !direct {
                candidate(x, to[1] as i32);
            }
        }
        if !direct {
            for y in [r.top, r.bottom] {
                candidate(to[0] as i32, y);
            }
        }
    }
    let n = nodes.len();
    let mut cost = vec![f64::INFINITY; n];
    let mut prev = vec![0; n];
    let mut seen = vec![false; n];
    cost[0] = 0.;
    while let Some(a) = (0..n)
        .filter(|&i| !seen[i] && cost[i].is_finite())
        .min_by(|&i, &j| cost[i].total_cmp(&cost[j]))
    {
        if direct && a == 1 {
            break;
        }
        seen[a] = true;
        for b in 1..n {
            if seen[b] {
                continue;
            }
            let next = cost[a] + distance(nodes[a], nodes[b]);
            if next < cost[b] && clear(nodes[a], nodes[b]) {
                cost[b] = next;
                prev[b] = a;
            }
        }
    }
    let mut i = if direct {
        if !cost[1].is_finite() {
            return None;
        }
        1
    } else {
        // A target inside a caption snaps to its nearest reachable edge.
        (0..n).filter(|&i| cost[i].is_finite()).min_by(|&i, &j| {
            distance(nodes[i], to)
                .total_cmp(&distance(nodes[j], to))
                .then_with(|| cost[i].total_cmp(&cost[j]))
        })?
    };
    if i == 0 {
        return None;
    }
    let mut points = vec![nodes[i]];
    while i != 0 {
        i = prev[i];
        points.push(nodes[i]);
    }
    points.reverse();
    Some(Route::new(points, c.size))
}

// Pure preview: the controller can try unsaved geometry without changing
// the live pet, writing settings or requesting a model turn.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Trial {
    #[serde(default, rename = "revision")]
    _revision: Option<String>,
    canvas: Canvas,
    captions: Vec<Caption>,
}
pub(crate) async fn preview(Json(cmd): Json<Trial>) -> R<Json<Value>> {
    let c = cmd.canvas;
    c.validate()?;
    validate(c, &cmd.captions)?;
    let from = [c.x, c.y];
    let mut targets =
        [[0, 0], [0, 100], [100, 0], [100, 100]].map(|[x, y]| c.walk_target(x, y).unwrap_or(from));
    targets.sort_by(|a, b| distance(from, *b).total_cmp(&distance(from, *a)));
    let path = targets
        .into_iter()
        .find_map(|to| route(c, &cmd.captions, from, to))
        .ok_or_else(|| bad("没有可用的试走路线，请调整字幕或行走范围"))?;
    Ok(Json(
        serde_json::to_value(path).map_err(|_| super::internal())?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn arena() -> Canvas {
        Canvas {
            width: 640,
            height: 360,
            size: 64,
            x: 0,
            y: 148,
            walk_area: Some(WalkArea {
                x: 0,
                y: 0,
                width: 640,
                height: 360,
            }),
            ..Canvas::default()
        }
    }
    fn line(x: u32, y: u32, width: u32, height: u32) -> Caption {
        Caption {
            align: Alignment::Center,
            vertical: false,
            style: None,
            text: "模拟字幕".into(),
            enabled: true,
            rect: WalkArea {
                x,
                y,
                width,
                height,
            },
            font_size: 24,
            color: "#FFFFFF".into(),
            background: Background::Dark,
            effect: Effect::Scroll,
            seconds: 5,
        }
    }
    fn check_path(c: Canvas, lines: &[Caption], route: &Route) {
        for tick in 0..=route.duration_ms {
            let ([x, y], _) = route.sample(tick as f64 / route.duration_ms as f64);
            assert!(x + c.size <= c.width && y + c.size <= c.height);
            for r in zones(lines) {
                assert!(
                    x + c.size + 4 <= r.x
                        || x >= r.x + r.width + 4
                        || y + c.size + 4 <= r.y
                        || y >= r.y + r.height + 4,
                    "pet at {x},{y} hit {r:?}: {:?}",
                    route.points
                );
            }
        }
    }
    #[test]
    fn captions_route_entire_pet_around_middle_and_overlapping_rectangles() {
        let c = arena();
        let lines = [
            line(175, 72, 145, 206),
            line(245, 185, 177, 128),
            line(402, 135, 80, 78),
        ];
        validate(c, &lines).unwrap();
        let route = route(c, &lines, [0, 148], [576, 148]).unwrap();
        assert!(route.points.len() >= 4);
        assert_eq!(route.points.last(), Some(&[576, 148]));
        check_path(c, &lines, &route);
    }
    #[test]
    fn captions_barrier_exact_clearance_hidden_and_blocked_destination() {
        let c = arena();
        let mut lines = [line(200, 0, 105, 293)];
        let (start, end) = ([0, 148], [576, 148]);
        assert!(route(c, &lines, start, end).is_none());
        lines[0].rect.height = 292; // 64px pet + 4px clearance, exactly one safe row.
        let detour = route(c, &lines, start, end).unwrap();
        check_path(c, &lines, &detour);
        let nearest = route(c, &lines, start, [180, 125]).unwrap();
        check_path(c, &lines, &nearest);
        assert_ne!(nearest.points.last(), Some(&[180, 125]));
        lines[0].enabled = false;
        assert_eq!(
            route(c, &lines, start, end).unwrap().points,
            vec![start, end]
        );
    }
    #[test]
    fn captions_home_is_always_safe_and_bounds_checked() {
        let c = arena();
        assert!(validate(c, &[line(67, 100, 96, 100)]).is_err());
        assert!(validate(c, &[line(68, 100, 96, 100)]).is_ok());
        assert!(validate(c, &[line(u32::MAX, 0, 96, 100)]).is_err());
        assert!(validate(c, &[line(0, 0, u32::MAX, 37)]).is_err());
        assert!(validate(c, &[line(0, 0, 100, 0)]).is_err());
        assert!(validate(c, &vec![line(0, 0, 100, 36); LIMIT + 1]).is_err());
    }
}
