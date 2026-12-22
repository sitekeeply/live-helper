use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::{
    env,
    process::Stdio,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex as StdMutex,
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::Mutex,
    time::timeout,
};
const BRIDGE: &str = include_str!("../workers/engine.py");
const DEADLINE: Duration = Duration::from_secs(300);
#[derive(Clone)]
pub struct Status {
    pub label: &'static str,
    pub ready_s: Option<f64>,
    pub cached: usize,
    pub weights: Value,
}
struct Pipe {
    child: Child,
    input: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}
impl Pipe {
    async fn start(kind: &str) -> Result<Self> {
        let bin = env::var(if kind == "cosyvoice" {
            "COSYVOICE_PYTHON"
        } else {
            "GPT_SOVITS_PYTHON"
        })
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "python".into());
        let mut c = Command::new(bin);
        c.args(["-u", "-c", BRIDGE, kind])
            .env("PYTHONIOENCODING", "utf-8")
            .env("HF_HUB_OFFLINE", "1")
            .env("TRANSFORMERS_OFFLINE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if env::var("TTS_WB_LOCAL_DEBUG").as_deref() == Ok("1") {
                Stdio::inherit()
            } else {
                Stdio::null()
            })
            .kill_on_drop(true);
        let mut child = c.spawn()?;
        let input = child.stdin.take().context("stdin")?;
        let output = child.stdout.take().context("stdout")?;
        let mut p = Self {
            child,
            input,
            lines: BufReader::new(output).lines(),
        };
        let info = timeout(DEADLINE, p.read()).await??;
        if info["loaded"] != true {
            bail!("model load failed")
        }
        Ok(p)
    }
    async fn read(&mut self) -> Result<Value> {
        let s = self.lines.next_line().await?.context("worker stopped")?;
        Ok(serde_json::from_str(&s)?)
    }
    async fn job(&mut self, j: &Value) -> Result<Value> {
        let mut bytes = serde_json::to_vec(j)?;
        bytes.push(b'\n');
        self.input.write_all(&bytes).await?;
        self.input.flush().await?;
        self.read().await
    }
}
pub struct Engine {
    kind: &'static str,
    pipe: Mutex<Option<Pipe>>,
    status: StdMutex<Status>,
    epoch: Instant,
    warming: AtomicBool,
}
impl Engine {
    pub fn new(kind: &'static str) -> Self {
        Self {
            kind,
            pipe: Mutex::new(None),
            status: StdMutex::new(Status {
                label: "未加载",
                ready_s: None,
                cached: 0,
                weights: Value::Null,
            }),
            epoch: Instant::now(),
            warming: AtomicBool::new(false),
        }
    }
    pub fn status(&self) -> Status {
        if let Ok(mut slot) = self.pipe.try_lock() {
            if slot
                .as_mut()
                .is_some_and(|p| !matches!(p.child.try_wait(), Ok(None)))
            {
                *slot = None;
                self.reset("已停止，生成时重试")
            }
        }
        self.status.lock().unwrap().clone()
    }
    fn reset(&self, label: &'static str) {
        let mut s = self.status.lock().unwrap();
        s.label = label;
        s.ready_s = None;
        s.cached = 0;
        s.weights = Value::Null
    }
    pub fn label(&self, l: &'static str) {
        self.status.lock().unwrap().label = l
    }
    pub fn begin_warm(&self) -> bool {
        !self.warming.swap(true, Ordering::AcqRel)
    }
    pub fn finish_warm(&self) {
        self.warming.store(false, Ordering::Release)
    }
    async fn ensure(&self, p: &mut Option<Pipe>) -> Result<()> {
        if p.as_mut()
            .is_some_and(|v| !matches!(v.child.try_wait(), Ok(None)))
        {
            *p = None
        }
        if p.is_none() {
            self.reset("加载中");
            match Pipe::start(self.kind).await {
                Ok(w) => {
                    *p = Some(w);
                    self.label("已加载，待预热")
                }
                Err(e) => {
                    self.reset("加载失败，请检查本机引擎配置");
                    return Err(e);
                }
            }
        }
        Ok(())
    }
    pub async fn load(&self) -> Result<()> {
        self.ensure(&mut *self.pipe.lock().await).await
    }
    pub async fn run(&self, j: &Value, inference: bool) -> Result<Value> {
        let mut slot = self.pipe.lock().await;
        for attempt in 0..2 {
            self.ensure(&mut slot).await?;
            let sent = timeout(DEADLINE, slot.as_mut().unwrap().job(j)).await;
            match sent {
                Ok(Ok(v)) => {
                    if v["ok"] != true {
                        self.label("推理失败，请检查音色或引擎");
                        bail!("inference failed")
                    }
                    if inference
                        && !j["out"]
                            .as_str()
                            .is_some_and(|p| crate::valid_wav(std::path::Path::new(p)))
                    {
                        self.label("推理失败，未生成有效音频");
                        bail!("missing valid WAV");
                    }
                    let mut s = self.status.lock().unwrap();
                    if let Some(n) = v["cached_refs"].as_u64() {
                        s.cached = n as usize
                    }
                    if !v["weights"].is_null() {
                        s.weights = v["weights"].clone()
                    }
                    if inference {
                        s.label = "就绪";
                        s.ready_s.get_or_insert_with(|| {
                            (self.epoch.elapsed().as_secs_f64() * 10.).round() / 10.
                        });
                    }
                    return Ok(v);
                }
                _ => {
                    if let Some(mut p) = slot.take() {
                        let _ = p.child.kill().await;
                        let _ = p.child.wait().await;
                    }
                    self.reset("引擎中断");
                    if attempt == 1 {
                        bail!("worker unavailable")
                    }
                }
            }
        }
        unreachable!()
    }
}
pub fn job(
    v: &crate::data::Voice,
    paths: &crate::data::Paths,
    text: &str,
    emotion: &str,
    out: &std::path::Path,
) -> Result<Value> {
    let reference = paths
        .resolve_ref(&v.reference)
        .context("missing reference")?;
    let ins = crate::data::EMOTIONS
        .iter()
        .find(|(key, _)| *key == emotion)
        .map(|x| x.1)
        .unwrap_or_else(|| {
            if v.instruct.is_empty() {
                crate::data::EMOTIONS[0].1
            } else {
                &v.instruct
            }
        });
    let weight = |s: &str, k: &str| -> Result<Option<std::path::PathBuf>> {
        if s.is_empty() {
            Ok(None)
        } else {
            Ok(Some(paths.weight(s, k).context("missing weights")?))
        }
    };
    Ok(
        json!({"ref":reference,"ref_text":v.ref_text,"instruct":ins,"speed":v.speed,"temperature":v.temperature,"top_p":v.top_p,"repetition_penalty":v.repetition_penalty,"text":text,"out":out,"gpt_weights":weight(&v.gpt_weights,"gpt")?,"vits_weights":weight(&v.vits_weights,"vits")?}),
    )
}
