//! A dedicated, receive-only SRT address for OBS. FFmpeg tees the encoded
//! packets before HLS segmentation. No player can apply backpressure to it.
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
type Packet = (Instant, Bytes);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Endpoint {
    #[default]
    Disabled,
    Invalid,
    Listen(SocketAddr),
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum State {
    Disabled,
    Unavailable,
    Off,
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

    pub(super) fn snapshot(self, active: bool, state: Option<State>) -> (Value, bool) {
        let (url, state) = match self {
            Self::Listen(addr) => (
                Some(format!(
                    "srt://{addr}?mode=caller&latency={}",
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

    // This handle belongs to exactly one encoder run. Dropping it ends
    // the listener and all clients, including during a canvas restart.
    pub(super) fn start(self, dir: &Path, status: watch::Sender<State>) -> Option<JoinSet<()>> {
        let Self::Listen(addr) = self else {
            return None;
        };
        let Ok(input) = UnixListener::bind(dir.join("srt.sock")) else {
            status.send_replace(State::Failed);
            return None;
        };
        let mut tasks = JoinSet::new();
        tasks.spawn(async move {
            if let Ok(Ok((pipe, _))) = timeout(super::STARTUP, input.accept()).await {
                // Always drain the tee, even with no subscribers or a busy UDP port.
                let (tx, _) = broadcast::channel(512);
                tokio::select! {
                    _ = forward(pipe, &tx) => {},
                    _ = listen(addr, &tx, &status) => {},
                }
            }
            status.send_replace(State::Failed);
        });
        Some(tasks)
    }
}

// Unix streams may split a TS packet at any byte. Send complete packets
// promptly, in groups of at most seven, without waiting to fill a group.
async fn forward(
    mut pipe: impl AsyncRead + Unpin,
    tx: &broadcast::Sender<Packet>,
) -> std::io::Result<()> {
    let mut buf = vec![0u8; PAYLOAD * 16];
    let mut tail = 0;
    loop {
        let n = pipe.read(&mut buf[tail..]).await?;
        if n == 0 {
            return Ok(());
        }
        let total = tail + n;
        tail = total % TS;
        let ready = total - tail;
        if tx.receiver_count() > 0 {
            let now = Instant::now();
            for data in buf[..ready].chunks(PAYLOAD) {
                let _ = tx.send((now, Bytes::copy_from_slice(data)));
            }
        }
        buf.copy_within(ready..total, 0);
    }
}

async fn listen(addr: SocketAddr, tx: &broadcast::Sender<Packet>, status: &watch::Sender<State>) {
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
                    let refusal = if !trusted(req.remote().ip()) {
                        Some(ServerRejectReason::Forbidden)
                    } else if peers.len() >= CLIENTS {
                        Some(ServerRejectReason::Overload)
                    } else { None };
                    if let Some(reason) = refusal {
                        let _ = req.reject(RejectReason::Server(reason)).await;
                        continue;
                    }
                    if let Ok(Ok(socket)) = timeout(Duration::from_secs(2), req.accept(None)).await {
                        // Subscribe after the handshake. No backlog or old utterance on reconnect.
                        peers.spawn(send_live(socket, tx.subscribe()));
                        status.send_replace(State::Connected);
                    }
                }
                _ = peers.join_next(), if !peers.is_empty() => {
                    if peers.is_empty() { status.send_replace(State::Listening); }
                }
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

async fn send_live(mut socket: SrtSocket, mut rx: broadcast::Receiver<Packet>) {
    let mut join = JoinPoint::default();
    loop {
        // Only an outgoing feed is supported. An overrun drops this
        // subscriber without slowing down the encoder or other subscribers.
        let Ok((time, data)) = (tokio::select! {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let (live, connected) = value.snapshot(true, Some(State::Connected));
        assert!(connected);
        assert_eq!(
            live["url"],
            "srt://10.0.0.5:9001?mode=caller&latency=200000"
        );
        let (off, connected) = value.snapshot(false, Some(State::Connected));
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
        while let Ok((_, chunk)) = rx.try_recv() {
            assert!(chunk.len() <= PAYLOAD && chunk.len().is_multiple_of(TS));
            received.extend_from_slice(&chunk);
        }
        assert_eq!(received, data);
        drop(rx);
        forward(data.as_slice(), &tx).await.unwrap();
        assert!(tx.is_empty());
    }
}
