//! Room checks are independent of access to authorized events.
//! Browser requests never select a network endpoint or submit audience data.
#[cfg(unix)]
mod browser;
#[cfg(unix)]
pub(crate) mod chromium;
mod douyin;
mod monitor;
pub(crate) use monitor::supervise;
pub use monitor::{check, room};

use crate::{bad, id, internal, App, Fault, R};
use axum::{extract::State, http::StatusCode, Json};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashSet, VecDeque},
    net::Ipv4Addr,
    sync::Mutex,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    sync::{oneshot, Notify},
    time::timeout,
};

pub(crate) const DISPLAY_LIMIT: usize = 50;
pub(crate) const ASSISTANT_WINDOW: usize = 24;
const _: () = assert!(ASSISTANT_WINDOW <= DISPLAY_LIMIT);
const LOCAL_FRAME_TIMEOUT: Duration = Duration::from_secs(45);
const MAX_IDS: usize = 100_000;
const MAX_LINE: u64 = 16 * 1024;
type Stream = BufReader<TcpStream>;

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn unavailable() -> Fault {
    Fault(
        StatusCode::BAD_GATEWAY,
        "无法确认数据源状态，请检查本机采集接口",
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    room_id: String,
    #[serde(default)]
    check_details: bool,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Unknown,
    Offline,
    Live,
    Ended,
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Join,
    Chat,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Detection {
    room_id: String,
    status: Status,
    session_id: Option<String>,
    capabilities: Vec<Kind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    viewer_count: Option<u64>,
    #[serde(skip_deserializing)]
    access_required: bool,
    #[serde(skip_deserializing)]
    source: bool,
    #[serde(skip_deserializing)]
    browser: bool,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    detail: Option<&'static str>,
}

#[cfg(unix)]
use chromium::valid_room;
#[cfg(not(unix))]
fn valid_room(s: &str) -> bool {
    !s.is_empty() && s.len() <= 24 && s.bytes().all(|b| b.is_ascii_digit())
}

fn valid_id(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)
}

async fn read_line<T: serde::de::DeserializeOwned>(
    stream: &mut (impl tokio::io::AsyncBufRead + Unpin),
) -> R<T> {
    let mut line = Vec::new();
    stream
        .take(MAX_LINE)
        .read_until(b'\n', &mut line)
        .await
        .map_err(|_| unavailable())?;
    if line.last() != Some(&b'\n') {
        return Err(unavailable());
    }
    serde_json::from_slice(&line).map_err(|_| unavailable())
}

async fn send(stream: &mut Stream, request: serde_json::Value) -> R<()> {
    let mut bytes = request.to_string().into_bytes();
    bytes.push(b'\n');
    stream
        .get_mut()
        .write_all(&bytes)
        .await
        .map_err(|_| unavailable())
}

#[cfg(unix)]
fn browser_enabled() -> bool {
    std::env::var("LIVE_HELPER_BROWSER").as_deref() == Ok("1")
}

fn ensure_target(room: &str) -> R<()> {
    if std::env::var("LIVE_HELPER_ROOM_ID").is_ok_and(|id| !id.is_empty() && id != room) {
        return Err(bad("房间号与服务端设置的目标不符。"));
    }
    Ok(())
}

async fn detect(room_id: String) -> R<(Detection, Option<Stream>)> {
    if !valid_room(&room_id) {
        return Err(bad("请输入 1 至 24 位数字房间 ID"));
    }
    let port = std::env::var("LIVE_HELPER_SOURCE_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .filter(|p| {
            *p != 0 && std::env::var("LIVE_HELPER_ROOM_ID").ok().as_ref() == Some(&room_id)
        });
    let Some(port) = port else {
        return Ok((
            Detection {
                room_id,
                status: Status::Unknown,
                session_id: None,
                capabilities: vec![],
                viewer_count: None,
                access_required: false,
                source: false,
                browser: false,
                detail: None,
            },
            None,
        ));
    };
    timeout(Duration::from_secs(3), async {
        let socket = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|_| unavailable())?;
        let mut stream = BufReader::new(socket);
        send(
            &mut stream,
            serde_json::json!({"op":"check","room_id":room_id}),
        )
        .await?;
        let mut report: Detection = read_line(&mut stream).await?;
        if report.room_id != room_id
            || (report.status == Status::Live
                && !report.session_id.as_deref().is_some_and(valid_id))
            || report.capabilities.len() > 2
            || (report.capabilities.len() == 2 && report.capabilities[0] == report.capabilities[1])
        {
            return Err(unavailable());
        }
        report.source = true;
        Ok((report, Some(stream)))
    })
    .await
    .map_err(|_| unavailable())?
}

async fn lookup(app: &App, room: Room) -> R<Json<Detection>> {
    let (mut report, stream) = detect(room.room_id).await?;
    if !matches!(report.status, Status::Live) {
        report.viewer_count = None;
    }
    if stream.is_some() || !room.check_details {
        return Ok(Json(report));
    }
    // An explicit source binding must never fall back to a different room.
    ensure_target(&report.room_id)?;
    let mut gate = app
        .collector
        .lookup
        .clone()
        .try_lock_owned()
        .map_err(|_| Fault(StatusCode::TOO_MANY_REQUESTS, "已有房间查询正在进行"))?;
    if app.collector.running()? {
        return Err(conflict());
    }
    // A failed or refused check must not leave an older browser session startable.
    gate.checked = None;
    let ((report, _page_allowed), gate) =
        tokio::task::spawn_blocking(move || (douyin::check(report), gate))
            .await
            .map_err(|_| internal())?;
    #[cfg(unix)]
    let report = if _page_allowed && browser_enabled() {
        browser::check(report).await
    } else {
        report
    };
    let mut gate = gate;
    if report.browser && report.source {
        gate.checked = report
            .session_id
            .as_ref()
            .map(|id| (report.room_id.clone(), id.clone()));
    }
    Ok(Json(report))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    room_id: String,
    session_id: String,
}

#[derive(Deserialize)]
struct Frame {
    room_id: String,
    session_id: String,
    #[serde(flatten)]
    payload: Payload,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Payload {
    Heartbeat,
    Ended,
    DouyinComments {
        callback: douyin::Callback,
    },
    Join {
        event_id: String,
        occurred_at: i64,
        nickname: String,
        viewer_id: Option<String>,
    },
    Chat {
        event_id: String,
        occurred_at: i64,
        nickname: String,
        viewer_id: Option<String>,
        text: String,
    },
}

#[derive(Clone, Serialize)]
struct Event {
    order: usize,
    #[serde(skip)]
    welcome_queued: bool,
    kind: Kind,
    nickname: String,
    occurred_at: i64,
    received_at: i64,
    text: Option<String>,
}

// Counts only. Never log room/session IDs, page URLs, names or message text.
#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PageStats {
    #[serde(skip_serializing_if = "Option::is_none")]
    viewer_count: Option<u64>,
    dom_changes: u64,
    text_changes: u64,
    new_nodes: u64,
    candidate_rows: u64,
    unmatched_rows: u64,
    visible_rows: u64,
    input_present: bool,
    empty_polls: u64,
    polls_with_body: u64,
    chat_rows: u64,
    slot_reuses: u64,
    slot_redraws: u64,
}

#[derive(Clone, Serialize)]
pub struct Run {
    #[serde(skip_serializing_if = "Option::is_none")]
    viewer_count: Option<u64>,
    room_id: String,
    session_id: String,
    run_id: String,
    browser: bool,
    started_at: i64,
    stopped_at: Option<i64>,
    stop_reason: Option<&'static str>,
    last_received_at: Option<i64>,
    last_contact_at: i64,
    gap_since: Option<i64>,
    event_count: usize,
    chat_count: usize,
    page: Option<PageStats>,
    phase: &'static str,
    events: VecDeque<Event>,
}

impl Run {
    fn phase_at(&self, at: i64) -> &'static str {
        if self.stopped_at.is_some() {
            return "stopped";
        }
        if self.event_count > 0 {
            return "receiving";
        }
        let Some(page) = self.page else {
            return "waiting";
        };
        if at - self.started_at < 12_000 {
            return "waiting";
        }
        if page.unmatched_rows > 0 {
            return "no_match";
        }
        if page.dom_changes > 0 && page.candidate_rows == 0 {
            return "unrecognized";
        }
        if page.visible_rows == 0
            && page.candidate_rows == 0
            && page.empty_polls >= 3
            && page.polls_with_body == 0
        {
            return "empty_responses";
        }
        if page.visible_rows == 0 && !page.input_present {
            return "empty_panel";
        }
        "waiting"
    }

    fn log(&self, action: &'static str) {
        let source = if self.browser { "chromium" } else { "local" };
        let page = self.page.unwrap_or_default();
        eprintln!(
            concat!(
                "collection action={} source={} phase={} visible_rows={} ",
                "dom_changes={} text_changes={} new_nodes={} ",
                "candidate_rows={} unmatched_rows={} input_present={} empty_polls={} ",
                "polls_with_body={} chat_rows={} slot_reuses={} slot_redraws={} ",
                "events={} chat_count={} reason={}"
            ),
            action,
            source,
            self.phase,
            page.visible_rows,
            page.dom_changes,
            page.text_changes,
            page.new_nodes,
            page.candidate_rows,
            page.unmatched_rows,
            page.input_present,
            page.empty_polls,
            page.polls_with_body,
            page.chat_rows,
            page.slot_reuses,
            page.slot_redraws,
            self.event_count,
            self.chat_count,
            self.stop_reason.unwrap_or("-")
        );
    }
}

struct Current {
    run: Run,
    last_report: std::time::Instant,
    allowed: Vec<Kind>,
    seen: HashSet<String>,
    cancel: Option<oneshot::Sender<()>>,
}

impl Current {
    fn finish(&mut self, reason: &'static str) {
        if let Some(cancel) = self.cancel.take() {
            self.run.stopped_at = Some(now());
            self.run.viewer_count = None;
            self.run.stop_reason = Some(reason);
            if matches!(
                reason,
                "disconnected" | "invalid" | "limit" | "changed" | "blocked" | "login_required"
            ) {
                self.run.gap_since = Some(self.run.last_contact_at);
            }
            self.run.phase = "stopped";
            self.run.log("stop");
            self.run.events.clear();
            self.seen.clear();
            let _ = cancel.send(());
        }
    }

    fn report(&mut self) {
        let phase = self.run.phase_at(now());
        if self.run.phase != phase || self.last_report.elapsed() >= Duration::from_secs(60) {
            self.run.phase = phase;
            self.run.log("status");
            self.last_report = std::time::Instant::now();
        }
    }

    fn receive(&mut self, frame: Frame) -> R<()> {
        if self.cancel.is_none()
            || frame.room_id != self.run.room_id
            || frame.session_id != self.run.session_id
        {
            return Err(unavailable());
        }
        let contact = now();
        self.accept(frame.payload)?;
        if self.cancel.is_some() {
            self.run.last_contact_at = contact;
        }
        Ok(())
    }

    fn accept(&mut self, payload: Payload) -> R<()> {
        let (kind, event_id, occurred_at, nickname, viewer_id, text) = match payload {
            Payload::DouyinComments { callback } => {
                if !self.allowed.contains(&Kind::Chat) {
                    return Err(unavailable());
                }
                for comment in callback.comments()? {
                    self.accept(comment)?;
                    if self.cancel.is_none() {
                        break;
                    }
                }
                return Ok(());
            }
            Payload::Heartbeat => return Ok(()),
            Payload::Ended => {
                self.finish("ended");
                return Ok(());
            }
            Payload::Join {
                event_id,
                occurred_at,
                nickname,
                viewer_id,
            } => (Kind::Join, event_id, occurred_at, nickname, viewer_id, None),
            Payload::Chat {
                event_id,
                occurred_at,
                nickname,
                viewer_id,
                text,
            } => (
                Kind::Chat,
                event_id,
                occurred_at,
                nickname,
                viewer_id,
                Some(text),
            ),
        };
        if !self.allowed.contains(&kind)
            || !valid_id(&event_id)
            || occurred_at <= 0
            || nickname.len() > 512
            || viewer_id.as_deref().is_some_and(|v| !valid_id(v))
            || text
                .as_ref()
                .is_some_and(|s| s.trim().is_empty() || s.len() > 8192)
        {
            return Err(unavailable());
        }
        if occurred_at < self.run.started_at || self.seen.contains(&event_id) {
            return Ok(());
        }
        if self.seen.len() >= MAX_IDS {
            self.finish("limit");
            return Ok(());
        }
        self.seen.insert(event_id);
        let received_at = now();
        self.run.last_received_at = Some(received_at);
        self.run.event_count += 1;
        if kind == Kind::Chat {
            self.run.chat_count += 1;
        }
        // Retain the last 50 of each kind in arrival order. Evicting only
        // the oldest matching event keeps the newest 50 overall contiguous
        // for the combined tab and the smaller assistant input window.
        if self.run.events.iter().filter(|e| e.kind == kind).count() >= DISPLAY_LIMIT {
            if let Some(index) = self.run.events.iter().position(|e| e.kind == kind) {
                self.run.events.remove(index);
            }
        }
        self.run.events.push_back(Event {
            order: self.run.event_count,
            welcome_queued: false,
            kind,
            nickname,
            occurred_at,
            received_at,
            text,
        });
        Ok(())
    }
}

#[derive(Default)]
struct Lookup {
    checked: Option<(String, String)>,
}

#[derive(Default)]
pub struct Collector {
    monitor: monitor::Monitor,
    current: Mutex<Option<Current>>,
    // One live assistant per capture. A wake-up carries no audience data.
    interactions_changed: Notify,
    lookup: std::sync::Arc<tokio::sync::Mutex<Lookup>>,
}

// Narrow projection for the manually enabled assistant. Never forward the
// collector's room, session, browser state, viewer IDs or original event IDs.
#[derive(Serialize)]
pub(crate) struct Interaction {
    pub id: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub welcome_queued: bool,
    #[serde(rename = "type")]
    kind: Kind,
    viewer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

impl Run {
    pub(crate) fn position(&self) -> usize {
        self.event_count
    }
    // The source has already rejected duplicates and stale frames. Browser
    // polls and audience counters never create a welcome.
    fn arrivals_after(&self, after: usize) -> Option<(usize, Vec<&str>)> {
        let mut joins = self
            .events
            .iter()
            .rev()
            .take_while(|e| e.order > after)
            .filter(|e| e.kind == Kind::Join)
            .peekable();
        let last = joins.peek()?.order;
        let mut names: Vec<_> = joins.map(|event| event.nickname.as_str()).collect();
        names.reverse();
        Some((last, names))
    }
    pub(crate) fn permits_timer(&self) -> bool {
        // A verified "live" browser poll (including an empty one) or the
        // subscribed source's heartbeat keeps the room eligible. Never infer
        // that a stalled browser or a disconnected source is a quiet room.
        let limit = if self.browser {
            Duration::from_secs(5)
        } else {
            LOCAL_FRAME_TIMEOUT
        };
        self.stopped_at.is_none()
            && self.gap_since.is_none()
            && now().saturating_sub(self.last_contact_at) < limit.as_millis() as i64
    }
    pub(crate) fn interactions(&self, after: usize) -> Vec<Interaction> {
        // Backpressure uses a bounded recent snapshot. Do not catch up a long
        // backlog with extra calls or re-submit events covered by a prior batch.
        let count = self
            .event_count
            .saturating_sub(after)
            .min(self.events.len())
            .min(ASSISTANT_WINDOW);
        self.events
            .iter()
            .skip(self.events.len() - count)
            .enumerate()
            .map(|(i, event)| Interaction {
                id: format!("event-{}", self.event_count - count + i + 1),
                kind: event.kind,
                welcome_queued: event.welcome_queued,
                viewer: event.nickname.chars().take(40).collect(),
                text: event.text.as_deref().map(|s| s.chars().take(240).collect()),
            })
            .collect()
    }
}

impl Collector {
    pub(crate) async fn wait_for_interaction(&self) {
        self.interactions_changed.notified().await;
    }
    // Always lock collection before model state. A new subscription starts at
    // a precise boundary even when a stop or another event races the request.
    pub(crate) fn with_active<T>(&self, id: &str, f: impl FnOnce(&Run) -> R<T>) -> R<T> {
        let current = self.current.lock().map_err(|_| internal())?;
        let run = current
            .as_ref()
            .filter(|c| c.cancel.is_some() && c.run.run_id == id)
            .ok_or_else(conflict)?;
        f(&run.run)
    }
    fn running(&self) -> R<bool> {
        Ok(self
            .current
            .lock()
            .map_err(|_| internal())?
            .as_ref()
            .is_some_and(|c| c.cancel.is_some()))
    }
}

pub async fn status(State(app): State<App>) -> R<Json<Option<Run>>> {
    let current = app.collector.current.lock().map_err(|_| internal())?;
    Ok(Json(current.as_ref().map(|c| c.run.clone())))
}

fn conflict() -> Fault {
    Fault(StatusCode::CONFLICT, "采集任务或场次已变更，请重新检测")
}

enum Input {
    Local(Stream),
    #[cfg(unix)]
    Browser(Box<browser::Subscription>),
}

impl Input {
    async fn connect(report: &mut Detection, stream: Option<Stream>, expected: &str) -> R<Self> {
        if let Some(stream) = stream {
            if report.status != Status::Live || report.session_id.as_deref() != Some(expected) {
                return Err(conflict());
            }
            if report.capabilities.is_empty() {
                return Err(bad("没有授权的事件类型"));
            }
            return Ok(Self::Local(stream));
        }
        ensure_target(&report.room_id)?;
        #[cfg(unix)]
        if browser_enabled() {
            let subscription = browser::Subscription::connect(report, expected).await?;
            return Ok(Self::Browser(Box::new(subscription)));
        }
        Err(bad("未接入该房间的授权数据源"))
    }

    async fn subscribe(&mut self, run: &Run, allowed: &[Kind]) -> R<()> {
        let stream = match self {
            Self::Local(stream) => stream,
            #[cfg(unix)]
            Self::Browser(browser) => return browser.subscribe().await,
        };
        let subscribe = serde_json::json!({
            "op":"subscribe","room_id":run.room_id,"session_id":run.session_id,
            "capabilities":allowed,"since":run.started_at,
        });
        timeout(Duration::from_secs(2), async {
            send(stream, subscribe).await?;
            let ack: Frame = read_line(stream).await?;
            if ack.room_id != run.room_id
                || ack.session_id != run.session_id
                || !matches!(ack.payload, Payload::Heartbeat)
            {
                return Err(unavailable());
            }
            Ok(())
        })
        .await
        .map_err(|_| unavailable())?
    }

    async fn next(&mut self) -> Result<Vec<Frame>, &'static str> {
        match self {
            Self::Local(stream) => timeout(LOCAL_FRAME_TIMEOUT, read_line(stream))
                .await
                .map_err(|_| "disconnected")?
                .map(|frame| vec![frame])
                .map_err(|_| "disconnected"),
            #[cfg(unix)]
            Self::Browser(browser) => browser.next().await,
        }
    }

    fn stats(&self) -> Option<PageStats> {
        match self {
            Self::Local(_) => None,
            #[cfg(unix)]
            Self::Browser(browser) => browser.stats,
        }
    }

    async fn close(self) {
        #[cfg(unix)]
        if let Self::Browser(browser) = self {
            browser.close().await;
        }
    }
}

pub async fn start(State(app): State<App>, Json(req): Json<Start>) -> R<Json<Run>> {
    let collector = &app.collector;
    // A scheduled recheck and a manual click can coincide. Serialize them
    // and validate the new result instead of consuming a stale ticket.
    let mut lookup = timeout(Duration::from_secs(23), collector.lookup.lock())
        .await
        .map_err(|_| conflict())?;
    collector.permits_start(&req.room_id)?;
    if collector.running()? {
        return Err(conflict());
    }
    let (mut report, stream) = detect(req.room_id.clone()).await.inspect_err(|err| {
        collector.start_failed(&req.room_id, &req.session_id, None, err);
    })?;
    #[cfg(unix)]
    if stream.is_none()
        && browser_enabled()
        && !lookup
            .checked
            .as_ref()
            .is_some_and(|(room, session)| room == &report.room_id && session == &req.session_id)
    {
        return Err(conflict());
    }
    lookup.checked = None;
    let mut input = Input::connect(&mut report, stream, &req.session_id)
        .await
        .inspect_err(|err| {
            collector.start_failed(&req.room_id, &req.session_id, Some(&report), err);
        })?;
    let run = Run {
        viewer_count: report.viewer_count,
        room_id: report.room_id,
        session_id: req.session_id,
        run_id: id(),
        browser: report.browser,
        started_at: now(),
        stopped_at: None,
        stop_reason: None,
        last_received_at: None,
        last_contact_at: now(),
        gap_since: None,
        event_count: 0,
        chat_count: 0,
        phase: "waiting",
        page: None,
        events: VecDeque::new(),
    };
    if let Err(error) = input.subscribe(&run, &report.capabilities).await {
        collector.start_failed(&run.room_id, &run.session_id, None, &error);
        input.close().await;
        return Err(error);
    }
    let (cancel, closed) = oneshot::channel();
    let installed = {
        let mut slot = collector.current.lock().map_err(|_| internal())?;
        collector.room_started(&run.room_id).map(|()| {
            run.log("start");
            *slot = Some(Current {
                run: run.clone(),
                last_report: std::time::Instant::now(),
                allowed: report.capabilities,
                seen: HashSet::new(),
                cancel: Some(cancel),
            });
        })
    };
    if let Err(e) = installed {
        input.close().await;
        return Err(e);
    }
    tokio::spawn(collect(app.clone(), run.run_id.clone(), input, closed));
    Ok(Json(run))
}

async fn collect(app: App, run_id: String, mut input: Input, mut closed: oneshot::Receiver<()>) {
    loop {
        let incoming = tokio::select! {
            biased;
            _ = &mut closed => break,
            frames = input.next() => frames,
        };
        let Ok(mut guard) = app.collector.current.lock() else {
            break;
        };
        let Some(current) = guard
            .as_mut()
            .filter(|c| c.run.run_id == run_id && c.cancel.is_some())
        else {
            break;
        };
        let before = current.run.position();
        match incoming {
            Ok(frames) => {
                current.run.page = input.stats();
                if let Some(count) = current.run.page.and_then(|p| p.viewer_count) {
                    current.run.viewer_count = Some(count);
                }
                if frames.is_empty() {
                    current.run.last_contact_at = now();
                }
                for frame in frames {
                    if current.receive(frame).is_err() {
                        current.finish("invalid");
                        break;
                    }
                    if current.cancel.is_none() {
                        break;
                    }
                }
            }
            Err(reason) => current.finish(reason),
        }
        if current.cancel.is_none() {
            app.collector
                .room_stopped(current.run.stop_reason.unwrap_or("disconnected"));
            app.models.collection_ended(&run_id);
            break;
        }
        if current.run.position() != before {
            if let Some((order, names)) = current.run.arrivals_after(before) {
                if app.models.viewer_arrived(&run_id, order, &names) {
                    for event in current
                        .run
                        .events
                        .iter_mut()
                        .rev()
                        .take_while(|e| e.order > before)
                    {
                        event.welcome_queued = event.kind == Kind::Join;
                    }
                }
            }
            app.collector.interactions_changed.notify_one();
        }
        current.report();
    }
    input.close().await;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    run_id: String,
}

pub async fn stop(State(app): State<App>, Json(stop): Json<Stop>) -> R<Json<Run>> {
    let mut guard = app.collector.current.lock().map_err(|_| internal())?;
    let current = guard
        .as_mut()
        .filter(|c| c.run.run_id == stop.run_id)
        .ok_or_else(conflict)?;
    current.finish("manual");
    app.collector.room_stopped("manual");
    app.models.collection_ended(&stop.run_id);
    Ok(Json(current.run.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_unknown_or_incomplete_inputs() {
        for kind in ["like", "gift", "join", "chat"] {
            let input = serde_json::json!({"room_id":"", "session_id":"", "kind":kind});
            assert!(serde_json::from_value::<Frame>(input).is_err());
        }
        assert!(serde_json::from_str::<Frame>("{}").is_err());
        assert!(!valid_room(""));
        assert!(!valid_room("https://invalid"));
    }

    pub(super) fn test_run(time: i64) -> Run {
        Run {
            viewer_count: None,
            room_id: id(),
            session_id: id(),
            run_id: id(),
            browser: false,
            started_at: time,
            stopped_at: None,
            stop_reason: None,
            last_received_at: None,
            last_contact_at: time,
            gap_since: None,
            event_count: 0,
            chat_count: 0,
            phase: "waiting",
            page: None,
            events: VecDeque::new(),
        }
    }

    #[test]
    fn assistant_receives_only_bounded_new_events_without_source_identifiers() {
        let mut run = test_run(1000);
        run.event_count = 150;
        for i in 50..150 {
            run.events.push_back(Event {
                order: i + 1,
                welcome_queued: false,
                kind: if i == 148 { Kind::Join } else { Kind::Chat },
                nickname: "示".repeat(45),
                occurred_at: 1000,
                received_at: 1000,
                text: (i != 148).then(|| "文".repeat(300)),
            })
        }
        let (last, names) = run.arrivals_after(148).unwrap();
        assert_eq!(last, 149);
        assert_eq!(names, vec!["示".repeat(45)]);
        assert_eq!(run.arrivals_after(149), None);
        assert_eq!(run.arrivals_after(150), None);
        let rows = run.interactions(148);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "event-149");
        assert_eq!(rows[1].id, "event-150");
        assert_eq!(rows[1].viewer.chars().count(), 40);
        assert_eq!(rows[1].text.as_ref().unwrap().chars().count(), 240);
        let value = serde_json::to_value(&rows).unwrap();
        assert_eq!(value[0]["type"], "join");
        assert!(value[0].get("text").is_none());
        assert_eq!(value[1]["type"], "chat");
        assert_eq!(value[1].as_object().unwrap().len(), 4);
        assert!(!value.to_string().contains(&run.room_id));
        assert!(!value.to_string().contains(&run.session_id));
        assert!(run.interactions(150).is_empty());
        assert_eq!(run.interactions(0).len(), ASSISTANT_WINDOW);
    }

    #[test]
    fn recent_events_are_bounded_per_kind_without_gaps_in_the_model_window() {
        let started = now();
        let (cancel, _rx) = oneshot::channel();
        let mut current = Current {
            run: test_run(started),
            last_report: std::time::Instant::now(),
            allowed: vec![Kind::Join, Kind::Chat],
            seen: HashSet::new(),
            cancel: Some(cancel),
        };
        for i in 0..200 {
            let payload = if i < 70 {
                Payload::Join {
                    event_id: id(),
                    occurred_at: started,
                    nickname: i.to_string(),
                    viewer_id: None,
                }
            } else {
                Payload::Chat {
                    event_id: id(),
                    occurred_at: started,
                    nickname: i.to_string(),
                    viewer_id: None,
                    text: i.to_string(),
                }
            };
            current.accept(payload).unwrap();
        }
        let events = &current.run.events;
        assert_eq!(events.len(), 100);
        assert_eq!(
            (
                events[0].order,
                events[49].order,
                events[50].order,
                events[99].order
            ),
            (21, 70, 151, 200)
        );
        let rows = current.run.interactions(0);
        assert_eq!(rows.len(), ASSISTANT_WINDOW);
        assert_eq!(rows.first().unwrap().id, "event-177");
        assert_eq!(rows.last().unwrap().id, "event-200");
        current.finish("manual");
        assert!(current.run.events.is_empty());
    }

    #[test]
    fn guest_login_ends_run_and_preserves_gap() {
        let started = now();
        let (cancel, mut stopped) = oneshot::channel();
        let mut current = Current {
            run: Run {
                browser: true,
                ..test_run(started)
            },
            last_report: std::time::Instant::now(),
            allowed: vec![Kind::Chat],
            seen: HashSet::new(),
            cancel: Some(cancel),
        };
        current
            .accept(Payload::Chat {
                event_id: id(),
                occurred_at: started,
                nickname: "模拟".into(),
                viewer_id: None,
                text: "模拟聊天".into(),
            })
            .unwrap();
        let last = current.run.last_received_at;
        let contact = now();
        current.run.last_contact_at = contact;
        current.finish("login_required");
        assert!(stopped.try_recv().is_ok());
        assert_eq!(current.run.phase, "stopped");
        assert_eq!(current.run.stop_reason, Some("login_required"));
        assert_eq!(current.run.gap_since, Some(contact));
        assert!(last.is_some() && current.run.last_received_at == last);
        assert_eq!(current.run.event_count, 1);
        assert!(current.run.events.is_empty() && current.seen.is_empty());
    }

    #[test]
    fn quiet_timer_requires_a_current_source_and_no_gap() {
        let mut run = test_run(now());
        assert!(run.permits_timer());
        run.last_contact_at -= 46_000;
        assert!(!run.permits_timer());
        run.browser = true;
        run.last_contact_at = now() - 6_000;
        assert!(!run.permits_timer());
        run.last_contact_at = now();
        assert!(run.permits_timer());
        assert_eq!(run.position(), 0);
        run.gap_since = Some(now());
        assert!(!run.permits_timer());
        run.gap_since = None;
        run.stopped_at = Some(now());
        assert!(!run.permits_timer());
    }

    #[cfg(unix)]
    impl Collector {
        pub(crate) fn fixture_room(&self, run_id: &str, with_events: bool) {
            let mut slot = self.current.lock().unwrap();
            let current = slot.get_or_insert_with(|| {
                let mut run = test_run(now());
                run.run_id = run_id.to_owned();
                Current {
                    run,
                    last_report: std::time::Instant::now(),
                    allowed: vec![Kind::Join, Kind::Chat],
                    seen: HashSet::new(),
                    cancel: Some(oneshot::channel().0),
                }
            });
            assert_eq!(current.run.run_id, run_id);
            if with_events {
                current
                    .accept(Payload::Join {
                        event_id: id(),
                        occurred_at: now(),
                        nickname: "模拟".into(),
                        viewer_id: None,
                    })
                    .unwrap();
                current
                    .accept(Payload::Chat {
                        event_id: id(),
                        occurred_at: now(),
                        nickname: "模拟".into(),
                        viewer_id: None,
                        text: "模拟聊天".into(),
                    })
                    .unwrap();
                self.interactions_changed.notify_one();
            }
        }
    }

    #[test]
    fn empty_browser_heartbeats_never_count_as_interactions() {
        let mut run = test_run(0);
        run.browser = true;
        run.page = Some(PageStats::default());
        run.last_contact_at = 11_999;
        assert_eq!(run.phase_at(11_999), "waiting");
        run.viewer_count = Some(50);
        assert_eq!(run.arrivals_after(0), None);
        run.last_contact_at = 12_000;
        assert_eq!(run.phase_at(12_000), "empty_panel");
        run.page.as_mut().unwrap().input_present = true;
        assert_eq!(run.phase_at(12_000), "waiting");
        run.page.as_mut().unwrap().dom_changes = 3;
        run.page.as_mut().unwrap().text_changes = 2;
        assert_eq!(run.phase_at(12_000), "unrecognized");
        run.page.as_mut().unwrap().candidate_rows = 1;
        run.page.as_mut().unwrap().unmatched_rows = 1;
        assert_eq!(run.phase_at(12_000), "no_match");
        assert_eq!(run.event_count, 0);
        run.event_count = 1;
        assert_eq!(run.phase_at(12_000), "receiving");
        run.stopped_at = Some(12_001);
        assert_eq!(run.phase_at(12_001), "stopped");
    }

    #[test]
    fn empty_responses_require_repeated_evidence_and_no_interactions() {
        let mut run = test_run(0);
        run.browser = true;
        run.page = Some(PageStats {
            empty_polls: 2,
            ..PageStats::default()
        });
        assert_eq!(run.phase_at(12_000), "empty_panel");
        run.page.as_mut().unwrap().empty_polls = 3;
        assert_eq!(run.phase_at(11_999), "waiting");
        assert_eq!(run.phase_at(12_000), "empty_responses");
        run.page.as_mut().unwrap().polls_with_body = 1;
        assert_eq!(run.phase_at(12_000), "empty_panel");
        run.page.as_mut().unwrap().polls_with_body = 0;
        run.page.as_mut().unwrap().visible_rows = 1;
        assert_eq!(run.phase_at(12_000), "waiting");
        run.page.as_mut().unwrap().visible_rows = 0;
        run.page.as_mut().unwrap().dom_changes = 1;
        run.page.as_mut().unwrap().text_changes = 1;
        assert_eq!(run.phase_at(12_000), "unrecognized");
        run.event_count = 1;
        assert_eq!(run.phase_at(12_000), "receiving");
    }

    #[test]
    fn scoped_callback_requires_permission_and_stop_forgets_content() {
        let event = id();
        let time = now();
        let run = test_run(time);
        let room = run.room_id.clone();
        let session = run.session_id.clone();
        let (tx, _rx) = oneshot::channel();
        let mut current = Current {
            last_report: std::time::Instant::now(),
            run,
            allowed: vec![Kind::Join],
            seen: HashSet::new(),
            cancel: Some(tx),
        };
        // Schema-only test. No platform call, database or control panel.
        let packet = |session_id: &str| -> Frame {
            serde_json::from_value(serde_json::json!({
                "room_id": room, "session_id": session_id,
                "kind": "douyin_comments",
                "callback": {
                    "type": "event", "eventName": "OPEN_LIVE_DATA",
                    "params": {"payload":[
                        {"msg_type":1, "msg_type_str":"live_like"},
                        {"msg_type":2, "msg_type_str":"live_comment",
                         "msg_id":event, "timestamp":time, "nickname":"", "content":id()}
                    ]}
                }
            }))
            .unwrap()
        };
        assert!(current.receive(packet(&session)).is_err());
        current.allowed = vec![Kind::Chat];
        assert!(current.receive(packet(&id())).is_err());
        assert_eq!(current.run.event_count, 0);
        current.receive(packet(&session)).unwrap();
        current.receive(packet(&session)).unwrap();
        assert_eq!(current.run.event_count, 1);
        assert_eq!(current.run.events.len(), 1);
        current.finish("disconnected");
        assert!(current.run.events.is_empty() && current.seen.is_empty());
        assert!(current.run.gap_since.is_some());
        assert!(current.receive(packet(&session)).is_err());
    }

    #[tokio::test]
    async fn rejects_partial_and_oversize_lines() {
        use tokio::io::AsyncWriteExt;
        for bytes in [b"{}".to_vec(), vec![b'x'; MAX_LINE as usize]] {
            let (mut tx, rx) = tokio::io::duplex(MAX_LINE as usize);
            tx.write_all(&bytes).await.unwrap();
            drop(tx);
            assert!(read_line::<serde_json::Value>(&mut BufReader::new(rx))
                .await
                .is_err());
        }
    }
}
