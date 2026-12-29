//! Optional OBS return feed. No microphone, media files or frame routes.
//! A bounded raw frame stays on the server. Only eligible live turns encode it.
use super::{bad, Runtime, R};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    net::SocketAddrV4,
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::watch,
    task::JoinHandle,
    time::{sleep, timeout},
};

const FRESH: Duration = Duration::from_secs(3);
const MAX_JPEG: usize = 512 * 1024;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    pub enabled: bool,
    // A missing observer preserves existing direct-image grants. An explicit
    // target must stay independently verified, even when it is also the host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) observer: Option<super::preferences::Target>,
    address: String,
    size: String,
    chat: bool,
    timer: bool,
    join: bool,
    dedup: bool,
}

pub(super) fn supported(provider: &str) -> bool {
    matches!(provider, "codex" | "openai")
}

impl Config {
    fn dimensions(&self) -> Option<(usize, usize)> {
        match self.size.as_str() {
            "640x360" => Some((640, 360)),
            "960x540" => Some((960, 540)),
            "1280x720" => Some((1280, 720)),
            "360x640" => Some((360, 640)),
            "540x960" => Some((540, 960)),
            "720x1280" => Some((720, 1280)),
            _ => None,
        }
    }
    pub(super) fn validate(&self) -> R<()> {
        if let Some(dst) = &self.observer {
            if !supported(&dst.provider)
                || !super::catalog::directory()
                    .iter()
                    .any(|p| p.id == dst.provider && p.model(&dst.model).is_some())
            {
                return Err(bad("请选择已测试的识图模型"));
            }
        }
        if self.dimensions().is_none() {
            return Err(bad("请选择有效的截图尺寸"));
        }
        if self.enabled && !self.chat && !self.timer && !self.join {
            return Err(bad("请至少选择一种附图时机"));
        }
        if self.enabled || !self.address.is_empty() {
            endpoint(&self.address)
                .ok_or_else(|| bad("请填写局域网 SRT 地址，仅支持 IPv4、端口、mode 和 latency"))?;
        }
        Ok(())
    }
    fn wants(&self, timer: bool, chat: bool, join: bool) -> bool {
        self.enabled && ((self.timer && timer) || (self.chat && chat) || (self.join && join))
    }
}

// Rebuild from parsed fields: never forward arbitrary FFmpeg options, host
// names, credentials, protocols, paths or stream IDs to a child process.
fn endpoint(address: &str) -> Option<String> {
    let raw = address.strip_prefix("srt://")?;
    let (socket, options) = raw.split_once('?').unwrap_or((raw, ""));
    let addr: SocketAddrV4 = socket.parse().ok()?;
    let ip = addr.ip();
    if addr.port() < 1024 || !(ip.is_private() || ip.is_loopback()) || ip.octets()[3] == 255 {
        return None;
    }
    let (mut mode, mut latency) = (None, None);
    for pair in options.split('&').filter(|s| !s.is_empty()) {
        match pair.split_once('=')? {
            ("mode", v @ ("caller" | "listener")) if mode.is_none() => mode = Some(v),
            ("latency", v) if latency.is_none() => {
                let n = v.parse::<u32>().ok()?;
                if !(20000..=2000000).contains(&n) {
                    return None;
                }
                latency = Some(n);
            }
            _ => return None,
        }
    }
    Some(format!(
        "srt://{addr}?mode={}&latency={}",
        mode.unwrap_or("caller"),
        latency.unwrap_or(200000)
    ))
}

struct Frame {
    at: Instant,
    // Sampled luma and chroma, fixed length independent of scene complexity.
    signature: Vec<u8>,
    pixels: Vec<u8>,
    epoch: u64,
}

fn signature(bytes: &[u8], w: usize, h: usize) -> Vec<u8> {
    // Compare small block averages, not compressed bytes. Static scenes
    // often have a few different quantization bits between keyframes.
    let mut result = Vec::with_capacity(32 * 18 * 3);
    for (plane, stride, rows) in [
        (0, w, h),
        (w * h, w / 2, h / 2),
        (w * h * 5 / 4, w / 2, h / 2),
    ] {
        for y in 0..18 {
            for x in 0..32 {
                let mut sum = 0u32;
                for j in 0..4 {
                    let row = plane + ((y * 8 + 2 * j + 1) * rows / (18 * 8)) * stride;
                    for i in 0..4 {
                        sum += bytes[row + (x * 8 + 2 * i + 1) * stride / (32 * 8)] as u32;
                    }
                }
                result.push((sum / 16) as u8);
            }
        }
    }
    result
}

fn similar(a: &[u8], b: &[u8]) -> bool {
    let mut sum = 0usize;
    let mut changed = 0;
    for (&a, &b) in a.iter().zip(b) {
        let diff = a.abs_diff(b);
        sum += diff as usize;
        if diff > 10 {
            changed += 1;
        }
    }
    changed < 3 && sum < a.len() * 2
}

enum Feed {
    Waiting,
    Retrying,
    Ready(Arc<Frame>),
}
// Public to the decision model only. Never serialize Config, credentials,
// provider details, media addresses or raw frames into the main prompt.
#[derive(Serialize)]
pub(super) struct Snapshot {
    mode: &'static str,
    status: &'static str,
    pending: bool,
    on_chat: bool,
    on_timer: bool,
    on_join: bool,
}

#[derive(Default)]
pub(super) struct Hub {
    source: Option<Source>,
    last: Option<(String, u64, Vec<u8>)>,
    paused: Option<String>,
    sent: u64,
    skipped: u64,
    failed: bool,
    analysis: Analysis,
}
struct Source {
    config: Config,
    grant: watch::Sender<Instant>,
    rx: watch::Receiver<Feed>,
    job: JoinHandle<()>,
}
impl Drop for Source {
    fn drop(&mut self) {
        self.job.abort()
    }
}
pub(super) struct Ticket {
    grant: watch::Receiver<Instant>,
    frame: Arc<Frame>,
    rx: watch::Receiver<Feed>,
    size: String,
}

impl Runtime {
    pub(super) fn sync_vision(&mut self) {
        let config = self.preferences.vision(&self.saved);
        self.vision.configure(config);
    }
}

impl Hub {
    fn configure(&mut self, config: Option<&Config>) {
        if self.source.as_ref().map(|s| &s.config) == config {
            return;
        }
        // An OBS listener may stop after its first client disconnects.
        // Change the grant without reconnecting the same decoder. Old
        // tickets, pending inferences and past frames do not transfer.
        if let Some(mut src) = self.source.take() {
            if let Some(cfg) =
                config.filter(|v| v.address == src.config.address && v.size == src.config.size)
            {
                src.config = cfg.clone();
                src.grant.send_replace(Instant::now());
                *self = Self {
                    source: Some(src),
                    ..Default::default()
                };
                return;
            }
        }
        *self = Self::default();
        if let Some(cfg) = config {
            let (tx, rx) = watch::channel(Feed::Waiting);
            let job = tokio::spawn(receive(cfg.clone(), tx));
            self.source = Some(Source {
                config: cfg.clone(),
                grant: watch::channel(Instant::now()).0,
                rx,
                job,
            });
        }
    }

    fn status(&self) -> &'static str {
        match self.source.as_ref() {
            None => "off",
            Some(src) => match &*src.rx.borrow() {
                Feed::Waiting => "waiting",
                Feed::Retrying => "retrying",
                Feed::Ready(frame) if frame.at.elapsed() > FRESH => "stale",
                Feed::Ready(_) if self.paused.is_some() => "text_only",
                Feed::Ready(_) if self.failed => "encode_failed",
                Feed::Ready(_) => "receiving",
            },
        }
    }

    // A connected stream is a capability, never evidence of what's visible.
    pub(super) fn snapshot(&self, granted: bool) -> Option<Snapshot> {
        let cfg = &self.source.as_ref().filter(|_| granted)?.config;
        let independent = cfg.observer.is_some();
        let status = match self.status() {
            "receiving" if self.analysis.reason.is_some() && !self.analysis.working => "paused",
            status => status,
        };
        Some(Snapshot {
            mode: if independent { "independent" } else { "direct" },
            status,
            pending: independent && self.analysis.working && status == "receiving",
            on_chat: cfg.chat,
            on_timer: cfg.timer,
            on_join: cfg.join,
        })
    }

    pub(super) fn view(&self) -> Value {
        let a = &self.analysis;
        json!({"status":self.status(),"sent":self.sent,"skipped":self.skipped,
            "independent":self.observer().is_some(),"working":a.working,
            "forwarded":a.forwarded,"accepted":a.accepted,"expired":a.expired,
            "errors":a.errors,"reason":a.reason,"latency_ms":a.latency_ms})
    }

    pub(super) fn ticket(
        &mut self,
        token: &str,
        timer: bool,
        chat: bool,
        join: bool,
    ) -> Option<Ticket> {
        let source = self.source.as_ref()?;
        if let Some(paused) = &self.paused {
            if paused == token {
                return None;
            }
            self.paused = None;
        }
        if source.config.observer.is_some()
            && (self.analysis.working || self.analysis.next.is_some_and(|t| t > Instant::now()))
        {
            return None;
        }
        if !source.config.wants(timer, chat, join) {
            return None;
        }
        let feed = source.rx.borrow();
        let Feed::Ready(frame) = &*feed else {
            return None;
        };
        if frame.at.elapsed() > FRESH || frame.at < *source.grant.borrow() {
            return None;
        }
        if source.config.dedup
            && self.last.as_ref().is_some_and(|(owner, epoch, sig)| {
                owner == token && *epoch == frame.epoch && similar(sig, &frame.signature)
            })
        {
            self.skipped += 1;
            return None;
        }
        Some(Ticket {
            grant: source.grant.subscribe(),
            frame: frame.clone(),
            rx: source.rx.clone(),
            size: source.config.size.clone(),
        })
    }

    pub(super) fn current(&self, t: &Ticket) -> bool {
        self.source
            .as_ref()
            .is_some_and(|s| s.rx.same_channel(&t.rx))
            && matches!(t.grant.has_changed(), Ok(false))
    }

    pub(super) fn accept(&mut self, t: &Ticket, ok: bool) -> bool {
        if !self.current(t) || t.frame.at.elapsed() > FRESH {
            return false;
        }
        let still_live = matches!(&*t.rx.borrow(),Feed::Ready(f) if f.epoch==t.frame.epoch);
        self.failed = !ok;
        still_live && ok
    }

    pub(super) fn complete(&mut self, t: &Ticket, token: &str, ok: bool) {
        if !self.current(t) {
            return;
        }
        if ok {
            self.last = Some((token.to_string(), t.frame.epoch, t.frame.signature.clone()));
            self.sent += 1;
        } else {
            self.paused = Some(token.to_string());
        }
    }
}

// A description is a recent observation, not a new viewer event. Keep only
// one until the next decision and drop it with its source or subscription.
const NOTE_TTL: Duration = Duration::from_secs(30);
const MIN_SAMPLE_GAP: Duration = Duration::from_secs(3);

struct Observation {
    source: Context,
    summary: String,
}
pub(super) struct Context {
    grant: watch::Receiver<Instant>,
    at: Instant,
    epoch: u64,
    rx: watch::Receiver<Feed>,
}
impl Context {
    fn live(&self, hub: &Hub) -> bool {
        hub.source
            .as_ref()
            .is_some_and(|s| s.rx.same_channel(&self.rx))
            && matches!(self.grant.has_changed(), Ok(false))
            && matches!(&*self.rx.borrow(), Feed::Ready(f) if f.epoch == self.epoch && f.at.elapsed() <= FRESH)
    }
    pub(super) fn usable(&self, hub: &Hub) -> bool {
        self.live(hub) && self.at.elapsed() <= NOTE_TTL + Duration::from_secs(15)
    }
}

#[derive(Default)]
struct Analysis {
    pending: Option<Observation>,
    working: bool,
    next: Option<Instant>,
    forwarded: u64,
    accepted: u64,
    expired: u64,
    errors: u64,
    reason: Option<&'static str>,
    latency_ms: Option<u64>,
}

impl Hub {
    pub(super) fn reset_analysis(&mut self) {
        self.analysis.pending = None;
        self.analysis.working = false;
        self.analysis.next = None;
        self.analysis.reason = None;
        self.paused = None;
    }

    pub(super) fn has_note(&mut self) -> bool {
        let Some(n) = self.analysis.pending.as_ref() else {
            return false;
        };
        if !n.source.live(self) || n.source.at.elapsed() > NOTE_TTL {
            self.analysis.pending = None;
            self.analysis.expired += 1;
            return false;
        }
        true
    }

    pub(super) fn discard_note(&mut self) {
        self.analysis.pending = None;
    }
    pub(super) fn take_note(&mut self) -> Option<(Context, Value)> {
        if !self.has_note() {
            return None;
        }
        let note = self.analysis.pending.take()?;
        let data = json!({"summary":note.summary,"age_ms":note.source.at.elapsed().as_millis()});
        self.analysis.forwarded += 1;
        Some((note.source, data))
    }
    pub(super) fn acknowledged(&mut self, guard: &Context) {
        if guard.live(self) {
            self.analysis.accepted += 1;
        }
    }

    pub(super) fn observer(&self) -> Option<&super::preferences::Target> {
        self.source.as_ref()?.config.observer.as_ref()
    }
    pub(super) fn begin(&mut self) {
        self.analysis.working = true;
        self.analysis.next = Some(Instant::now() + MIN_SAMPLE_GAP);
    }
    pub(super) fn end_job(&mut self, t: &Ticket) {
        if self.current(t) {
            self.analysis.working = false;
        }
    }
    pub(super) fn finish_observation(
        &mut self,
        t: &Ticket,
        token: &str,
        result: super::Result<String>,
    ) {
        if !self.current(t) {
            return;
        }
        self.analysis.working = false;
        let source = Context {
            grant: t.grant.clone(),
            at: t.frame.at,
            epoch: t.frame.epoch,
            rx: t.rx.clone(),
        };
        if !source.live(self) {
            self.analysis.expired += 1;
            return;
        }
        self.analysis.latency_ms = Some(source.at.elapsed().as_millis() as u64);
        match result {
            Ok(summary) => {
                self.analysis.reason = None;
                if source.at.elapsed() > NOTE_TTL {
                    self.analysis.expired += 1;
                    return;
                }
                self.complete(t, token, true);
                if !summary.is_empty() {
                    self.analysis.pending = Some(Observation { source, summary });
                }
            }
            Err(reason) => {
                use super::Failure::*;
                self.analysis.errors += 1;
                self.analysis.reason = Some(match reason {
                    Expired | Unconfigured => "auth",
                    Rejected => "rejected",
                    Denied => "denied",
                    Limited => "limited",
                    Timeout => "timeout",
                    InvalidOutput => "invalid",
                    _ => "unavailable",
                });
                if matches!(reason, Expired | Unconfigured | Rejected | Denied) {
                    self.paused = Some(token.to_owned());
                } else {
                    // Retry only on a future eligible event with a new sample.
                    let seconds = if reason == Limited { 90 } else { 20 };
                    self.analysis.next = Some(Instant::now() + Duration::from_secs(seconds));
                }
            }
        }
    }
}

impl Ticket {
    // Abort a pending request when the input is revoked, disconnected or
    // replaced. A different epoch can never inherit its result.
    pub(super) async fn disconnected(&self) {
        let mut rx = self.rx.clone();
        let mut grant = self.grant.clone();
        while matches!(&*rx.borrow_and_update(), Feed::Ready(f) if f.epoch == self.frame.epoch) {
            tokio::select! {
                _ = grant.changed() => break,
                status = rx.changed() => if status.is_err() { break },
            }
        }
    }
}

fn ffmpeg() -> Command {
    let mut c = Command::new(std::env::var_os("FFMPEG").unwrap_or_else(|| "ffmpeg".into()));
    // The decoder only understands a configured MPEG-TS source. Never log
    // media, subprocess output or a URL. Bound decoder and filter parallelism.
    c.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-threads",
        "1",
        "-filter_threads",
        "1",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .kill_on_drop(true);
    c
}

async fn receive(config: Config, tx: watch::Sender<Feed>) {
    let Some(url) = endpoint(&config.address) else {
        return;
    };
    let Some((w, h)) = config.dimensions() else {
        return;
    };
    for epoch in 1.. {
        let _ = decode(&url, w, h, epoch, &tx).await;
        tx.send_replace(Feed::Retrying);
        if tx.is_closed() {
            return;
        }
        sleep(Duration::from_secs(2)).await;
        if url.contains("mode=listener") {
            tx.send_replace(Feed::Waiting);
        }
    }
}

async fn decode(
    url: &str,
    w: usize,
    h: usize,
    epoch: u64,
    tx: &watch::Sender<Feed>,
) -> std::io::Result<()> {
    let filter=format!("fps=2,scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=fast_bilinear,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1");
    let mut child = ffmpeg()
        .args([
            "-protocol_whitelist",
            "srt",
            "-f",
            "mpegts",
            "-max_pixels",
            "8847360",
            "-probesize",
            "1000000",
            "-analyzeduration",
            "1000000",
            "-i",
            url,
            "-map",
            "0:v:0",
            "-an",
            "-sn",
            "-dn",
            "-vf",
            &filter,
            "-pix_fmt",
            "yuv420p",
            "-threads",
            "1",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .spawn()?;
    let mut out = child.stdout.take().unwrap();
    let mut wait = Duration::from_secs(20);
    loop {
        let mut pixels = vec![0; w * h * 3 / 2];
        if !matches!(timeout(wait, out.read_exact(&mut pixels)).await, Ok(Ok(_))) {
            break;
        }
        wait = Duration::from_secs(5);
        let signature = signature(&pixels, w, h);
        if tx
            .send(Feed::Ready(Arc::new(Frame {
                pixels,
                signature,
                at: Instant::now(),
                epoch,
            })))
            .is_err()
        {
            break;
        }
    }
    let _ = child.kill().await;
    Ok(())
}

impl Ticket {
    // Full frame I/O runs outside the application mutex. Bound encode time
    // and size so a slow video path cannot block text-only interaction.
    pub(super) async fn image(&self) -> Option<String> {
        timeout(Duration::from_millis(950), self.encode())
            .await
            .ok()
            .flatten()
    }
    async fn encode(&self) -> Option<String> {
        let mut child = ffmpeg()
            .args([
                "-protocol_whitelist",
                "pipe",
                "-f",
                "rawvideo",
                "-pixel_format",
                "yuv420p",
                "-video_size",
                &self.size,
                "-i",
                "pipe:0",
                "-frames:v",
                "1",
                "-c:v",
                "mjpeg",
                "-threads",
                "1",
                "-q:v",
                "5",
                "-f",
                "image2pipe",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .spawn()
            .ok()?;
        let mut stdin = child.stdin.take()?;
        let mut stdout = child.stdout.take()?.take(MAX_JPEG as u64 + 1);
        let mut jpeg = Vec::new();
        let write = async {
            stdin.write_all(&self.frame.pixels).await?;
            drop(stdin);
            Ok::<(), std::io::Error>(())
        };
        tokio::try_join!(write, stdout.read_to_end(&mut jpeg)).ok()?;
        if jpeg.len() > MAX_JPEG
            || !child.wait().await.ok()?.success()
            || !jpeg.starts_with(&[0xff, 0xd8])
            || !jpeg.ends_with(&[0xff, 0xd9])
        {
            return None;
        }
        Some(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn example() -> Config {
        Config {
            enabled: true,
            observer: None,
            address: "srt://127.0.0.1:19080?mode=listener".into(),
            size: "640x360".into(),
            chat: true,
            timer: true,
            join: false,
            dedup: true,
        }
    }

    #[test]
    fn address_is_lan_srt_only_and_rebuilt_from_safe_fields() {
        assert_eq!(
            endpoint("srt://192.168.1.8:10080").as_deref(),
            Some("srt://192.168.1.8:10080?mode=caller&latency=200000")
        );
        assert_eq!(
            endpoint("srt://10.0.0.8:8080?latency=120000&mode=listener").as_deref(),
            Some("srt://10.0.0.8:8080?mode=listener&latency=120000")
        );
        for bad in [
            "https://192.168.1.2:3000",
            "file:///dev/null",
            "srt://192.168.1.8",
            "srt://host.example:19010",
            "srt://192.168.1.8:0",
            "srt://8.8.8.8:6000",
            "srt://192.168.1.8:10080?passphrase=invalid",
            "srt://192.168.1.8:10080/extra",
            "srt://10.0.0.2:1234?mode=caller&mode=listener",
            "srt://10.0.0.2:1234?latency=99999999",
            "srt://10.0.0.2:1234?mode=rendezvous",
            "srt://0.0.0.0:1080",
            "srt://169.254.1.8:2000",
            "srt://10.0.0.2:3210?streamid=key",
            "srt://127.0.0.1:9000?mode=caller%26foo",
        ] {
            assert!(endpoint(bad).is_none());
        }
    }

    #[test]
    fn explicit_opt_in_and_triggers() {
        let mut v = example();
        assert!(v.validate().is_ok());
        assert!(v.wants(true, false, false));
        assert!(v.wants(false, true, true));
        assert!(!v.wants(false, false, true));
        assert!(!v.wants(false, false, false));
        v.join = true;
        v.chat = false;
        v.timer = false;
        assert!(v.wants(false, false, true));
        assert!(!v.wants(true, false, false));
        assert!(!v.wants(false, true, false));
        v.join = false;
        assert!(v.validate().is_err());
        v.enabled = false;
        v.address.clear();
        assert!(v.validate().is_ok());
        v.size = "8192x8192".into();
        assert!(v.validate().is_err());
    }

    fn fake_frame(y: u8, age: u64, epoch: u64) -> Feed {
        let mut pixels = vec![128; 640 * 360 * 3 / 2];
        pixels[..640 * 360].fill(y);
        let signature = signature(&pixels, 640, 360);
        Feed::Ready(Arc::new(Frame {
            at: Instant::now() - Duration::from_secs(age),
            signature,
            pixels,
            epoch,
        }))
    }
    #[cfg(unix)]
    pub(in crate::models) fn picture() -> Hub {
        let (hub, tx) = fake_hub();
        tx.send_replace(fake_frame(64, 0, 1));
        hub
    }
    #[cfg(unix)]
    pub(in crate::models) fn independent() -> (Hub, impl Sized) {
        let (mut hub, tx) = fake_hub();
        let config = &mut hub.source.as_mut().unwrap().config;
        config.timer = false;
        config.observer = Some(crate::models::preferences::Target {
            provider: "openai".into(),
            model: "gpt-4.1-mini".into(),
        });
        tx.send_replace(fake_frame(64, 0, 1));
        (hub, tx)
    }

    #[tokio::test]
    async fn observer_staleness_and_errors_cannot_leak_across_sources() {
        use crate::models::Failure;
        let (mut h, tx) = fake_hub();
        h.source.as_mut().unwrap().config.observer = Some(crate::models::preferences::Target {
            provider: "codex".into(),
            model: "default".into(),
        });
        tx.send_replace(fake_frame(60, 0, 1));
        let t = h.ticket("a", true, false, false).unwrap();
        h.begin();
        assert!(h.ticket("a", true, true, true).is_none());
        h.finish_observation(&t, "a", Err(Failure::Timeout));
        assert_eq!(h.view()["reason"], "timeout");
        assert!(h.ticket("a", true, true, true).is_none());
        assert_eq!(h.view()["working"], false);
        h.finish_observation(&t, "a", Ok("模拟描述".into()));
        assert!(!h.view().to_string().contains("模拟描述"));
        assert!(h.has_note());
        h.analysis.pending.as_mut().unwrap().source.at -= NOTE_TTL;
        assert!(h.take_note().is_none());
        h.finish_observation(&t, "a", Ok("模拟描述".into()));
        let (guard, _) = h.take_note().unwrap();
        assert!(guard.usable(&h));
        assert!(h.take_note().is_none());
        tx.send_replace(fake_frame(61, 0, 2));
        assert!(!guard.usable(&h));
        h.finish_observation(&t, "a", Ok("旧结果".into()));
        assert!(h.take_note().is_none());
        h.reset_analysis();
        let next = h.ticket("b", true, false, false).unwrap();
        h.finish_observation(&next, "b", Ok("".into()));
        assert!(h.take_note().is_none());
        h.finish_observation(&next, "b", Err(Failure::Rejected));
        assert_eq!(h.view()["status"], "text_only");
        assert_eq!(h.view()["reason"], "rejected");
        h.configure(None);
        h.finish_observation(&next, "b", Ok("已撤销".into()));
        assert!(h.take_note().is_none());
        assert_eq!(h.view()["sent"], 0);
    }

    fn fake_hub() -> (Hub, watch::Sender<Feed>) {
        let (tx, rx) = watch::channel(Feed::Waiting);
        let src = Source {
            config: example(),
            grant: watch::channel(Instant::now()).0,
            rx,
            job: tokio::spawn(std::future::pending()),
        };
        (
            Hub {
                source: Some(src),
                ..Default::default()
            },
            tx,
        )
    }

    #[tokio::test]
    async fn snapshot_distinguishes_permission_feed_and_observation() {
        let (mut hub, tx) = fake_hub();
        assert!(hub.snapshot(false).is_none());
        let snapshot = |h: &Hub| json!(h.snapshot(true));
        assert_eq!(
            snapshot(&hub),
            json!({"mode":"direct","status":"waiting","pending":false,
            "on_chat":true,"on_timer":true,"on_join":false})
        );
        let mut cfg = example();
        cfg.observer = Some(crate::models::preferences::Target {
            provider: "codex".into(),
            model: "default".into(),
        });
        cfg.chat = false;
        cfg.join = true;
        hub.configure(Some(&cfg));
        tx.send_replace(Feed::Retrying);
        assert_eq!(
            snapshot(&hub),
            json!({"mode":"independent","status":"retrying","pending":false,
            "on_chat":false,"on_timer":true,"on_join":true})
        );
        tx.send_replace(fake_frame(80, 0, 1));
        let ticket = hub.ticket("demo", true, false, false).unwrap();
        hub.begin();
        assert_eq!(snapshot(&hub)["status"], "receiving");
        assert_eq!(snapshot(&hub)["pending"], true);
        hub.finish_observation(&ticket, "demo", Err(crate::models::Failure::Timeout));
        assert_eq!(snapshot(&hub)["status"], "paused");
        assert_eq!(snapshot(&hub)["pending"], false);
        tx.send_replace(fake_frame(80, 5, 1));
        assert_eq!(snapshot(&hub)["status"], "stale");
        hub.configure(None);
        assert!(snapshot(&hub).is_null());
    }

    #[tokio::test]
    async fn changing_reader_preserves_srt_but_revokes_old_work() {
        let (mut h, tx) = fake_hub();
        tx.send_replace(fake_frame(80, 0, 1));
        let old = h.ticket("a", true, false, false).unwrap();
        h.finish_observation(&old, "a", Ok("旧画面".into()));
        let (guard, _) = h.take_note().unwrap();
        let mut cfg = example();
        cfg.observer = Some(crate::models::preferences::Target {
            provider: "codex".into(),
            model: "default".into(),
        });
        let job_id = h.source.as_ref().unwrap().job.id();
        h.configure(Some(&cfg));
        assert_eq!(job_id, h.source.as_ref().unwrap().job.id());
        assert!(h.source.as_ref().unwrap().rx.same_channel(&old.rx));
        assert!(!h.current(&old) && !guard.usable(&h));
        timeout(Duration::from_millis(100), old.disconnected())
            .await
            .unwrap();
        h.finish_observation(&old, "a", Ok("迟到结果".into()));
        assert!(!h.has_note());
        assert!(h.ticket("a", true, false, false).is_none());
        tx.send_replace(fake_frame(85, 0, 1));
        assert!(h.ticket("a", true, false, false).is_some());
        cfg.chat = false;
        h.configure(Some(&cfg));
        assert_eq!(job_id, h.source.as_ref().unwrap().job.id());
        assert!(h.ticket("a", false, true, false).is_none());
    }

    #[tokio::test]
    async fn fresh_dedup_scoped_by_assistant_and_reconnect() {
        let (mut h, tx) = fake_hub();
        let take = |h: &mut Hub| h.ticket("a", true, false, false);
        assert!(take(&mut h).is_none());
        tx.send_replace(fake_frame(40, 0, 1));
        let t = take(&mut h).unwrap();
        assert!(h.accept(&t, true));
        h.complete(&t, "a", true);
        assert!(take(&mut h).is_none());
        assert_eq!(h.skipped, 1);
        assert!(h.ticket("b", true, false, false).is_some());
        tx.send_replace(fake_frame(41, 0, 1));
        assert!(take(&mut h).is_none());
        tx.send_replace(fake_frame(180, 0, 1));
        assert!(take(&mut h).is_some());
        tx.send_replace(fake_frame(180, 5, 1));
        assert!(take(&mut h).is_none());
        assert_eq!(h.view()["status"], "stale");
        tx.send_replace(Feed::Retrying);
        assert!(!h.accept(&t, true));
        assert!(take(&mut h).is_none());
        tx.send_replace(fake_frame(40, 0, 2));
        let another = take(&mut h).unwrap();
        assert!(!h.accept(&t, true));
        assert!(!h.accept(&another, false));
        assert_eq!(h.view()["status"], "encode_failed");
        h.complete(&another, "a", false);
        assert!(take(&mut h).is_none());
        assert_eq!(h.view()["status"], "text_only");
        assert!(h.ticket("next", true, false, false).is_some());
        h.configure(None);
        assert!(!h.accept(&another, true));
        assert_eq!(h.view()["status"], "off");
        assert!(take(&mut h).is_none());
    }

    // Two real FFmpeg processes, a synthetic picture and only loopback SRT.
    #[tokio::test]
    #[ignore = "requires FFmpeg with SRT and libx264"]
    async fn loopback_srt_both_directions_to_inline_jpeg() {
        for listener in [true, false] {
            let addr = std::net::UdpSocket::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap();
            let (input, send) = if listener {
                ("listener", "caller")
            } else {
                ("caller", "listener")
            };
            let mut cfg = example();
            cfg.address = format!("srt://{addr}?mode={input}");
            if !listener {
                cfg.size = "720x1280".into()
            }
            let mut hub = Hub::default();
            let source = format!("srt://{addr}?mode={send}&latency=120000");
            let start = || {
                ffmpeg()
                    .args([
                        "-re",
                        "-f",
                        "lavfi",
                        "-i",
                        "color=c=orange:size=640x360:rate=10",
                        "-an",
                        "-c:v",
                        "libx264",
                        "-threads",
                        "1",
                        "-tune",
                        "zerolatency",
                        "-preset",
                        "ultrafast",
                        "-g",
                        "5",
                        "-t",
                        "15",
                        "-f",
                        "mpegts",
                        &source,
                    ])
                    .stderr(Stdio::inherit())
                    .spawn()
                    .unwrap()
            };
            let mut writer = if listener {
                hub.configure(Some(&cfg));
                sleep(Duration::from_millis(380)).await;
                start()
            } else {
                let w = start();
                sleep(Duration::from_millis(380)).await;
                hub.configure(Some(&cfg));
                w
            };
            let mut rx = hub.source.as_ref().unwrap().rx.clone();
            let ticket = timeout(Duration::from_secs(9), async {
                loop {
                    if let Some(t) = hub.ticket("test", true, false, false) {
                        return t;
                    }
                    rx.changed().await.unwrap();
                }
            })
            .await
            .expect("no fresh SRT picture");
            let jpeg = ticket.image().await.unwrap();
            assert!(jpeg.starts_with("data:image/jpeg;base64,/9j/"));
            let data = STANDARD.decode(jpeg.split_once(',').unwrap().1).unwrap();
            let sof = data.windows(2).position(|pair| pair == [255, 192]).unwrap();
            let height = u16::from_be_bytes([data[sof + 5], data[sof + 6]]);
            let width = u16::from_be_bytes([data[sof + 7], data[sof + 8]]);
            assert_eq!(format!("{width}x{height}"), cfg.size);
            assert!(hub.accept(&ticket, true));
            hub.complete(&ticket, "test", true);
            eprintln!(
                "mode={input} JPEG={} bytes {}x{} age={}ms",
                data.len(),
                width,
                height,
                ticket.frame.at.elapsed().as_millis()
            );
            rx.changed().await.unwrap();
            assert!(hub.ticket("test", true, false, false).is_none());
            writer.kill().await.unwrap();
            timeout(Duration::from_secs(8), async {
                while matches!(&*rx.borrow(), Feed::Ready(_)) {
                    rx.changed().await.unwrap();
                }
            })
            .await
            .unwrap();
            assert!(hub.ticket("new", true, false, false).is_none());
            hub.configure(None);
            assert!(!hub.current(&ticket));
        }
    }
}
