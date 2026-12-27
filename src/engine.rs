use crate::data::{env_path, identifier, Paths, Voice};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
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
// First import of the native libraries and multi-GB weights can take several
// minutes on CPU. Keep the shorter limit for adapters and synthesis requests.
const BUILTIN_LOAD_TIMEOUT: Duration = Duration::from_secs(600);
#[derive(Clone)]
pub struct Status {
    pub label: &'static str,
    pub ready_s: Option<f64>,
    pub cached: usize,
    pub weights: Value,
}
/// Commands are read only from a trusted, local administrator file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Adapter {
    id: String,
    name: String,
    command: Vec<String>,
    #[serde(default)]
    requires_reference: bool,
    #[serde(skip)]
    runtime: Option<crate::managed::Runtime>,
}

impl Adapter {
    fn builtin(id: &str, name: &str, runtime: Option<&crate::managed::Runtime>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            command: vec![],
            requires_reference: true,
            runtime: runtime.cloned(),
        }
    }
    fn command(&self) -> Command {
        if let Some((bin, args)) = self.command.split_first() {
            let mut c = Command::new(bin);
            c.args(args);
            return c;
        }
        let bin = env_path(if self.id == "cosyvoice" {
            "COSYVOICE_PYTHON"
        } else {
            "GPT_SOVITS_PYTHON"
        });
        // Keep explicit, administrator-managed interpreters and source mode.
        // Installed builds use the frozen worker even if Python is on PATH.
        if let (None, Some(runtime)) = (&bin, &self.runtime) {
            let mut c = Command::new(&runtime.program);
            c.args(["worker", &self.id]).arg(&runtime.root);
            return c;
        }
        let mut c = Command::new(bin.unwrap_or_else(|| "python".into()));
        c.args(["-u", "-c", BRIDGE, &self.id])
            .env("HF_HUB_OFFLINE", "1")
            .env("TRANSFORMERS_OFFLINE", "1");
        c
    }
}

pub fn registry(runtime: Option<&crate::managed::Runtime>) -> Result<Vec<Engine>> {
    let mut adapters = vec![
        Adapter::builtin("cosyvoice", "CosyVoice", runtime),
        Adapter::builtin("gpt-sovits", "GPT-SoVITS", runtime),
    ];
    if let Some(file) = env_path("TTS_WB_ENGINES") {
        let config = std::fs::read(file).context("cannot read TTS_WB_ENGINES")?;
        for item in
            serde_json::from_slice::<Vec<Adapter>>(&config).context("invalid TTS_WB_ENGINES")?
        {
            if !identifier(&item.id)
                || item.name.trim().is_empty()
                || item.name.chars().count() > 60
                || item.command.first().is_none_or(|c| c.trim().is_empty())
                || adapters.iter().any(|a| a.id == item.id)
            {
                bail!("engine needs a unique ID, display name and non-empty command")
            }
            adapters.push(item);
        }
    }
    Ok(adapters.into_iter().map(Engine::new).collect())
}

struct Pipe {
    child: Child,
    input: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}
impl Pipe {
    async fn start(adapter: &Adapter) -> Result<Self> {
        let mut c = adapter.command();
        c.env("PYTHONIOENCODING", "utf-8")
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
        let load_timeout = if adapter.command.is_empty() {
            BUILTIN_LOAD_TIMEOUT
        } else {
            DEADLINE
        };
        let info = timeout(load_timeout, p.read()).await??;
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
    adapter: Adapter,
    pipe: Mutex<Option<Pipe>>,
    status: StdMutex<Status>,
    epoch: Instant,
    warming: AtomicBool,
}
impl Engine {
    #[cfg(all(test, unix))]
    pub(crate) fn fixture(command: Vec<String>) -> Self {
        Self::new(Adapter {
            id: "fixture".into(),
            name: "Offline fixture".into(),
            command,
            requires_reference: false,
            runtime: None,
        })
    }
    fn new(adapter: Adapter) -> Self {
        Self {
            adapter,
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
    pub fn id(&self) -> &str {
        &self.adapter.id
    }
    pub fn info(&self) -> Value {
        json!({"id": self.id(), "name": self.adapter.name,
               "requires_reference": self.adapter.requires_reference, "status": self.status().label})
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
            match Pipe::start(&self.adapter).await {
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
    fn files(
        &self,
        v: &Voice,
        paths: &Paths,
    ) -> Result<(Option<PathBuf>, Option<PathBuf>, Option<PathBuf>)> {
        let reference = if v.reference.is_empty() && !self.adapter.requires_reference {
            None
        } else {
            Some(
                paths
                    .resolve_ref(&v.reference)
                    .context("missing reference")?,
            )
        };
        let weight = |s: &str, kind: &str| -> Result<Option<PathBuf>> {
            if s.is_empty() || self.id() != "gpt-sovits" {
                Ok(None)
            } else {
                Ok(Some(paths.weight(s, kind).context("missing weights")?))
            }
        };
        Ok((
            reference,
            weight(&v.gpt_weights, "gpt")?,
            weight(&v.vits_weights, "vits")?,
        ))
    }

    pub fn validate_files(&self, v: &Voice, paths: &Paths) -> Result<()> {
        self.files(v, paths).map(|_| ())
    }

    pub fn job(
        &self,
        v: &Voice,
        paths: &Paths,
        text: &str,
        emotion: &str,
        out: &std::path::Path,
    ) -> Result<Value> {
        let (reference, gpt, vits) = self.files(v, paths)?;
        let ins = crate::data::EMOTIONS
            .iter()
            .find(|(key, _)| *key == emotion)
            .map(|x| x.1)
            .unwrap_or_else(|| {
                if v.instruct.is_empty() && self.id() == "cosyvoice" {
                    crate::data::EMOTIONS[0].1
                } else {
                    &v.instruct
                }
            });
        Ok(json!({
            "ref":reference,"ref_text":v.ref_text,"instruct":ins,"speed":v.speed,
            "temperature":v.temperature,"top_p":v.top_p,"repetition_penalty":v.repetition_penalty,
            "text":text,"out":out,"gpt_weights":gpt,"vits_weights":vits,
        }))
    }
}
