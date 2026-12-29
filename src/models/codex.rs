//! Codex app-server v2 over private standard I/O (no listener).
use super::{
    agent::{Client, Device, Pipe},
    decision::{Batch, RULES},
    observer, Failure, Input, Operation, Outcome, Reply, Request, Result,
};
use serde_json::{json, Value};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    sync::mpsc,
};

struct Rpc<'a, R, W> {
    input: W,
    out: BufReader<R>,
    interrupt: &'a mut Option<Value>,
    id: u64,
    queued: std::collections::VecDeque<Value>,
}
impl<'a, R: AsyncRead + Unpin, W: AsyncWrite + Unpin> Rpc<'a, R, W> {
    fn new(reader: R, input: W, interrupt: &'a mut Option<Value>) -> Self {
        Self {
            input,
            out: BufReader::new(reader),
            interrupt,
            id: 0,
            queued: Default::default(),
        }
    }
    async fn line(&mut self, value: &Value) -> Result<()> {
        self.input
            .write_all(format!("{value}\n").as_bytes())
            .await
            .map_err(|_| Failure::Unavailable)
    }
    async fn receive(&mut self) -> Result<Value> {
        let mut bytes = Vec::new();
        (&mut self.out)
            .take(2 * 1024 * 1024)
            .read_until(b'\n', &mut bytes)
            .await
            .map_err(|_| Failure::Unavailable)?;
        if bytes.last() != Some(&b'\n') {
            return Err(Failure::Unavailable);
        }
        let msg: Value = serde_json::from_slice(&bytes).map_err(|_| Failure::InvalidOutput)?;
        // No server-initiated requests: approvals, tools, prompts or credential refresh.
        if msg.get("method").is_some() && msg.get("id").is_some() {
            return Err(Failure::Denied);
        }
        Ok(msg)
    }
    async fn rpc(&mut self, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        self.line(&json!({"id":self.id,"method":method,"params":params}))
            .await?;
        loop {
            let mut msg = self.receive().await?;
            if msg["id"] == self.id {
                if let Some(err) = msg.get("error") {
                    let s = err["message"]
                        .as_str()
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if method == "thread/resume"
                        && (s.contains("not found")
                            || s.contains("no rollout")
                            || s.contains("unknown thread"))
                    {
                        return Err(Failure::MissingSession);
                    }
                    return Err(Failure::classify(&s));
                }
                return msg
                    .get_mut("result")
                    .map(Value::take)
                    .ok_or(Failure::InvalidOutput);
            }
            // The server can send a completion before the call response.
            if matches!(
                msg["method"].as_str(),
                Some(
                    "account/login/completed"
                        | "item/started"
                        | "item/completed"
                        | "turn/completed"
                        | "error"
                )
            ) {
                if self.queued.len() >= 12 {
                    return Err(Failure::InvalidOutput);
                }
                self.queued.push_back(msg)
            }
        }
    }
    async fn notification(&mut self) -> Result<Value> {
        if let Some(msg) = self.queued.pop_front() {
            return Ok(msg);
        }
        self.receive().await
    }
    async fn account(&mut self) -> Result<Outcome> {
        let data = self
            .rpc("account/read", json!({"refreshToken":false}))
            .await?;
        match data.get("account") {
            Some(Value::Null) => Ok(Outcome::SignedOut),
            Some(a) if a["type"] == "chatgpt" => Ok(Outcome::SignedIn),
            _ => Err(Failure::Denied),
        }
    }
    async fn login(&mut self, tx: mpsc::Sender<Device>) -> Result<Outcome> {
        let reply = self
            .rpc("account/login/start", json!({"type":"chatgptDeviceCode"}))
            .await?;
        if reply["type"] != "chatgptDeviceCode" {
            return Err(Failure::Denied);
        }
        let login = reply["loginId"].as_str().ok_or(Failure::InvalidOutput)?;
        *self.interrupt =
            Some(json!({"id":997,"method":"account/login/cancel","params":{"loginId":login}}));
        let device = Device::new(
            "codex",
            reply["verificationUrl"].as_str().unwrap_or_default(),
            reply["userCode"].as_str().unwrap_or_default(),
        )?;
        tx.send(device).await.map_err(|_| Failure::Cancelled)?;
        loop {
            let msg = self.notification().await?;
            let p = &msg["params"];
            if msg["method"] == "account/login/completed" && p["loginId"] == login {
                *self.interrupt = None;
                if p["success"] != true {
                    return Err(Failure::Expired);
                }
                return self.account().await;
            }
        }
    }
    async fn thread(&mut self, req: &Request, isolated: bool) -> Result<Value> {
        let instructions = if isolated { observer::RULES } else { RULES };
        let mut p = json!({"approvalPolicy":"never","sandbox":"read-only","baseInstructions":instructions,
            "config":{"web_search":"disabled","mcp_servers":{},"project_doc_max_bytes":0}});
        if req.model != "default" {
            p["model"] = json!(req.model)
        }
        if let Some(handle) = req.session.handle.as_ref().filter(|_| !isolated) {
            let mut resume = p.clone();
            resume["threadId"] = json!(handle);
            resume["excludeTurns"] = json!(true);
            match self.rpc("thread/resume", resume).await {
                Err(Failure::MissingSession) => {}
                other => return other,
            }
        }
        p["ephemeral"] = json!(isolated);
        self.rpc("thread/start", p).await
    }
    async fn turn<'b>(&mut self, req: &Request, data: impl Into<Input<'b>>) -> Result<Reply> {
        let data = data.into();
        if !matches!(self.account().await?, Outcome::SignedIn) {
            return Err(Failure::Expired);
        }
        let thread = self.thread(req, data.isolated()).await?;
        if thread["sandbox"]["type"] != "readOnly"
            || thread["sandbox"]["networkAccess"] == true
            || thread["approvalPolicy"] != "never"
        {
            return Err(Failure::Denied);
        }
        let tid = thread["thread"]["id"]
            .as_str()
            .ok_or(Failure::InvalidOutput)?;
        let mut args = json!({"threadId":tid,"approvalPolicy":"never",
            "sandboxPolicy":{"type":"readOnly","networkAccess":false},
            "input":[{"type":"text","text":data.text()}],"outputSchema":data.schema()});
        if let Some(url) = data.image() {
            // Inline JPEG crosses the private stdio pipe, never a local
            // pathname or an address the agent must fetch over the network.
            args["input"]
                .as_array_mut()
                .unwrap()
                .push(json!({"type":"image","url":url}));
        }
        if let Some(effort) = req.params.get("effort") {
            args["effort"] = effort.clone()
        }
        let start = self.rpc("turn/start", args).await?;
        let id = start["turn"]["id"].as_str().ok_or(Failure::InvalidOutput)?;
        *self.interrupt =
            Some(json!({"id":998,"method":"turn/interrupt","params":{"threadId":tid,"turnId":id}}));
        let mut final_msg = None;
        loop {
            let notif = self.notification().await?;
            let p = &notif["params"];
            if p["threadId"] != tid {
                continue;
            }
            match notif["method"].as_str() {
                Some("item/completed" | "item/started") if p["turnId"] == id => {
                    let item = &p["item"];
                    match item["type"].as_str() {
                        Some("agentMessage")
                            if notif["method"] == "item/completed"
                                && item["phase"] != "commentary" =>
                        {
                            final_msg = item["text"].as_str().map(str::to_owned);
                        }
                        Some(
                            "agentMessage" | "userMessage" | "reasoning" | "contextCompaction"
                            | "plan",
                        ) => {}
                        _ => return Err(Failure::Denied),
                    }
                }
                Some("turn/completed") if p["turn"]["id"] == id => {
                    *self.interrupt = None;
                    let turn = &p["turn"];
                    if turn["status"] != "completed" {
                        return Err(Failure::classify(&turn["error"].to_string()));
                    }
                    return Ok(Reply {
                        text: final_msg.ok_or(Failure::InvalidOutput)?,
                        actual: thread["model"].as_str().map(str::to_owned),
                        handle: (!data.isolated()).then(|| tid.to_owned()),
                    });
                }
                Some("error") if p["turnId"] == id && p["willRetry"] != true => {
                    return Err(Failure::classify(&p["error"].to_string()))
                }
                _ => {}
            }
        }
    }
}
fn launch(client: &Client) -> Result<Pipe> {
    let mut args = vec![
        "app-server",
        "--listen",
        "stdio://",
        "--forced-login-method",
        "chatgpt",
        "-c",
        "cli_auth_credentials_store=\"file\"",
        "-c",
        "web_search=\"disabled\"",
        "-c",
        "analytics.enabled=false",
    ];
    for feature in [
        "shell_tool",
        "unified_exec",
        "shell_snapshot",
        "browser_use",
        "in_app_browser",
        "apps",
        "plugins",
        "remote_plugin",
        "hooks",
        "multi_agent",
        "skill_mcp_dependency_install",
        "code_mode_host",
        "image_generation",
        "external_agent_memory_import",
    ] {
        args.extend(["--disable", feature])
    }
    client.launch(&args, false)
}

async fn connect(
    pipe: &mut Pipe,
) -> Result<Rpc<'_, tokio::process::ChildStdout, &mut tokio::process::ChildStdin>> {
    let reader = pipe
        .child
        .as_mut()
        .and_then(|c| c.stdout.take())
        .ok_or(Failure::Unavailable)?;
    let input = pipe.input.as_mut().ok_or(Failure::Unavailable)?;
    let mut rpc = Rpc::new(reader, input, &mut pipe.interrupt);
    rpc.rpc(
        "initialize",
        json!({"clientInfo":{"name":"live_helper","version":env!("CARGO_PKG_VERSION")}}),
    )
    .await?;
    rpc.line(&json!({"method":"initialized"})).await?;
    Ok(rpc)
}

pub(super) async fn observe(req: &Request, jpeg: &str) -> Result<Reply> {
    let mut pipe = launch(req.client.as_ref().ok_or(Failure::Unavailable)?)?;
    let result = connect(&mut pipe)
        .await?
        .turn(req, Input::Observe(jpeg))
        .await?;
    pipe.finish().await?;
    Ok(result)
}

pub async fn run(
    client: &Client,
    req: &Request,
    tx: mpsc::Sender<Device>,
    batch: &Batch,
) -> Result<Outcome> {
    let mut pipe = launch(client)?;
    let mut rpc = connect(&mut pipe).await?;
    let result = match req.operation {
        Operation::Login => rpc.login(tx).await,
        Operation::Refresh => rpc.account().await,
        Operation::Disconnect => {
            rpc.rpc("account/logout", Value::Null).await?;
            match rpc.account().await? {
                Outcome::SignedOut => Ok(Outcome::SignedOut),
                _ => Err(Failure::Unavailable),
            }
        }
        Operation::Test => {
            let reply = rpc.turn(req, batch).await?;
            req.checked(batch, reply)
        }
    };
    if result.is_ok() {
        pipe.finish().await?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn lines(input: &[Value]) -> Vec<u8> {
        input
            .iter()
            .map(|v| format!("{v}\n"))
            .collect::<String>()
            .into_bytes()
    }
    fn methods(out: &[u8]) -> Vec<Value> {
        serde_json::Deserializer::from_slice(out)
            .into_iter()
            .map(|item| item.unwrap())
            .collect()
    }
    #[tokio::test]
    async fn device_flow_waits_for_the_right_completion_and_rechecks_account() {
        let code = uuid::Uuid::new_v4().simple().to_string()[..8].to_owned();
        let input = lines(&[
            json!({"method":"account/login/completed","params":{"loginId":"other","success":false}}),
            json!({"id":1,"result":{"type":"chatgptDeviceCode","loginId":"fixture",
                "verificationUrl":"https://auth.openai.com/","userCode":code}}),
            json!({"method":"account/login/completed","params":{"loginId":"fixture","success":true}}),
            json!({"id":2,"result":{"account":{"type":"chatgpt"}}}),
        ]);
        let (mut out, mut stop) = (Vec::new(), None);
        let (tx, mut rx) = mpsc::channel(1);
        let mut rpc = Rpc::new(&input[..], &mut out, &mut stop);
        assert!(matches!(rpc.login(tx).await, Ok(Outcome::SignedIn)));
        assert!(rx.recv().await.unwrap().code == code);
        assert!(stop.is_none());
        let calls = methods(&out);
        assert_eq!(calls[0]["method"], "account/login/start");
        assert_eq!(calls[0]["params"]["type"], "chatgptDeviceCode");
        assert_eq!(calls[1]["method"], "account/read");
    }

    fn request() -> Request {
        Request {
            provider: "codex",
            model: "default",
            params: Default::default(),
            session: Default::default(),
            key: None,
            client: None,
            operation: Operation::Test,
        }
    }
    fn account() -> Value {
        json!({"id":1,"result":{"account":{"type":"chatgpt"}}})
    }
    fn thread(id: u64) -> Value {
        json!({"id":id,"result":{"approvalPolicy":"never","sandbox":{"type":"readOnly","networkAccess":false},"thread":{"id":"unit-test"},"model":"fixture"}})
    }
    #[tokio::test]
    async fn start_resume_and_missing_thread_recovery_are_batch_bound() {
        let mut req = request();
        for i in 0..3 {
            let mut batch = Batch::sample(&req.session);
            if i == 1 {
                batch.image = Some("data:image/jpeg;base64,/9j/2Q==".into());
            }
            let batch_id = serde_json::from_str::<Value>(&batch.input).unwrap()["batch_id"].clone();
            let text = json!({"batch_id":batch_id,"event_ids":["chat-1"],"cancel_pending":[],
                         "actions":[{"type":"animate","action":"wave"}]})
            .to_string();
            let mut notifications = vec![account()];
            if i == 2 {
                notifications.push(json!({"id":2,"error":{"message":"thread not found"}}))
            }
            let id = notifications.len() as u64 + 1;
            notifications.extend([
                thread(id),
                json!({"method":"item/completed","params":{"threadId":"old","turnId":"a","item":{"type":"agentMessage","text":"stale"}}}),
                json!({"method":"item/completed","params":{"threadId":"unit-test","turnId":"a","item":{"type":"agentMessage","text":text}}}),
                json!({"id":id+1,"result":{"turn":{"id":"a"}}}),
                json!({"method":"turn/completed","params":{"threadId":"unit-test","turn":{"id":"a","status":"completed"}}})
            ]);
            let input = lines(&notifications);
            let (mut out, mut stop) = (Vec::new(), None);
            let mut rpc = Rpc::new(&input[..], &mut out, &mut stop);
            let reply = rpc.turn(&req, &batch).await.unwrap();
            let Outcome::Inferred {
                session, actual, ..
            } = req.checked(&batch, reply).unwrap()
            else {
                panic!()
            };
            assert!(stop.is_none());
            assert_eq!(actual.as_deref(), Some("fixture"));
            assert_eq!(session.turns, i + 1);
            assert_eq!(session.last_actions, ["animate"]);
            assert_eq!(session.handle.as_deref(), Some("unit-test"));
            let calls = methods(&out);
            assert_eq!(
                calls[1]["method"],
                if i == 0 {
                    "thread/start"
                } else {
                    "thread/resume"
                }
            );
            if i == 2 {
                assert_eq!(calls[2]["method"], "thread/start")
            }
            let last = calls.last().unwrap();
            assert_eq!(last["method"], "turn/start");
            let parts = last["params"]["input"].as_array().unwrap();
            assert_eq!(parts.len(), if i == 1 { 2 } else { 1 });
            assert_eq!(parts[0]["type"], "text");
            assert!(!parts[0].to_string().contains("data:image"));
            if i == 1 {
                assert_eq!(
                    parts[1],
                    json!({"type":"image","url":"data:image/jpeg;base64,/9j/2Q=="})
                );
                assert_eq!(last["params"]["threadId"], "unit-test");
            }
            assert_eq!(last["params"]["outputSchema"], batch.schema());
            assert_eq!(last["params"]["sandboxPolicy"]["networkAccess"], false);
            req.session = session;
        }
    }
    #[tokio::test]
    async fn observer_never_resumes_or_issues_actions() {
        let mut req = request();
        req.session.handle = Some("never-reuse".into());
        let input = lines(&[
            account(),
            thread(2),
            json!({"id":3,"result":{"turn":{"id":"a"}}}),
            json!({"method":"item/completed","params":{"threadId":"unit-test","turnId":"a",
                "item":{"type":"agentMessage","text":"{\"summary\":\"蓝色卡片\"}"}}}),
            json!({"method":"turn/completed","params":{"threadId":"unit-test","turn":{"id":"a","status":"completed"}}}),
        ]);
        let (mut out, mut stop) = (Vec::new(), None);
        let mut rpc = Rpc::new(&input[..], &mut out, &mut stop);
        let result = rpc
            .turn(&req, Input::Observe("data:image/jpeg;base64,/9j/2Q=="))
            .await
            .unwrap();
        assert!(result.handle.is_none());
        let calls = methods(&out);
        assert_eq!(calls[1]["method"], "thread/start");
        assert_eq!(calls[1]["params"]["ephemeral"], true);
        assert_eq!(calls[1]["params"]["baseInstructions"], observer::RULES);
        assert_eq!(calls[2]["params"]["outputSchema"], observer::schema());
        assert_eq!(calls[2]["params"]["input"][0]["text"], observer::QUESTION);
        assert_eq!(calls[2]["params"]["input"][1]["type"], "image");
        assert!(!String::from_utf8(out).unwrap().contains("never-reuse"));
    }

    #[tokio::test]
    async fn reject_tools_permissions_and_wrong_sandbox() {
        let req = request();
        for bad in [
            json!({"id":2,"method":"item/commandExecution/requestApproval","params":{}}),
            json!({"id":2,"result":{"approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}}}),
            json!({"id":2,"result":{"approvalPolicy":"never","sandbox":{"type":"readOnly","networkAccess":true}}}),
        ] {
            let input = lines(&[account(), bad]);
            let mut stop = None;
            let mut rpc = Rpc::new(&input[..], Vec::new(), &mut stop);
            assert!(matches!(
                rpc.turn(&req, &Batch::sample(&req.session)).await,
                Err(Failure::Denied)
            ));
            assert!(stop.is_none());
        }
        let input = lines(&[
            account(),
            thread(2),
            json!({"id":3,"result":{"turn":{"id":"b"}}}),
            json!({"method":"item/started","params":{"threadId":"unit-test","turnId":"b","item":{"type":"commandExecution"}}}),
        ]);
        let mut stop = None;
        let mut rpc = Rpc::new(&input[..], Vec::new(), &mut stop);
        assert!(matches!(
            rpc.turn(&req, &Batch::sample(&req.session)).await,
            Err(Failure::Denied)
        ));
        assert_eq!(stop.unwrap()["method"], "turn/interrupt");
    }
}
