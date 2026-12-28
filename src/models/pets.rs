//! Data-only pet packs. No archive member is ever extracted to a path, run,
//! or passed to a model. The model sees only the active action vocabulary.
pub(crate) mod captions;
mod layout;
use super::{bad, conflict, id, internal, App, Runtime, R};
use axum::{
    body::Bytes,
    extract::{Path as RoutePath, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use captions::Caption;
use layout::Portrait;
pub(super) use layout::{View, Views};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
const FILE: &str = "library.json";
const MAX_PNG: usize = 16 * 1024 * 1024;
const MAX_MANIFEST: usize = 96 * 1024;
const MAX_PIXELS: usize = 4096 * 4096;
const MAX_PACKS: usize = 32;
const BUILTIN: &str = "builtin";
pub const MAX_UPLOAD: usize = MAX_PNG + 256 * 1024;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Motion {
    pub id: String,
    pub label: String,
    pub frames: Vec<u16>,
    pub frame_ms: u16,
}
impl Motion {
    pub(super) fn is_gesture(&self) -> bool {
        !matches!(self.id.as_str(), "walk" | "idle")
    }
    pub(super) fn duration(&self) -> u64 {
        self.frame_ms as u64 * self.frames.len() as u64
    }
}
fn anchor() -> [u8; 2] {
    [50, 100]
}
fn bubble() -> [u8; 2] {
    [50, 8]
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    name: String,
    columns: u16,
    rows: u16,
    #[serde(default = "anchor")]
    anchor: [u8; 2],
    #[serde(default = "bubble")]
    bubble: [u8; 2],
    actions: Vec<Motion>,
}
fn label(s: &str, limit: usize) -> bool {
    !s.is_empty()
        && s.trim() == s
        && s.chars().count() <= limit
        && s.chars().all(|c| c.is_alphanumeric() || " _-·".contains(c))
}
impl Manifest {
    fn validate(&self) -> R<()> {
        if self.version != 1 || !label(&self.name, 32) {
            return Err(bad(
                "请使用版本 1，宠物名限 1 至 32 个中英文字、数字、空格、短横线或下划线",
            ));
        }
        let cells = self.columns as u32 * self.rows as u32;
        if !(1..=256).contains(&cells)
            || self.columns > 32
            || self.rows > 32
            || self
                .anchor
                .iter()
                .chain(self.bubble.iter())
                .any(|n| *n > 100)
        {
            return Err(bad(
                "行列分别为 1 至 32，最多 256 格，锚点与气泡位置使用 0 至 100 的整数",
            ));
        }
        if self.actions.is_empty() || self.actions.len() > 64 {
            return Err(bad("每只宠物可定义 1 至 64 个动作"));
        }
        let (mut ids, mut labels) = (HashSet::new(), HashSet::new());
        for m in &self.actions {
            if m.id.len() > 32
                || !m.id.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                || !m
                    .id
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c))
                || !ids.insert(m.id.as_str())
            {
                return Err(bad(
                    "动作 ID 不能重复，使用小写字母开头，最多 32 位，可含数字、短横线和下划线",
                ));
            }
            if !label(&m.label, 16) || !labels.insert(m.label.as_str()) {
                return Err(bad(
                    "动作名称须唯一，限 1 至 16 个中英文字、数字、空格、短横线或下划线",
                ));
            }
            if m.frames.is_empty()
                || m.frames.len() > 120
                || m.frames.iter().any(|f| u32::from(*f) >= cells)
            {
                return Err(bad(
                    "每个动作需要 1 至 120 个有效帧号，从 0 开始，不得超出帧图范围",
                ));
            }
            if !(40..=3000).contains(&m.frame_ms) || m.duration() > 15000 {
                return Err(bad("每帧 40 至 3000 毫秒，单个动作总长不能超过 15 秒"));
            }
        }
        if !ids.contains("idle") {
            return Err(bad("缺少待机动作 idle"));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Pet {
    id: String,
    manifest: Manifest,
}
impl Pet {
    fn builtin() -> Self {
        let motions = [
            ("idle", "待机", 0, 2000),
            ("wave", "挥手", 1, 1500),
            ("happy", "开心", 2, 1300),
            ("nod", "点头", 3, 1100),
            ("bow", "鞠躬", 4, 1300),
            ("shake", "摇头", 5, 1100),
        ];
        Self {
            id: BUILTIN.into(),
            manifest: Manifest {
                version: 1,
                name: "耳机猫".into(),
                columns: 6,
                rows: 1,
                anchor: anchor(),
                bubble: bubble(),
                actions: motions
                    .into_iter()
                    .map(|(id, label, frame, frame_ms)| Motion {
                        id: id.into(),
                        label: label.into(),
                        frames: vec![frame],
                        frame_ms,
                    })
                    .collect(),
            },
        }
    }
}
fn valid_id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|v| v.is_ascii_digit() || (b'a'..=b'f').contains(&v))
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(super) struct Timing {
    pub interval: u64,
    pub gap_ms: u64,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            interval: 12,
            gap_ms: 3000,
        }
    }
}
impl Timing {
    fn validate(self) -> R<()> {
        if !(2..=600).contains(&self.interval)
            || !(1000..=30000).contains(&self.gap_ms)
            || !self.gap_ms.is_multiple_of(500)
        {
            return Err(bad(
                "推理间隔为 2 至 600 秒的整数，反馈间隔为 1 至 30 秒，每次可调半秒",
            ));
        }
        Ok(())
    }
}

// Every supported rate divides 48 kHz exactly. No sample rounding or
// rescaling of action durations is needed when changing the output rate.
const OUTPUT_RATES: [u32; 8] = [5, 10, 12, 15, 20, 24, 25, 30];
fn default_fps() -> u32 {
    15
}

// All coordinates are whole pixels on the OBS canvas. The caption gets
// independent space and never changes the rectangle reserved for the pet.
#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum KeyColor {
    Green,
    Blue,
}
#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct WalkArea {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}
#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Canvas {
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
    pub size: u32,
    pub color: KeyColor,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walk_area: Option<WalkArea>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub free_walk: bool,
}
impl Default for Canvas {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            x: 1584,
            y: 744,
            size: 288,
            color: KeyColor::Green,
            fps: default_fps(),
            walk_area: None,
            free_walk: false,
        }
    }
}
impl Canvas {
    fn validate(self) -> R<()> {
        if !OUTPUT_RATES.contains(&self.fps) {
            return Err(bad("请选择支持的输出帧率"));
        }
        let valid_dimension = |v: u32| (240..=1920).contains(&v) && v.is_multiple_of(2);
        if !valid_dimension(self.width)
            || !valid_dimension(self.height)
            || self.width * self.height > 1920 * 1080
        {
            return Err(bad(
                "宽高须为 240 到 1920 之间的偶数，总像素不超过 1920 × 1080",
            ));
        }
        if !(48..=self.width.min(self.height)).contains(&self.size)
            || self.x > self.width - self.size
            || self.y > self.height - self.size
        {
            return Err(bad("宠物尺寸至少 48 像素，位置和尺寸不能超出画布"));
        }
        if self.free_walk && self.walk_area.is_none() {
            return Err(bad("请先设置自由行走的范围"));
        }
        if let Some(a) = self.walk_area {
            if a.width > self.width
                || a.height > self.height
                || a.x > self.width - a.width
                || a.y > self.height - a.height
                || a.width < self.size
                || a.height < self.size
                || (a.width == self.size && a.height == self.size)
                || self.x < a.x
                || self.y < a.y
                || self.x + self.size > a.x + a.width
                || self.y + self.size > a.y + a.height
            {
                return Err(bad("行走范围必须在画布内，完整覆盖宠物并留有移动空间"));
            }
        }
        Ok(())
    }
    // Model coordinates are percentages of legal top-left positions. The
    // entire pet, including the far edge, fits even at a target of 100.
    pub(super) fn walk_target(self, x: u8, y: u8) -> Option<[u32; 2]> {
        let a = self.walk_area?;
        if x > 100 || y > 100 {
            return None;
        }
        let axis = |start: u32, extent: u32, t: u8| {
            start + ((extent - self.size) * u32::from(t) + 50) / 100
        };
        Some([axis(a.x, a.width, x), axis(a.y, a.height, y)])
    }
    pub(super) fn relative(self, point: [u32; 2]) -> Option<[u8; 2]> {
        let a = self.walk_area?;
        let axis = |p: u32, start: u32, extent: u32| {
            let travel = extent - self.size;
            let scaled = p.saturating_sub(start).min(travel) * 100 + travel / 2;
            scaled.checked_div(travel).unwrap_or(50) as u8
        };
        Some([axis(point[0], a.x, a.width), axis(point[1], a.y, a.height)])
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrange {
    revision: String,
    #[serde(default)]
    view: View,
    stream_id: Option<String>,
    canvas: Canvas,
    captions: Option<Vec<Caption>>,
}
pub async fn arrange(State(app): State<App>, Json(cmd): Json<Arrange>) -> R<Json<Value>> {
    cmd.canvas.validate()?;
    let mut state = app.models.inner.lock().map_err(|_| internal())?;
    state.pets.writable(&cmd.revision)?;
    let mut store = state.pets.saved.clone();
    let view = cmd.view;
    let old = state.pets.canvas_for(view);
    let next = cmd.canvas;
    let (name, lines) = match view {
        View::Landscape => {
            store.canvas = Some(next);
            (&mut store.stream_id, &mut store.captions)
        }
        View::Portrait => {
            store.portrait.canvas = next;
            (&mut store.portrait.stream_id, &mut store.portrait.captions)
        }
    };
    if let Some(id) = cmd.stream_id {
        *name = id;
    }
    if let Some(captions) = cmd.captions {
        *lines = captions;
    }
    #[cfg(unix)]
    let renamed = name != state.pets.stream_id(view);
    let zones_changed = captions::zones(lines).ne(captions::zones(state.pets.captions_for(view)));
    let result = commit(&mut state, store)?;
    if (old.x, old.y, old.size, old.walk_area, old.free_walk)
        != (next.x, next.y, next.size, next.walk_area, next.free_walk)
    {
        state.assistant.reset_view(view);
    } else if zones_changed {
        let s = &mut *state;
        s.assistant.reroute(view, next, s.pets.captions_for(view));
    }
    #[cfg(unix)]
    if state.pets.enabled(view)
        && (renamed || (old.width, old.height, old.fps) != (next.width, next.height, next.fps))
    {
        state.restart_view(view);
    }
    Ok(result)
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Store {
    selected: String,
    pets: Vec<Pet>,
    timing: Timing,
    #[serde(default)]
    stream_enabled: bool,
    #[serde(default = "layout::landscape_id")]
    stream_id: String,
    #[serde(default)]
    portrait: Portrait,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    captions: Vec<Caption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    canvas: Option<Canvas>,
}
impl Default for Store {
    fn default() -> Self {
        Self {
            selected: BUILTIN.into(),
            pets: vec![Pet::builtin()],
            timing: Timing::default(),
            stream_enabled: false,
            stream_id: layout::landscape_id(),
            portrait: Portrait::default(),
            captions: Vec::new(),
            canvas: None,
        }
    }
}
impl Store {
    fn validate(&self) -> R<()> {
        self.timing.validate()?;
        self.validate_outputs()?;
        captions::validate(self.canvas.unwrap_or_default(), &self.captions)?;
        if let Some(canvas) = self.canvas {
            canvas.validate()?;
        }
        let mut seen = HashSet::new();
        for pet in &self.pets {
            if (pet.id != BUILTIN && !valid_id(&pet.id)) || !seen.insert(pet.id.as_str()) {
                return Err(internal());
            }
            if pet.id == BUILTIN && (pet.manifest.columns != 6 || pet.manifest.rows != 1) {
                return Err(internal());
            }
            pet.manifest.validate()?;
        }
        if !seen.contains(BUILTIN)
            || !seen.contains(self.selected.as_str())
            || self.pets.len() > MAX_PACKS + 1
        {
            return Err(internal());
        }
        Ok(())
    }
}

pub(super) struct Library {
    dir: PathBuf,
    saved: Store,
    revision: String,
    render_version: u64,
    caption_version: Views<u64>,
    poster: std::sync::Arc<tokio::sync::OnceCell<Bytes>>,
    strips: std::sync::Arc<tokio::sync::OnceCell<Vec<Bytes>>>,
    blocked: bool,
}
impl Library {
    pub(super) fn open(data: &Path) -> Self {
        let dir = data.join("pets");
        let file = dir.join(FILE);
        let load = || -> Option<Store> {
            match dir.symlink_metadata() {
                Ok(m) if m.is_dir() => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Store::default()),
                _ => return None,
            }
            match file.symlink_metadata() {
                Ok(m) if m.is_file() && m.len() <= 12 * 1024 * 1024 => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Store::default()),
                _ => return None,
            }
            let data: Store = serde_json::from_slice(&fs::read(&file).ok()?).ok()?;
            data.validate().ok()?;
            Some(data)
        };
        let contents = load();
        Self {
            dir,
            blocked: contents.is_none(),
            saved: contents.unwrap_or_default(),
            render_version: 0,
            caption_version: Views::default(),
            revision: id(),
            poster: Default::default(),
            strips: Default::default(),
        }
    }
    fn current(&self) -> &Pet {
        self.saved
            .pets
            .iter()
            .find(|v| v.id == self.saved.selected)
            .expect("checked pet selection")
    }
    pub(super) fn actions(&self) -> &[Motion] {
        &self.current().manifest.actions
    }
    pub(super) fn has_gestures(&self) -> bool {
        self.actions().iter().any(Motion::is_gesture)
    }
    pub(super) fn selected(&self) -> &str {
        &self.saved.selected
    }
    pub(super) fn revision(&self) -> &str {
        &self.revision
    }
    pub(super) fn canvas(&self) -> Option<Canvas> {
        self.saved.canvas
    }
    #[cfg(unix)]
    pub(super) fn caption_version(&self, view: View) -> u64 {
        self.caption_version[view]
    }
    pub(super) fn stream_enabled(&self) -> bool {
        View::ALL.into_iter().any(|v| self.enabled(v))
    }
    #[cfg(unix)]
    pub(super) fn render_version(&self) -> u64 {
        self.render_version
    }
    #[cfg(unix)]
    pub(super) fn atlas(&self) -> Option<(PathBuf, String)> {
        (self.selected() != BUILTIN && valid_id(self.selected()))
            .then(|| (self.dir.clone(), self.selected().to_owned()))
    }
    pub(super) fn timing(&self) -> Timing {
        self.saved.timing
    }
    pub(super) fn action(&self, action: &str) -> Option<(&str, Duration)> {
        self.actions()
            .iter()
            .find(|a| a.id == action)
            .map(|a| (a.label.as_str(), Duration::from_millis(a.duration())))
    }
    // The display gets only the geometry and frame sequences of the current pet.
    #[cfg(unix)]
    pub(super) fn overlay(&self) -> Value {
        let m = &self.current().manifest;
        let actions: Vec<_> = m
            .actions
            .iter()
            .map(|a| {
                json!({
                    "id":a.id, "frame_ms":a.frame_ms, "frames":a.frames
                })
            })
            .collect();
        json!({"builtin":self.selected()=="builtin","asset":self.selected(),"columns":m.columns,"rows":m.rows,
            "anchor":m.anchor,"bubble":m.bubble,"actions":actions,"canvas":self.canvas()})
    }
    fn view(&self) -> Value {
        let pets = self
            .saved
            .pets
            .iter()
            .map(|p| json!({"id":p.id,"name":p.manifest.name}))
            .collect::<Vec<_>>();
        json!({"revision":self.revision,"blocked":self.blocked,"pets":pets,"selected":self.selected(),
            "manifest":self.current().manifest,"timing":self.timing(),"stream_enabled":self.saved.stream_enabled,
            "stream_id":self.saved.stream_id,"portrait":self.saved.portrait,"portrait_default": Portrait::default().canvas,
            "captions":self.saved.captions,"canvas":self.canvas().unwrap_or_default(),"canvas_default":Canvas::default(),"fps_options":OUTPUT_RATES})
    }
    fn writable(&self, revision: &str) -> R<()> {
        if self.blocked {
            return Err(bad(
                "宠物配置不可读，请检查部署机的宠物目录，原文件未被覆盖",
            ));
        }
        if revision != self.revision {
            return Err(conflict());
        }
        Ok(())
    }
    fn prepare(&self) -> R<()> {
        if !self.dir.exists() {
            fs::create_dir(&self.dir).map_err(|_| internal())?
        }
        if !self.dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(internal());
        }
        Ok(())
    }
    fn save(&mut self, store: Store) -> R<()> {
        store.validate()?;
        self.prepare()?;
        crate::data::save(&self.dir, FILE, &store).map_err(|_| internal())?;
        if self.saved.selected != store.selected {
            self.strips = Default::default();
        }
        for view in View::ALL {
            if self.saved.lines(view) != store.lines(view) {
                self.caption_version[view] += 1;
            }
        }
        self.saved = store;
        self.revision = id();
        self.poster = Default::default();
        Ok(())
    }
}

// Decode and re-encode to strip metadata, reject extra animation tracks and
// prevent arbitrary files from being served under the image endpoint.
fn decode_png(bytes: &[u8], manifest: &Manifest) -> R<(Vec<u8>, png::OutputInfo, usize)> {
    let invalid = || bad("帧图必须是完整、非动画的透明 PNG");
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_limits(png::Limits {
        bytes: 96 * 1024 * 1024,
    });
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|_| invalid())?;
    let info = reader.info();
    let (w, h) = (info.width, info.height);
    let (cols, rows) = (u32::from(manifest.columns), u32::from(manifest.rows));
    if info.animation_control.is_some() {
        return Err(invalid());
    }
    if w > 4096
        || h > 4096
        || !w.is_multiple_of(cols)
        || !h.is_multiple_of(rows)
        || !(8..=1024).contains(&(w / cols))
        || !(8..=1024).contains(&(h / rows))
    {
        return Err(bad(
            "请检查帧图行列。宽高须能按格整除，每格边长 8 至 1024 像素，整图每边不超过 4096 像素",
        ));
    }
    let mut pixels = vec![
        0;
        reader
            .output_buffer_size()
            .filter(|n| *n <= MAX_PIXELS * 4)
            .ok_or_else(invalid)?
    ];
    let out = reader.next_frame(&mut pixels).map_err(|_| invalid())?;
    reader.finish().map_err(|_| invalid())?;
    pixels.truncate(out.buffer_size());
    let channels = match out.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::GrayscaleAlpha => 2,
        _ => return Err(invalid()),
    };
    if !pixels
        .chunks_exact(channels)
        .any(|p| p[channels - 1] != 255)
        || !pixels.chunks_exact(channels).any(|p| p[channels - 1] != 0)
    {
        return Err(bad("帧图需要同时包含可见角色和透明背景"));
    }
    Ok((pixels, out, channels))
}

fn clean_png(bytes: &[u8], manifest: &Manifest, frame: Option<u16>) -> R<Vec<u8>> {
    let invalid = || bad("帧图必须是完整、非动画的透明 PNG");
    let (data, out, channels) = decode_png(bytes, manifest)?;
    let (w, h) = (out.width, out.height);
    let (cols, rows) = (u32::from(manifest.columns), u32::from(manifest.rows));
    let pixels = data.as_slice();
    // The lightweight standby image uses the actual first idle cell, even
    // when it is not frame zero. The full atlas remains unchanged.
    let cropped;
    let (w, h, pixels) = if let Some(frame) = frame {
        let frame = u32::from(frame);
        if frame >= cols * rows {
            return Err(invalid());
        }
        let (cw, ch) = (w / cols, h / rows);
        let left = (frame % cols * cw) as usize * channels;
        let top = (frame / cols * ch) as usize;
        let width = cw as usize * channels;
        let mut tile = Vec::with_capacity(width * ch as usize);
        for row in pixels
            .chunks_exact(w as usize * channels)
            .skip(top)
            .take(ch as usize)
        {
            tile.extend_from_slice(&row[left..left + width]);
        }
        cropped = tile;
        (cw, ch, cropped.as_slice())
    } else {
        (w, h, pixels)
    };
    encode_png(pixels, w, h, &out, frame.is_some())
}

fn encode_png(pixels: &[u8], w: u32, h: u32, out: &png::OutputInfo, compact: bool) -> R<Vec<u8>> {
    let invalid = || bad("无法编码宠物帧图");
    let mut image = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut image, w, h);
        encoder.set_color(out.color_type);
        encoder.set_depth(out.bit_depth);
        encoder.set_compression(if compact {
            png::Compression::Balanced
        } else {
            png::Compression::Fast
        });
        let mut writer = encoder.write_header().map_err(|_| invalid())?;
        writer.write_image_data(pixels).map_err(|_| invalid())?;
        writer.finish().map_err(|_| invalid())?;
    }
    if image.len() > MAX_PNG {
        return Err(bad("转存后的帧图超过 16 MiB，请缩小帧图后再导入"));
    }
    Ok(image)
}

fn unpack(raw: &[u8]) -> R<(Pet, Vec<u8>)> {
    let invalid = || bad("请上传一个标准 ZIP，内容仅限同一目录下的 pet.json 和 sprites.png");
    let mut archive = zip::ZipArchive::new(Cursor::new(raw)).map_err(|_| invalid())?;
    if !(2..=12).contains(&archive.len()) {
        return Err(invalid());
    }
    let (mut config, mut image, mut folder) = (None, None, None::<String>);
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|_| invalid())?;
        let path = entry.name().map_err(|_| invalid())?.into_owned();
        if entry.encrypted()
            || entry.is_symlink()
            || entry.enclosed_name().is_none()
            || path.len() > 256
            || path.contains(['\\', ':', '\0'])
            || path
                .trim_end_matches('/')
                .split('/')
                .any(|p| matches!(p, "" | "." | ".."))
        {
            return Err(invalid());
        }
        if entry.is_dir() {
            continue;
        }
        if !entry.is_file() {
            return Err(invalid());
        }
        let (dir, name) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
        if name == ".DS_Store" || (path.starts_with("__MACOSX/") && name.starts_with("._")) {
            continue;
        }
        if dir.contains('/') || folder.get_or_insert_with(|| dir.into()) != dir {
            return Err(invalid());
        }
        let (target, limit) = match name {
            "pet.json" if config.is_none() => (&mut config, MAX_MANIFEST),
            "sprites.png" if image.is_none() => (&mut image, MAX_PNG),
            _ => return Err(invalid()),
        };
        let expected = entry.size();
        if expected == 0 || expected > limit as u64 {
            return Err(bad(
                "pet.json 限 96 KiB，sprites.png 限 16 MiB，文件不可为空",
            ));
        }
        let mut buf = Vec::new();
        entry
            .take(limit as u64 + 1)
            .read_to_end(&mut buf)
            .map_err(|_| invalid())?;
        if buf.len() as u64 != expected {
            return Err(invalid());
        }
        *target = Some(buf);
    }
    let config = config.ok_or_else(invalid)?;
    let manifest: Manifest =
        serde_json::from_slice(config.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&config))
            .map_err(|_| bad("pet.json 格式不正确，请按「制作」中的示例核对字段和数据类型"))?;
    manifest.validate()?;
    let image = clean_png(&image.ok_or_else(invalid)?, &manifest, None)?;
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&manifest).map_err(|_| internal())?);
    hash.update(&image);
    Ok((
        Pet {
            id: format!("{:x}", hash.finalize()),
            manifest,
        },
        image,
    ))
}

fn commit(s: &mut Runtime, store: Store) -> R<Json<Value>> {
    let changed = store.selected != s.pets.selected();
    s.pets.save(store)?;
    if changed {
        s.pets.render_version += 1;
        s.assistant.pet_changed();
    }
    if !s.assistant.running() {
        s.revision = id()
    }
    Ok(Json(s.pets.view()))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stream {
    revision: String,
    #[serde(default)]
    view: View,
    enabled: bool,
}

pub async fn stream(State(app): State<App>, Json(cmd): Json<Stream>) -> R<Json<Value>> {
    if !cfg!(unix) {
        return Err(bad("此服务器暂不支持 HLS 输出"));
    }
    let mut s = app.models.inner.lock().map_err(|_| internal())?;
    s.pets.writable(&cmd.revision)?;
    if cmd.enabled == s.pets.enabled(cmd.view) {
        return Ok(Json(s.pets.view()));
    }
    let was_on = s.pets.stream_enabled();
    let mut store = s.pets.saved.clone();
    match cmd.view {
        View::Landscape => store.stream_enabled = cmd.enabled,
        View::Portrait => store.portrait.stream_enabled = cmd.enabled,
    }
    let result = commit(&mut s, store)?;
    // Revoke only this view's old segments after the durable write. Keep the
    // shared voice, gestures and assistant turn alive on the other output.
    if was_on != s.pets.stream_enabled() {
        s.assistant.stream_changed();
    } else {
        s.assistant.reset_view(cmd.view);
    }
    #[cfg(unix)]
    s.restart_view(cmd.view);
    Ok(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Play {
    revision: String,
    id: String,
    action: String,
}

pub async fn play(State(app): State<App>, Json(cmd): Json<Play>) -> R<Json<Value>> {
    let mut state = app.models.inner.lock().map_err(|_| internal())?;
    let s = &mut *state;
    s.pets.writable(&cmd.revision)?;
    if cmd.id != s.pets.selected() {
        return Err(conflict());
    }
    if !cfg!(unix) || !s.pets.stream_enabled() {
        return Err(bad("请先开启 OBS 视频流"));
    }
    let (_, duration) = s
        .pets
        .action(&cmd.action)
        .ok_or_else(|| bad("当前宠物没有这个动作"))?;
    #[cfg(unix)]
    let duration = s
        .stream
        .play(&mut s.assistant, cmd.action.clone(), duration, &s.pets)?;
    Ok(Json(
        json!({"action":cmd.action,"duration_ms":duration.as_millis()}),
    ))
}

pub async fn status(State(app): State<App>) -> R<Json<Value>> {
    let s = app.models.inner.lock().map_err(|_| internal())?;
    Ok(Json(s.pets.view()))
}
pub async fn import(State(app): State<App>, headers: HeaderMap, raw: Bytes) -> R<Json<Value>> {
    let revision = headers
        .get("x-pet-revision")
        .and_then(|h| h.to_str().ok())
        .ok_or_else(conflict)?
        .to_owned();
    let permit = app.uploads.clone().try_acquire_owned().map_err(|_| {
        super::Fault(
            StatusCode::TOO_MANY_REQUESTS,
            "正在处理其他上传，请稍后再试",
        )
    })?;
    let dir = {
        let s = app.models.inner.lock().map_err(|_| internal())?;
        s.pets.writable(&revision)?;
        s.pets.prepare()?;
        s.pets.dir.clone()
    };
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let (pet, pixels) = unpack(&raw)?;
        let path = dir.join(format!("{}.png", pet.id));
        let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|_| internal())?;
        tmp.write_all(&pixels).map_err(|_| internal())?;
        tmp.as_file().sync_all().map_err(|_| internal())?;
        let mut s = app.models.inner.lock().map_err(|_| internal())?;
        s.pets.writable(&revision)?;
        let mut store = s.pets.saved.clone();
        store.selected = pet.id.clone();
        if !store.pets.iter().any(|p| p.id == pet.id) {
            if store.pets.len() > MAX_PACKS {
                return Err(bad("已达到 32 个自定义宠物的上限"));
            }
            store.pets.push(pet)
        }
        // Re-importing the same pack selects it without reverting local edits.
        match tmp.persist_noclobber(&path) {
            Ok(_) => {}
            Err(e)
                if e.error.kind() == std::io::ErrorKind::AlreadyExists
                    && path
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file() && m.len() == pixels.len() as u64)
                    && fs::read(&path).is_ok_and(|saved| saved == pixels) => {}
            _ => return Err(internal()),
        }
        commit(&mut s, store)
    })
    .await
    .map_err(|_| internal())?
}
pub async fn image(State(app): State<App>, RoutePath(pet): RoutePath<String>) -> R<Response> {
    let dir = {
        let s = app.models.inner.lock().map_err(|_| internal())?;
        if !valid_id(&pet) || !s.pets.saved.pets.iter().any(|p| p.id == pet) {
            return Err(crate::missing());
        }
        s.pets.dir.clone()
    };
    serve_image(dir, pet).await
}

// The pet ID includes the original manifest and sanitized image bytes.
// Action, timing and canvas edits do not change the image or its grid.
// Cache encoded strips only for the current asset, never raw chat or roles.
pub async fn strip(
    State(app): State<App>,
    RoutePath((asset, row)): RoutePath<(String, u16)>,
) -> R<Response> {
    let (slot, dir, manifest) = {
        let s = app.models.inner.lock().map_err(|_| internal())?;
        let lib = &s.pets;
        let m = &lib.current().manifest;
        if !valid_id(&asset) || lib.selected() != asset || row >= m.rows {
            return Err(crate::missing());
        }
        (lib.strips.clone(), lib.dir.clone(), m.clone())
    };
    let strips = slot
        .get_or_try_init(|| async {
            let bytes = read_image(dir, asset.clone()).await?;
            tokio::task::spawn_blocking(move || {
                let (pixels, out, _) = decode_png(&bytes, &manifest)?;
                let height = out.height / u32::from(manifest.rows);
                pixels
                    .chunks_exact(out.line_size * height as usize)
                    .map(|slice| encode_png(slice, out.width, height, &out, true).map(Bytes::from))
                    .collect::<R<Vec<_>>>()
            })
            .await
            .map_err(|_| internal())?
        })
        .await?;
    if app
        .models
        .inner
        .lock()
        .map_err(|_| internal())?
        .pets
        .selected()
        != asset
    {
        return Err(crate::missing());
    }
    let strip = strips.get(row as usize).ok_or_else(crate::missing)?.clone();
    Ok(([(header::CONTENT_TYPE, "image/png")], strip).into_response())
}

// The control-panel image URL always refers to the selected revision.
pub async fn overlay_image(
    State(app): State<App>,
    RoutePath(revision): RoutePath<String>,
    headers: HeaderMap,
) -> R<Response> {
    let (dir, pet) = {
        let s = app.models.inner.lock().map_err(|_| internal())?;
        let pet = s.pets.selected();
        if s.pets.revision() != revision || !valid_id(pet) || pet == "builtin" {
            return Err(crate::missing());
        }
        (s.pets.dir.clone(), pet.to_owned())
    };
    // Only a currently selected, validated, metadata-free PNG can be
    // revalidated. A stale revision must still return 404, even for a hit.
    let tag = format!("\"{revision}\"");
    let matches = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|list| {
            list.split(',')
                .any(|s| s.trim().trim_start_matches("W/") == tag)
        });
    let mut response = if matches {
        image_path(dir, pet)?;
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        serve_image(dir, pet).await?
    };
    response
        .headers_mut()
        .insert(header::ETAG, tag.parse().map_err(|_| internal())?);
    Ok(response)
}

// A single in-memory crop is shared by the editor and pet preview. Never
// decode an atlas on a Tokio worker or hold the model lock over file I/O.
pub async fn overlay_idle(
    State(app): State<App>,
    RoutePath(revision): RoutePath<String>,
) -> R<Response> {
    let poster = standby_png(&app, &revision).await?;
    Ok(([(header::CONTENT_TYPE, "image/png")], poster).into_response())
}

pub(super) async fn standby_png(app: &App, revision: &str) -> R<Bytes> {
    let (slot, dir, pet) = {
        let s = app.models.inner.lock().map_err(|_| internal())?;
        let lib = &s.pets;
        if lib.revision() != revision || lib.selected() == BUILTIN || !valid_id(lib.selected()) {
            return Err(crate::missing());
        }
        (lib.poster.clone(), lib.dir.clone(), lib.current().clone())
    };
    let bytes = slot
        .get_or_try_init(|| async move {
            let image = read_image(dir, pet.id).await?;
            tokio::task::spawn_blocking(move || {
                let idle = pet
                    .manifest
                    .actions
                    .iter()
                    .find(|m| m.id == "idle")
                    .and_then(|m| m.frames.first())
                    .copied()
                    .ok_or_else(crate::missing)?;
                clean_png(&image, &pet.manifest, Some(idle)).map(Bytes::from)
            })
            .await
            .map_err(|_| internal())?
        })
        .await?;
    if app
        .models
        .inner
        .lock()
        .map_err(|_| internal())?
        .pets
        .revision()
        != revision
    {
        return Err(crate::missing());
    }
    Ok(bytes.clone())
}

async fn serve_image(dir: PathBuf, pet: String) -> R<Response> {
    let bytes = read_image(dir, pet).await?;
    Ok(([(header::CONTENT_TYPE, "image/png")], bytes).into_response())
}

pub(super) async fn read_image(dir: PathBuf, pet: String) -> R<Vec<u8>> {
    let path = image_path(dir, pet)?;
    tokio::fs::read(path).await.map_err(|_| crate::missing())
}

fn image_path(dir: PathBuf, pet: String) -> R<PathBuf> {
    let path = dir.join(format!("{pet}.png"));
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir())
        || !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_PNG as u64)
    {
        return Err(crate::missing());
    }
    Ok(path)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    revision: String,
    id: String,
}
pub async fn select(State(app): State<App>, Json(cmd): Json<Selection>) -> R<Json<Value>> {
    let mut s = app.models.inner.lock().map_err(|_| internal())?;
    s.pets.writable(&cmd.revision)?;
    let mut store = s.pets.saved.clone();
    if !store.pets.iter().any(|p| p.id == cmd.id) {
        return Err(bad("未找到这只宠物"));
    }
    store.selected = cmd.id;
    commit(&mut s, store)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    revision: String,
    id: String,
    actions: Vec<Motion>,
}
pub async fn actions(State(app): State<App>, Json(cmd): Json<Edit>) -> R<Json<Value>> {
    let mut s = app.models.inner.lock().map_err(|_| internal())?;
    s.pets.writable(&cmd.revision)?;
    if s.assistant.running() {
        return Err(super::Fault(StatusCode::CONFLICT, "请先停止助理再编辑动作"));
    }
    if s.pets.selected() != cmd.id {
        return Err(conflict());
    }
    let mut store = s.pets.saved.clone();
    let pet = store
        .pets
        .iter_mut()
        .find(|p| p.id == cmd.id)
        .ok_or_else(conflict)?;
    if pet.manifest.actions.iter().any(|a| a.id == "walk")
        && !cmd.actions.iter().any(|a| a.id == "walk")
    {
        return Err(bad("请保留行走动作 walk"));
    }
    pet.manifest.actions = cmd.actions;
    let result = commit(&mut s, store)?;
    // Editing the action map does not change the atlas ID.
    s.pets.render_version += 1;
    Ok(result)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetTiming {
    revision: String,
    interval: u64,
    gap_ms: u64,
}
pub async fn timing(State(app): State<App>, Json(cmd): Json<SetTiming>) -> R<Json<Value>> {
    let mut s = app.models.inner.lock().map_err(|_| internal())?;
    s.pets.writable(&cmd.revision)?;
    let mut store = s.pets.saved.clone();
    store.timing = Timing {
        interval: cmd.interval,
        gap_ms: cmd.gap_ms,
    };
    commit(&mut s, store)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_position_centers_a_fixed_axis_and_rounds_the_other() {
        let canvas = Canvas {
            x: 20,
            y: 40,
            size: 100,
            walk_area: Some(WalkArea {
                x: 20,
                y: 40,
                width: 500,
                height: 100,
            }),
            ..Default::default()
        };
        assert_eq!(canvas.relative([20, 40]), Some([0, 50]));
        assert_eq!(canvas.relative([122, 40]), Some([26, 50]));
        assert_eq!(canvas.relative([420, 40]), Some([100, 50]));
    }
}
