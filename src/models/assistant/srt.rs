//! A private, receive-only SRT listener routes OBS callers by stream ID.
//! Each encoder tees its own packets before HLS segmentation.
use crate::App;
use axum::body::Bytes;
use futures::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use srt_tokio::{
    access::{RejectReason, ServerRejectReason},
    SrtListener, SrtSocket,
};
use std::{
    env,
    net::{IpAddr, SocketAddr, UdpSocket},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    net::UnixListener,
    sync::{broadcast, watch},
    task::JoinSet,
    time::{sleep, timeout},
};

const LATENCY: Duration = Duration::from_millis(200);
const TS: usize = 188;
const PAYLOAD: usize = TS * 7;
const CLIENTS: usize = 2;
#[derive(Clone)]
struct Packet {
    time: Instant,
    data: Bytes,
    // Packet offset and first sample of the next AAC payload.
    audio: Option<(usize, u64)>,
}

// The local MPEG-TS mux uses PID 0x101 for 48 kHz AAC. Only a subsequent
// audio PES proves that all bytes of the preceding payload have gone out.
// Follow PTS even while no one is connected. One payload may contain several
// access units, especially during silence.
#[derive(Default)]
struct AudioTimeline {
    previous: Option<u64>,
    ticks: u64,
}

impl AudioTimeline {
    fn observe(&mut self, packet: &[u8; TS]) -> Option<u64> {
        if packet[0] != 0x47 || packet[1] & 0xdf != 0x41 || packet[2] != 1 || packet[3] & 0x10 == 0
        {
            return None;
        }
        let extra = if packet[3] & 0x20 == 0 {
            0
        } else {
            usize::from(packet[4]) + 1
        };
        let pes = packet.get(4 + extra..)?;
        if pes.len() < 14 || pes[..4] != [0, 0, 1, 0xc0] || pes[7] & 0x80 == 0 || pes[8] < 5 {
            return None;
        }
        let b = &pes[9..14];
        if b[0] & b[2] & b[4] & 1 == 0 {
            return None;
        }
        let pts = (u64::from(b[0] & 14) << 29)
            | (u64::from(b[1]) << 22)
            | (u64::from(b[2] >> 1) << 15)
            | (u64::from(b[3]) << 7)
            | u64::from(b[4] >> 1);
        if let Some(last) = self.previous {
            let step = pts.wrapping_sub(last) & ((1u64 << 33) - 1);
            // Never let a backwards or malformed stamp open a future cue.
            if step > 90_000 * 5 {
                return None;
            }
            self.ticks += step;
        }
        self.previous = Some(pts);
        // 90 kHz PTS to 48 kHz input samples, excluding AAC's priming frame.
        Some((self.ticks * 8 / 15).saturating_sub(1024))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Endpoint {
    #[default]
    Disabled,
    Invalid,
    Listen(SocketAddr),
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum State {
    Disabled,
    Unavailable,
    Off,
    #[default]
    Starting,
    Listening,
    Connected,
    BindFailed,
    Failed,
}

fn trusted(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

// An HTTP reverse proxy need not forward UDP. Advertise the actual LAN
// interface, never the browser's Host header or a wildcard address.
fn local_ip(host: IpAddr) -> Option<IpAddr> {
    if !host.is_unspecified() {
        return Some(host);
    }
    // UDP connect selects the route without sending a datagram.
    let socket = UdpSocket::bind((host, 0)).ok()?;
    let destination = if host.is_ipv4() {
        "192.0.2.1:9"
    } else {
        "[2001:db8::1]:9"
    };
    socket.connect(destination).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

impl Endpoint {
    pub(super) fn from_env(web: SocketAddr) -> Self {
        Self::resolve(web, env::var("LIVE_HELPER_SRT_BIND").ok().as_deref())
    }

    fn resolve(web: SocketAddr, setting: Option<&str>) -> Self {
        let host = web.ip();
        let addr = match setting.map(str::trim) {
            Some("off") => return Self::Disabled,
            // Use the bound TCP port, including when the OS assigned it for --port 0.
            None | Some("") => local_ip(host).map(|ip| SocketAddr::new(ip, web.port())),
            Some(value) => value.parse::<SocketAddr>().ok(),
        };
        match addr {
            Some(a)
                if a.port() != 0
                    && trusted(a.ip())
                    && (host.is_unspecified() || host == a.ip()) =>
            {
                Self::Listen(a)
            }
            _ => Self::Invalid,
        }
    }

    fn snapshot(self, active: bool, state: Option<State>, stream_id: &str) -> (Value, bool) {
        let suffix = if stream_id.is_empty() {
            String::new()
        } else {
            format!("&streamid={stream_id}")
        };
        let (url, state) = match self {
            Self::Listen(addr) => (
                Some(format!(
                    "srt://{addr}?mode=caller&latency={}{suffix}",
                    LATENCY.as_micros()
                )),
                if active {
                    state.unwrap_or(State::Starting)
                } else {
                    State::Off
                },
            ),
            Self::Disabled => (None, State::Disabled),
            Self::Invalid => (None, State::Unavailable),
        };
        let connected = state == State::Connected;
        (
            json!({"url":url, "status":state, "connected":connected}),
            connected,
        )
    }
}

// One UDP socket per service. Adding or restarting one encoder must not
// tear down a connected OBS source on the other canvas.
#[derive(Clone, Default)]
pub(super) struct Relay {
    endpoint: Endpoint,
    power: watch::Sender<bool>,
    status: watch::Sender<State>,
}

impl Relay {
    pub(super) fn new(web: SocketAddr) -> Self {
        Self {
            endpoint: Endpoint::from_env(web),
            ..Self::default()
        }
    }

    pub(super) fn set_active(&self, active: bool) {
        self.power.send_if_modified(|current| {
            if *current == active {
                return false;
            }
            *current = active;
            true
        });
    }

    pub(super) fn snapshot(
        &self,
        enabled: bool,
        job: Option<&super::Job>,
        stream_id: &str,
    ) -> (Value, bool) {
        let state = job.filter(|j| j.ready).map(|j| match &j.srt {
            None => State::Failed,
            Some(src) if src.task.is_finished() => State::Failed,
            Some(src) if src.tx.receiver_count() > 0 => State::Connected,
            Some(_) => *self.status.borrow(),
        });
        self.endpoint.snapshot(enabled, state, stream_id)
    }

    pub(super) async fn serve(&self, app: &App) {
        let Endpoint::Listen(addr) = self.endpoint else {
            return;
        };
        let mut power = self.power.subscribe();
        loop {
            self.status.send_replace(State::Starting);
            let active = *power.borrow_and_update();
            if !active {
                if power.changed().await.is_err() {
                    return;
                }
                continue;
            }
            tokio::select! {
                _ = power.changed() => {},
                _ = listen(addr, app, &self.status) => sleep(Duration::from_secs(1)).await,
            }
        }
    }

    pub(super) fn input(&self, dir: &Path) -> Option<Input> {
        if !matches!(self.endpoint, Endpoint::Listen(_)) {
            return None;
        }
        let input = UnixListener::bind(dir.join("srt.sock")).ok()?;
        let (tx, _) = broadcast::channel(512);
        let sender = tx.clone();
        let task = tokio::spawn(async move {
            if let Ok(Ok((pipe, _))) = timeout(super::STARTUP, input.accept()).await {
                // Drain the tee even with no subscribers or a busy UDP port.
                let _ = forward(pipe, &sender).await;
            }
        });
        Some(Input {
            tx,
            task,
            sent: Arc::default(),
        })
    }
}

pub(super) struct Input {
    sent: Arc<AtomicU64>,
    tx: broadcast::Sender<Packet>,
    task: tokio::task::JoinHandle<()>,
}

pub(super) struct Delivery(Arc<AtomicU64>);

impl Delivery {
    pub(super) fn covers(&self, first: u64) -> bool {
        self.0.load(Ordering::Acquire) > first
    }
}

impl Input {
    pub(super) fn delivery(&self) -> Option<Delivery> {
        // Freeze the route for this utterance. Losing a caller cannot
        // suddenly qualify a queued line for the HLS-only fallback.
        (self.tx.receiver_count() > 0 && !self.task.is_finished())
            .then(|| Delivery(self.sent.clone()))
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Route {
    packets: broadcast::Sender<Packet>,
    sent: Arc<AtomicU64>,
}

fn route(app: &App, name: &str) -> Result<Route, ServerRejectReason> {
    let state = app
        .models
        .inner
        .lock()
        .map_err(|_| ServerRejectReason::Forbidden)?;
    let input = state
        .pets
        .view_for(name)
        .and_then(|view| state.stream.tracks[view].job.as_ref())
        .and_then(|job| job.srt.as_ref())
        .filter(|source| !source.task.is_finished())
        .ok_or(ServerRejectReason::Forbidden)?;
    if input.tx.receiver_count() >= CLIENTS {
        return Err(ServerRejectReason::Overload);
    }
    Ok(Route {
        packets: input.tx.clone(),
        sent: input.sent.clone(),
    })
}

// Unix streams may split a TS packet at any byte. Send complete packets
// promptly, in groups of at most seven, without waiting to fill a group.
async fn forward(
    mut pipe: impl AsyncRead + Unpin,
    tx: &broadcast::Sender<Packet>,
) -> std::io::Result<()> {
    let mut buf = vec![0u8; PAYLOAD * 16];
    let mut tail = 0;
    let mut timeline = AudioTimeline::default();
    loop {
        let n = pipe.read(&mut buf[tail..]).await?;
        if n == 0 {
            return Ok(());
        }
        let total = tail + n;
        tail = total % TS;
        let ready = total - tail;
        let now = Instant::now();
        for data in buf[..ready].chunks(PAYLOAD) {
            let mut audio = None;
            for (index, ts) in data.as_chunks::<TS>().0.iter().enumerate() {
                if let Some(end) = timeline.observe(ts) {
                    audio = Some((index * TS, end));
                }
            }
            if tx.receiver_count() > 0 {
                let _ = tx.send(Packet {
                    time: now,
                    data: Bytes::copy_from_slice(data),
                    audio,
                });
            }
        }
        buf.copy_within(ready..total, 0);
    }
}

async fn listen(addr: SocketAddr, app: &App, status: &watch::Sender<State>) {
    loop {
        let Ok((_listener, mut incoming)) =
            SrtListener::builder().latency(LATENCY).bind(addr).await
        else {
            status.send_replace(State::BindFailed);
            sleep(Duration::from_secs(3)).await;
            continue;
        };
        let mut peers = JoinSet::new();
        status.send_replace(State::Listening);
        loop {
            tokio::select! {
                req = incoming.incoming().next() => {
                    let Some(req) = req else { return };
                    let route = if trusted(req.remote().ip()) {
                        route(app, req.stream_id().map_or("", |id| &**id))
                    } else {
                        Err(ServerRejectReason::Forbidden)
                    };
                    match route {
                        Err(reason) => { let _ = req.reject(RejectReason::Server(reason)).await; }
                        Ok(tx) => {
                            if let Ok(Ok(socket)) = timeout(Duration::from_secs(2), req.accept(None)).await {
                                // Never send a backlog on reconnect.
                                peers.spawn(send_live(socket, tx.packets.subscribe(), tx.sent));
                            }
                        }
                    }
                }
                _ = peers.join_next(), if !peers.is_empty() => {}
            }
        }
    }
}

// This output has exactly one H.264 video PID and one program. Hold only
// the most recent PAT and PMT until we can start on a random-access video
// packet. Do not send the previous GOP or its audio to a newly joined OBS.
#[derive(Default)]
struct JoinPoint {
    tables: Vec<u8>,
    ready: bool,
}

impl JoinPoint {
    fn start(&mut self, data: &Bytes) -> Option<usize> {
        if self.ready {
            return Some(0);
        }
        let (packets, _) = data.as_chunks::<TS>();
        for (i, p) in packets.iter().enumerate() {
            if p[0] != 0x47 || p[1] & 0x40 == 0 {
                continue;
            }
            let pid = u16::from_be_bytes([p[1] & 0x1f, p[2]]);
            match pid {
                0 => {
                    self.tables.clear();
                    self.tables.extend_from_slice(p);
                }
                0x1000 if self.tables.len() == TS => self.tables.extend_from_slice(p),
                0x100
                    if self.tables.len() == 2 * TS
                        && p[3] & 0x20 != 0
                        && p[4] > 0
                        && p[5] & 0x40 != 0 =>
                {
                    self.ready = true;
                    return Some(i * TS);
                }
                _ => {}
            }
        }
        None
    }
}

async fn send_live(
    mut socket: SrtSocket,
    mut rx: broadcast::Receiver<Packet>,
    sent: Arc<AtomicU64>,
) {
    let mut join = JoinPoint::default();
    loop {
        // Only an outgoing feed is supported. An overrun drops this
        // subscriber without slowing down the encoder or other subscribers.
        let Ok(Packet { time, data, audio }) = (tokio::select! {
            _ = socket.next() => return,
            packet = rx.recv() => packet,
        }) else {
            return;
        };
        let Some(offset) = join.start(&data) else {
            continue;
        };
        let Some(remaining) = LATENCY.checked_sub(time.elapsed()) else {
            return;
        };
        let write = async {
            if !join.tables.is_empty() {
                let tables = Bytes::from(std::mem::take(&mut join.tables));
                socket.send((time, tables)).await?;
            }
            socket.send((time, data.slice(offset..))).await
        };
        if !matches!(timeout(remaining, write).await, Ok(Ok(()))) {
            return;
        }
        // Joining a stream skips everything before the first keyframe.
        // A queued or failed write must never be reported as a push.
        if let Some((_, end)) = audio.filter(|(at, _)| *at >= offset) {
            sent.fetch_max(end, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aac_send_clock_handles_priming_wrap_and_empty_packets() {
        let audio = |pts: u64| {
            let mut p = [0; TS];
            p[..15].copy_from_slice(&[
                0x47, 0x41, 1, 0x30, 1, 0, 0, 0, 1, 0xc0, 0, 0, 0x80, 0x80, 5,
            ]);
            p[15..20].copy_from_slice(&[
                0x21 | ((pts >> 29) as u8 & 14),
                (pts >> 22) as u8,
                ((pts >> 14) as u8 & 0xfe) | 1,
                (pts >> 7) as u8,
                (pts as u8) << 1 | 1,
            ]);
            p
        };
        let mut clock = AudioTimeline::default();
        assert_eq!(clock.observe(&audio((1u64 << 33) - 1920)), Some(0));
        assert_eq!(clock.observe(&audio(0)), Some(0));
        assert_eq!(clock.observe(&[0; TS]), None);
        let mut video = audio(1920);
        video[2] = 0;
        assert_eq!(clock.observe(&video), None);
        let mut invalid = audio(1920);
        invalid[4] = 255;
        assert_eq!(clock.observe(&invalid), None);
        assert_eq!(clock.observe(&audio(1920)), Some(1024));
        assert_eq!(clock.observe(&audio(0)), None);
        assert_eq!(clock.observe(&audio(1920 * 5)), Some(5120));
    }

    #[tokio::test]
    async fn disconnect_cannot_acknowledge_an_unsent_line() {
        let (tx, rx) = broadcast::channel(4);
        let input = Input {
            sent: Arc::default(),
            tx,
            task: tokio::spawn(std::future::pending()),
        };
        let delivery = input.delivery().unwrap();
        input.sent.store(1200, Ordering::Release);
        assert!(delivery.covers(1199));
        assert!(!delivery.covers(1200));
        drop(rx);
        assert!(input.delivery().is_none());
        assert!(!delivery.covers(1200));
    }

    #[test]
    fn endpoint_is_private_and_never_widens_a_loopback_server() {
        let local = SocketAddr::from(([127, 0, 0, 1], 7860));
        let lan = SocketAddr::from(([192, 168, 1, 6], 18321));
        let any = SocketAddr::from(([0; 4], 7860));
        assert_eq!(Endpoint::resolve(lan, None), Endpoint::Listen(lan));
        assert_eq!(Endpoint::resolve(local, Some(" ")), Endpoint::Listen(local));
        assert_eq!(
            Endpoint::resolve(lan, Some("192.168.1.6:9010")),
            Endpoint::Listen(SocketAddr::new(lan.ip(), 9010))
        );
        assert_eq!(Endpoint::resolve(local, Some("off")), Endpoint::Disabled);
        assert_eq!(
            Endpoint::resolve(local, Some("192.168.1.6:9010")),
            Endpoint::Invalid
        );
        for setting in [
            "0.0.0.0:9000",
            "192.168.1.6:0",
            "example.org:9000",
            "203.0.113.6:9000",
            "[::]:9000",
            "[::ffff:203.0.113.6]:9000",
        ] {
            assert_eq!(Endpoint::resolve(any, Some(setting)), Endpoint::Invalid);
        }
        let value = Endpoint::resolve(any, Some("10.0.0.5:9001"));
        let (live, connected) = value.snapshot(true, Some(State::Connected), "");
        assert!(connected);
        assert_eq!(
            live["url"],
            "srt://10.0.0.5:9001?mode=caller&latency=200000"
        );
        let (off, connected) = value.snapshot(false, Some(State::Connected), "");
        assert!(!connected);
        assert_eq!(off["status"], "off");
    }

    #[test]
    fn join_waits_for_the_next_video_keyframe_and_keeps_only_tables() {
        let packet = |pid: u16, random: bool| {
            let mut p = [0; TS];
            let [hi, lo] = pid.to_be_bytes();
            p[..6].copy_from_slice(&[0x47, 0x40 | hi, lo, 0x30, 1, if random { 0x40 } else { 0 }]);
            p
        };
        let pat = packet(0, false);
        let pmt = packet(0x1000, false);
        let key = packet(0x100, true);
        let delta = packet(0x100, false);
        let audio = packet(0x101, true);
        let mut start = JoinPoint::default();
        assert_eq!(start.start(&Bytes::copy_from_slice(&key)), None);
        assert_eq!(
            start.start(&Bytes::from([pat, pmt, delta, audio].concat())),
            None
        );
        assert_eq!(start.start(&Bytes::from([audio, key].concat())), Some(TS));
        assert_eq!(start.tables, [pat, pmt].concat());
        assert_eq!(start.start(&Bytes::copy_from_slice(&delta)), Some(0));
    }

    #[tokio::test]
    async fn forwards_without_clients_and_carries_partial_transport_packets() {
        use tokio::io::AsyncWriteExt;
        let (mut src, dst) = tokio::io::duplex(TS * 2);
        let (tx, _) = broadcast::channel(32);
        let mut rx = tx.subscribe();
        let data: Vec<u8> = (0..TS * 20).map(|n| n as u8).collect();
        let write = async {
            for chunk in data.chunks(193) {
                src.write_all(chunk).await.unwrap();
            }
            drop(src);
        };
        let (result, ()) = tokio::join!(forward(dst, &tx), write);
        result.unwrap();
        let mut received = Vec::new();
        while let Ok(Packet { data: chunk, .. }) = rx.try_recv() {
            assert!(chunk.len() <= PAYLOAD && chunk.len().is_multiple_of(TS));
            received.extend_from_slice(&chunk);
        }
        assert_eq!(received, data);
        drop(rx);
        forward(data.as_slice(), &tx).await.unwrap();
        assert!(tx.is_empty());
    }
}
