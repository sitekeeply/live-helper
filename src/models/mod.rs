//! Model configuration is independent of voice settings and the room collector.
//! All user-visible diagnostics are generated here, never from a raw model error.
mod agent;
mod api;
pub mod assistant;
mod catalog;
mod codex;
mod decision;
mod grok;
mod observer;
pub mod pets;
pub mod preferences;
mod storage;
mod vision;

use super::{bad, internal, App, Fault, R};
pub use api::worker;
use axum::{extract::State, http::StatusCode, Json};
use catalog::{Params, Provider};
use decision::{Batch, Session};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use tokio::sync::{mpsc, oneshot};

type Result<T> = std::result::Result<T, Failure>;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Failure {
    Unconfigured,
    Expired,
    Unavailable,
    Timeout,
    Limited,
    Denied,
    Rejected,
    InvalidOutput,
    Cancelled,
    MissingSession,
    Storage,
}
impl Failure {
    fn classify(text: &str) -> Self {
        let s = text.to_ascii_lowercase();
        if [
            "401",
            "expired",
            "unauthorized",
            "not signed in",
            "not logged in",
            "invalid_grant",
        ]
        .iter()
        .any(|needle| s.contains(needle))
        {
            Self::Expired
        } else if [
            "429",
            "rate limit",
            "quota",
            "usage limit",
            "usagelimit",
            "too many requests",
            "credit",
        ]
        .iter()
        .any(|needle| s.contains(needle))
        {
            Self::Limited
        } else if s.contains("403") || s.contains("permission") || s.contains("forbidden") {
            Self::Denied
        } else if s.contains("image")
            && (s.contains("not support")
                || s.contains("unsupported")
                || s.contains("invalid image"))
        {
            Self::Rejected
        } else if s.contains("timed out") || s.contains("timeout") {
            Self::Timeout
        } else if s.contains("session not found") || s.contains("unknown session") {
            Self::MissingSession
        } else {
            Self::Unavailable
        }
    }
    fn report(self) -> Value {
        let (state, message) = match self {
            Self::Unconfigured => ("unconfigured", "请先配置此连接。"),
            Self::Expired => ("expired", "凭据无效或已过期，请重新授权或更换密钥。"),
            Self::Unavailable => (
                "unavailable",
                "服务不可用，请检查客户端、网络或供应商状态。",
            ),
            Self::Timeout => ("timeout", "本次操作已超时，未采用结果。"),
            Self::Limited => ("limited", "已触发限流或额度不足，请检查厂商账户。"),
            Self::Denied => ("denied", "权限不足或请求超出允许范围，操作已停止。"),
            Self::Rejected => ("rejected", "厂商拒绝了模型或参数，请检查当前模型是否可用。"),
            Self::InvalidOutput => ("invalid", "返回内容不符合互动格式，未执行任何动作。"),
            Self::Cancelled => ("cancelled", "本次操作已取消，未采用结果。"),
            Self::MissingSession => (
                "missing_session",
                "原会话不可用，下次测试将从本地摘要续接。",
            ),
            Self::Storage => (
                "unavailable",
                "无法保存连接信息，请检查数据目录权限和可用空间。",
            ),
        };
        json!({"state":state,"message":message})
    }
}

#[derive(Deserialize, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Login,
    Refresh,
    Disconnect,
    Test,
}
#[derive(Serialize, Deserialize)]
struct Reply {
    text: String,
    actual: Option<String>,
    handle: Option<String>,
}
// The transport shares authentication, never a prompt, schema or thread.
#[derive(Clone, Copy)]
enum Input<'a> {
    Decision(&'a Batch),
    Observe(&'a str),
}
impl<'a> From<&'a Batch> for Input<'a> {
    fn from(batch: &'a Batch) -> Self {
        Self::Decision(batch)
    }
}
impl<'a> Input<'a> {
    fn isolated(self) -> bool {
        matches!(self, Self::Observe(_))
    }
    fn text(self) -> &'a str {
        match self {
            Self::Decision(batch) => &batch.input,
            Self::Observe(_) => observer::QUESTION,
        }
    }
    fn image(self) -> Option<&'a str> {
        match self {
            Self::Decision(batch) => batch.image.as_deref(),
            Self::Observe(jpeg) => Some(jpeg),
        }
    }
    fn schema(self) -> Value {
        match self {
            Self::Decision(batch) => batch.schema(),
            Self::Observe(_) => observer::schema(),
        }
    }
}

struct Request {
    provider: &'static str,
    model: &'static str,
    params: Params,
    key: Option<String>,
    session: Session,
    operation: Operation,
    client: Option<agent::Client>,
}
enum Outcome {
    SignedIn,
    SignedOut,
    Inferred {
        actions: Vec<decision::Proposal>,
        session: Session,
        actual: Option<String>,
        resumed: bool,
    },
}
impl Request {
    fn checked(&self, batch: &Batch, reply: Reply) -> Result<Outcome> {
        if self.key.as_ref().is_some_and(|k| reply.text.contains(k)) {
            return Err(Failure::InvalidOutput);
        }
        let actions = batch.validate(&reply.text)?;
        let valid_id = |s: &str| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes()
                    .all(|v| v.is_ascii_alphanumeric() || b"-_.:/".contains(&v))
        };
        let actual = reply.actual.filter(|s| valid_id(s));
        if reply.handle.as_deref().is_some_and(|id| !valid_id(id)) {
            return Err(Failure::InvalidOutput);
        }
        let resumed =
            self.session.turns > 0 && reply.handle.is_some() && reply.handle == self.session.handle;
        let session = Session {
            turns: self.session.turns.saturating_add(1),
            handle: reply.handle,
            last_actions: actions.iter().map(|p| p.action.kind().to_owned()).collect(),
        };
        Ok(Outcome::Inferred {
            actions,
            session,
            actual,
            resumed,
        })
    }
    async fn run(&self, tx: mpsc::Sender<agent::Device>, batch: &Batch) -> Result<Outcome> {
        if self.client.is_some() {
            return agent::run(self, tx, batch).await;
        }
        if self.operation != Operation::Test || self.key.is_none() {
            return Err(Failure::Unconfigured);
        }
        let reply = api::turn(self, batch.into()).await?;
        self.checked(batch, reply)
    }
}

fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn key_allowed(k: &str) -> bool {
    (8..=4096).contains(&k.len()) && k.bytes().all(|v| v.is_ascii_graphic())
}
fn conflict() -> Fault {
    Fault(
        StatusCode::CONFLICT,
        "连接状态已变化或另有操作进行中，请刷新后重试。",
    )
}
fn decode<T: serde::de::DeserializeOwned>(input: Value) -> R<T> {
    serde_json::from_value(input).map_err(|_| bad("模型配置格式不正确"))
}

struct Job {
    id: String,
    ticket: String,
    provider: &'static str,
    operation: Operation,
    cancel: Option<oneshot::Sender<()>>,
    device: Option<agent::Device>,
}
struct Runtime {
    assistant: assistant::Feed,
    vision: vision::Hub,
    #[cfg(unix)]
    stream: assistant::obs::hls::Hub,
    pets: pets::Library,
    preferences: preferences::Preferences,
    saved: storage::Saved,
    reports: BTreeMap<String, Value>,
    current: Option<Job>,
    revision: String,
}
pub struct Models {
    // Manual and automatic cues share one encoder. Hold this asynchronous
    // permit through the playback receipt, never the runtime state lock.
    playback: tokio::sync::Mutex<()>,
    directory: Vec<Provider>,
    data: PathBuf,
    inner: Mutex<Runtime>,
}
impl Models {
    pub fn open(data: &Path) -> Self {
        // A corrupt or inaccessible private store must not take down collection or
        // speech. Keep it read-only and surface the error in the model dialog.
        let saved = storage::load(data).unwrap_or_else(|_| storage::Saved::blocked());
        Self {
            playback: Default::default(),
            directory: catalog::directory(),
            data: data.into(),
            inner: Mutex::new(Runtime {
                assistant: Default::default(),
                vision: Default::default(),
                #[cfg(unix)]
                stream: Default::default(),
                pets: pets::Library::open(data),
                preferences: preferences::Preferences::open(data),
                saved,
                reports: Default::default(),
                current: None,
                revision: id(),
            }),
        }
    }
    fn provider(&self, id: &str) -> R<&Provider> {
        self.directory
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| bad("请选择内置的模型厂商或客户端"))
    }
    fn view(&self, state: &Runtime) -> Value {
        let mut rows = Vec::new();
        for p in &self.directory {
            let saved = state.saved.connections.get(p.id);
            let model = saved
                .map(|e| e.model.as_str())
                .filter(|m| p.model(m).is_some())
                .unwrap_or(p.models[0].id);
            let has_key = saved.is_some_and(|s| s.key.is_some());
            let available =
                p.base.is_some() || agent::Client::installed(p.id, &self.data).is_some();
            let defaults = if !available {
                (
                    "unavailable",
                    "部署机未启用隔离客户端，请检查安装和服务配置。",
                )
            } else if p.base.is_none() {
                ("unknown", "已检测到客户端，可检查授权状态。")
            } else if has_key {
                ("configured", "已保存密钥，尚未验证当前模型。")
            } else {
                ("unconfigured", "尚未保存 API Key。")
            };
            let report = state
                .reports
                .get(p.id)
                .cloned()
                .unwrap_or_else(|| json!({"state":defaults.0,"message":defaults.1}));
            let params = saved.map(|s| &s.params);
            let count = saved
                .and_then(|s| s.sessions.get(model))
                .map_or(0, |s| s.turns);
            rows.push(json!({"id":p.id,"name":p.name,"base":p.base,"models":p.models,"available":available,
                "has_key":has_key,"model":model,"params":params,"test_turns":count,"report":report}));
        }
        let job = state.current.as_ref().map(|j| {
            json!({"id":j.id,"provider":j.provider,"operation":j.operation,
            "cancelling":j.cancel.is_none(),"has_code":j.device.is_some()})
        });
        json!({"assistant_active":state.assistant.running(),"providers":rows,"selected":state.saved.selected,"revision":state.revision,"job":job,"blocked":state.saved.blocked})
    }
    fn request(
        &self,
        provider: &Provider,
        model: &catalog::Model,
        current: Option<&storage::Profile>,
        operation: Operation,
        test_session: bool,
    ) -> R<Request> {
        let agent = provider.base.is_none();
        let mut request = Request {
            provider: provider.id,
            model: model.id,
            params: Default::default(),
            session: Default::default(),
            key: None,
            operation,
            client: agent::Client::installed(provider.id, &self.data),
        };
        if agent && request.client.is_none() {
            return Err(bad("当前部署机未启用此客户端"));
        }
        if operation == Operation::Test {
            let s = current
                // The live assistant checks the active model in activate().
                // An observer may select another saved, tested model.
                .filter(|s| {
                    s.model == model.id
                        || (!test_session && s.sessions.get(model.id).is_some_and(|q| q.turns > 0))
                })
                .ok_or_else(|| bad("请先保存要测试的模型配置"))?;
            if !agent && s.key.is_none() {
                return Err(bad("请先保存 API Key"));
            }
            request.key = s.key.clone();
            request.params = model
                .validate(
                    s.params
                        .get(model.id)
                        .ok_or_else(|| bad("请重新保存模型参数"))?,
                )
                .ok_or_else(|| bad("模型参数已更新，请重新保存"))?;
            if test_session {
                request.session = s.sessions.get(model.id).cloned().unwrap_or_default();
            }
        }
        Ok(request)
    }
    fn writable(&self, revision: &str) -> R<std::sync::MutexGuard<'_, Runtime>> {
        let state = self.inner.lock().map_err(|_| internal())?;
        if state.saved.blocked {
            return Err(internal());
        }
        if state.assistant.running() {
            return Err(Fault(
                StatusCode::CONFLICT,
                "请先在互动记录的「助理」中停止助理，再更改模型或授权。",
            ));
        }
        if state.current.is_some() || state.revision != revision {
            return Err(conflict());
        }
        Ok(state)
    }
    fn commit(&self, state: &mut Runtime, saved: storage::Saved) -> R<()> {
        state.preferences.check_target(&saved)?;
        storage::save(&self.data, &saved).map_err(|_| internal())?;
        state.saved = saved;
        state.sync_vision();
        state.revision = id();
        Ok(())
    }
}

pub async fn status(State(app): State<App>) -> R<Json<Value>> {
    let s = app.models.inner.lock().map_err(|_| internal())?;
    Ok(Json(app.models.view(&s)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Configure {
    revision: String,
    provider: String,
    model: String,
    params: Params,
    key: Option<String>,
    #[serde(default)]
    parameters_only: bool,
}
pub async fn configure(State(app): State<App>, Json(input): Json<Value>) -> R<Json<Value>> {
    let req: Configure = decode(input)?;
    let models = &app.models;
    let provider = models.provider(&req.provider)?;
    let params = provider
        .model(&req.model)
        .and_then(|m| m.validate(&req.params))
        .ok_or_else(|| bad("参数或模型不属于该厂商，或参数超出范围"))?;
    if req
        .key
        .as_deref()
        .is_some_and(|k| req.parameters_only || provider.base.is_none() || !key_allowed(k))
    {
        return Err(bad("密钥格式不正确，或此接入方式不使用 API Key"));
    }
    let mut state = models.writable(&req.revision)?;
    let mut saved = state.saved.clone();
    let s = saved.connections.entry(req.provider.clone()).or_default();
    let changed =
        req.key.is_some() || s.model != req.model || s.params.get(&req.model) != Some(&params);
    if let Some(key) = req.key {
        s.key = Some(key);
        s.sessions.clear()
    }
    if !req.parameters_only && provider.base.is_some() && s.key.is_none() {
        return Err(bad("请为当前厂商填写 API Key"));
    }
    s.model = req.model.clone();
    s.params.insert(req.model, params);
    if !req.parameters_only {
        saved.selected = Some(req.provider.clone());
    }
    models.commit(&mut state, saved)?;
    state.assistant.notice = None;
    if changed {
        state.reports.remove(&req.provider);
    }
    Ok(Json(models.view(&state)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    operation: Operation,
    provider: String,
    revision: String,
    model: String,
}

pub async fn action(State(app): State<App>, Json(input): Json<Value>) -> R<Json<Value>> {
    let cmd: Start = decode(input)?;
    let models = &app.models;
    let provider = models.provider(&cmd.provider)?;
    let model = provider
        .model(&cmd.model)
        .ok_or_else(|| bad("模型与厂商不匹配"))?;
    let mut state = models.writable(&cmd.revision)?;
    let current = state.saved.connections.get(provider.id);
    let agent = provider.base.is_none();
    if !agent {
        match cmd.operation {
            Operation::Disconnect => {
                let mut saved = state.saved.clone();
                if let Some(s) = saved.connections.get_mut(provider.id) {
                    s.key = None;
                    s.sessions.clear();
                }
                if saved.selected.as_deref() == Some(provider.id) {
                    saved.selected = None;
                }
                models.commit(&mut state, saved)?;
                state.reports.remove(provider.id);
                return Ok(Json(models.view(&state)));
            }
            Operation::Test => {}
            _ => return Err(bad("此接入方式不支持设备授权")),
        }
    }
    let request = models.request(provider, model, current, cmd.operation, true)?;
    if cmd.operation == Operation::Login && current.is_some_and(|s| !s.sessions.is_empty()) {
        // An account may change. Old conversation ids must not cross authorizations.
        let mut saved = state.saved.clone();
        saved
            .connections
            .get_mut(provider.id)
            .unwrap()
            .sessions
            .clear();
        models.commit(&mut state, saved)?;
    }
    let (stop, cancel) = oneshot::channel();
    let run = id();
    let ticket = id();
    state.assistant.notice = None;
    state.current = Some(Job {
        id: run.clone(),
        ticket: ticket.clone(),
        provider: provider.id,
        operation: cmd.operation,
        cancel: Some(stop),
        device: None,
    });
    state.revision = id();
    let mut response = models.view(&state);
    if cmd.operation == Operation::Login {
        response["ticket"] = json!(ticket)
    }
    drop(state);
    tokio::spawn(async move {
        execute(app, request, run, cancel).await;
    });
    Ok(Json(response))
}

async fn execute(app: App, req: Request, run: String, mut cancel: oneshot::Receiver<()>) {
    let (tx, mut rx) = mpsc::channel(1);
    let timeout = match req.operation {
        Operation::Login => 900,
        Operation::Test => 75,
        _ => 25,
    };
    let outcome = {
        let batch = Batch::sample(&req.session);
        let task = tokio::time::timeout(Duration::from_secs(timeout), req.run(tx, &batch));
        tokio::pin!(task);
        loop {
            tokio::select! {
                biased;
                _=&mut cancel=>break Err(Failure::Cancelled),
                result=&mut task=>break result.unwrap_or(Err(Failure::Timeout)),
                Some(device)=rx.recv()=>{
                    let Ok(mut state)=app.models.inner.lock() else{return};
                    if let Some(job)=state.current.as_mut().filter(|j|j.id==run && j.cancel.is_some()){
                        job.device=Some(device);
                    }
                }
            }
        }
    };
    let Ok(mut state) = app.models.inner.lock() else {
        return;
    };
    let Some(job) = state.current.as_ref().filter(|j| j.id == run) else {
        return;
    };
    let result = if job.cancel.is_none() {
        Err(Failure::Cancelled)
    } else {
        outcome
    };
    state.current = None;
    state.revision = id();
    let mut saved = state.saved.clone();
    let mut changed = false;
    let mut report = match result {
        Ok(Outcome::SignedIn) => {
            json!({"state":"authorized","message":"客户端已登录。可保存模型并测试一次模拟互动。"})
        }
        Ok(Outcome::SignedOut) => {
            if let Some(s) = saved.connections.get_mut(req.provider) {
                s.sessions.clear();
                changed = true;
            }
            if saved.selected.as_deref() == Some(req.provider) {
                saved.selected = None;
                changed = true;
            }
            json!({"state":"signed_out","message":"客户端未登录，请使用设备码授权。"})
        }
        Ok(Outcome::Inferred {
            session,
            actual,
            resumed,
            ..
        }) => {
            let report = json!({"state":"connected","message":"模型验证通过，未播报或发送互动。",
                "actual":actual,"actions":session.last_actions,"resumed":resumed});
            let profile = saved.connections.entry(req.provider.into()).or_default();
            profile.sessions.insert(req.model.into(), session);
            changed = true;
            report
        }
        Err(failure) => {
            if failure == Failure::MissingSession {
                if let Some(session) = saved
                    .connections
                    .get_mut(req.provider)
                    .and_then(|s| s.sessions.get_mut(req.model))
                {
                    session.handle = None;
                    changed = true;
                }
            }
            failure.report()
        }
    };
    if changed && app.models.commit(&mut state, saved).is_err() {
        report = Failure::Storage.report();
    }
    state.reports.insert(req.provider.into(), report);
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Control {
    job: String,
    ticket: Option<String>,
}
pub async fn cancel(State(app): State<App>, Json(input): Json<Value>) -> R<Json<Value>> {
    let input: Control = decode(input)?;
    let mut state = app.models.inner.lock().map_err(|_| internal())?;
    let job = state
        .current
        .as_mut()
        .filter(|j| j.id == input.job && j.operation != Operation::Disconnect)
        .ok_or_else(conflict)?;
    job.device = None;
    let _ = job.cancel.take().ok_or_else(conflict)?.send(());
    Ok(Json(app.models.view(&state)))
}
pub async fn device(State(app): State<App>, Json(input): Json<Value>) -> R<Json<Value>> {
    let input: Control = decode(input)?;
    let state = app.models.inner.lock().map_err(|_| internal())?;
    let job = state
        .current
        .as_ref()
        .filter(|j| {
            j.id == input.job
                && j.operation == Operation::Login
                && input.ticket.as_deref() == Some(&j.ticket)
                && j.cancel.is_some()
        })
        .ok_or_else(conflict)?;
    Ok(Json(json!({"device":job.device})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_job_status_contains_neither_device_nor_ticket() {
        let temp = tempfile::tempdir().unwrap();
        let m = Models::open(temp.path());
        let mut s = m.inner.lock().unwrap();
        let ticket = id();
        let code = id()[..8].to_owned();
        let (cancel, _) = oneshot::channel();
        s.current = Some(Job {
            id: id(),
            ticket: ticket.clone(),
            provider: "codex",
            operation: Operation::Login,
            cancel: Some(cancel),
            device: Some(agent::Device::new("codex", "https://auth.openai.com/", &code).unwrap()),
        });
        let public = m.view(&s);
        assert_eq!(public["job"]["has_code"], true);
        let encoded = public.to_string();
        assert!(
            !encoded.contains(&ticket)
                && !encoded.contains(&code)
                && !encoded.contains("auth.openai.com")
        );
        assert!(m.inner.try_lock().is_err());
        let rev = s.revision.clone();
        drop(s);
        assert!(m.writable(&rev).is_err());
    }
    #[test]
    fn api_summary_restores_only_confirmed_decisions_without_replaying_raw_text() {
        let req = Request {
            provider: "openai",
            model: "gpt-4.1-mini",
            operation: Operation::Test,
            params: Params::default(),
            key: None,
            client: None,
            session: Session {
                turns: 1,
                last_actions: vec!["animate".to_owned()],
                handle: None,
            },
        };
        let b = Batch::sample(&req.session);
        let input: Value = serde_json::from_str(&b.input).unwrap();
        let text=json!({"batch_id":input["batch_id"],"event_ids":["chat-1"],"cancel_pending":[],"actions":[{"type":"bubble","text":"fixture text"}]}).to_string();
        let result = req
            .checked(
                &b,
                Reply {
                    text,
                    actual: Some("returned".into()),
                    handle: None,
                },
            )
            .unwrap();
        let Outcome::Inferred {
            session, resumed, ..
        } = result
        else {
            panic!()
        };
        assert!(!resumed);
        let next = Batch::sample(&session);
        let data: Value = serde_json::from_str(&next.input).unwrap();
        assert_eq!(
            data["history"],
            json!({"completed_turns":2,"last_actions":["bubble"]})
        );
        assert_ne!(input["batch_id"], data["batch_id"]);
        assert!(!next.input.contains("fixture text"));
    }
}
