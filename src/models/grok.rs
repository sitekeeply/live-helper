//! Grok Build device flow and a tool-free, single-turn JSON invocation.
use super::{
    agent::{Client, Device},
    decision::{Batch, RULES},
    Failure, Operation, Outcome, Reply, Request, Result,
};
use serde_json::Value;
use tokio::{io::AsyncReadExt, sync::mpsc};

fn parse_status(bytes: &[u8]) -> Result<Outcome> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| Failure::Unavailable)?;
    match value["isAuthenticated"].as_bool() {
        Some(true) => Ok(Outcome::SignedIn),
        Some(false) if value["hasAccessToken"] == true || value["hasRefreshToken"] == true => {
            Err(Failure::Expired)
        }
        Some(false) => Ok(Outcome::SignedOut),
        None => Err(Failure::Unavailable),
    }
}
async fn status(c: &Client) -> Result<Outcome> {
    let (_, out) = c
        .launch(&["--no-auto-update", "whoami", "--format", "json"], false)?
        .collect(&[])
        .await?;
    parse_status(&out)
}

// Grok writes its interactive device prompt to stderr on some releases.
// Parse bounded pipe fragments, never forward the original terminal text.
fn device(data: &[u8], settled: bool) -> Option<Device> {
    let input = String::from_utf8_lossy(data);
    let standalone = input
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .find(|part| {
            part.len() == 9
                && part.as_bytes()[4] == b'-'
                && part
                    .bytes()
                    .enumerate()
                    .all(|(i, ch)| i == 4 || ch.is_ascii_uppercase() || ch.is_ascii_digit())
        });
    input.match_indices("https://").find_map(|(start, _)| {
        let link = input[start..]
            .split(|c: char| {
                c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>')
            })
            .next()?
            .trim_end_matches(['.', ',', ')']);
        let query = link
            .split_once('?')
            .and_then(|(_, q)| q.split('&').find_map(|kv| kv.strip_prefix("user_code=")));
        let code = query.or(standalone)?;
        // Pipes may end a write just before the last digit. Wait for a delimiter
        // or a quiet interval, including CLI versions without a final newline.
        if code.len() < 8 || (!settled && (input.ends_with(code) || input.ends_with(link))) {
            return None;
        }
        Device::new("grok-build", link, code).ok()
    })
}
async fn login(c: &Client, tx: mpsc::Sender<Device>) -> Result<Outcome> {
    let mut p = c.launch(&["--no-auto-update", "login", "--device-auth"], true)?;
    let child = p.child.as_mut().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let (mut a, mut b) = ([0u8; 2048], [0u8; 2048]);
    let (mut done_a, mut done_b, mut sent) = (false, false, false);
    let mut buf = Vec::new();
    let mut waiting = false;
    while !done_a || !done_b {
        let mut settled = false;
        tokio::select! {
            _=tokio::time::sleep(std::time::Duration::from_millis(350)), if waiting && !sent=>{
                settled=true;
            }
            n=stdout.read(&mut a),if !done_a=>{
                let n=n.map_err(|_| Failure::Unavailable)?;
                done_a=n==0;buf.extend_from_slice(&a[..n]);
            }
            n=stderr.read(&mut b),if !done_b=>{
                let n=n.map_err(|_| Failure::Unavailable)?;
                done_b=n==0;buf.extend_from_slice(&b[..n]);
            }
        }
        if buf.len() > 32 * 1024 {
            return Err(Failure::Unavailable);
        }
        if !sent {
            waiting = !settled;
            if let Some(device) = device(&buf, settled) {
                tx.send(device).await.map_err(|_| Failure::Cancelled)?;
                sent = true;
                buf.clear();
            }
        }
    }
    if !p.finish().await? {
        return Err(Failure::classify(&String::from_utf8_lossy(&buf)));
    }
    status(c).await
}

fn parse_reply(ok: bool, bytes: &[u8], handle: String) -> Result<Reply> {
    let data: Value = serde_json::from_slice(bytes).map_err(|_| Failure::InvalidOutput)?;
    if !ok || data["type"] == "error" || data["is_error"] == true {
        return Err(Failure::classify(&data.to_string()));
    }
    if data["tool_calls"].as_array().is_some_and(|v| !v.is_empty()) {
        return Err(Failure::Denied);
    }
    if let Some(id) = data["session_id"]
        .as_str()
        .or_else(|| data["sessionId"].as_str())
    {
        if id != handle {
            return Err(Failure::MissingSession);
        }
    }
    let result = data
        .get("structured_output")
        .filter(|v| !v.is_null())
        .or_else(|| data.get("result"))
        .unwrap_or(&data);
    let text = if let Some(s) = result.as_str() {
        s.into()
    } else {
        result.to_string()
    };
    Ok(Reply {
        text,
        actual: data["model"].as_str().map(String::from),
        handle: Some(handle),
    })
}
async fn turn(client: &Client, req: &Request, batch: &Batch) -> Result<Reply> {
    if !matches!(status(client).await?, Outcome::SignedIn) {
        return Err(Failure::Expired);
    }
    let schema = batch.schema().to_string();
    let mut args = vec![
        "--no-auto-update",
        "--tools",
        "",
        "--deny",
        "*",
        "--permission-mode",
        "dontAsk",
        "--no-memory",
        "--no-plan",
        "--no-subagents",
        "--disable-web-search",
        "--max-turns",
        "1",
        "--system-prompt-override",
        RULES,
        "--json-schema",
        &schema,
        "--output-format",
        "json",
    ];
    if req.model != "default" {
        args.extend(["--model", req.model])
    }
    let handle = match &req.session.handle {
        Some(id) => uuid::Uuid::parse_str(id).map_err(|_| Failure::MissingSession)?,
        None => uuid::Uuid::new_v4(),
    }
    .to_string();
    let switch = if req.session.handle.is_some() {
        "--resume"
    } else {
        "--session-id"
    };
    args.extend([switch, &handle, "-p"]);
    let (ok, out) = client
        .launch(&args, false)?
        .collect(batch.input.as_bytes())
        .await?;
    parse_reply(ok, &out, handle)
}
pub async fn run(
    c: &Client,
    req: &Request,
    tx: mpsc::Sender<Device>,
    batch: &Batch,
) -> Result<Outcome> {
    match req.operation {
        Operation::Login => login(c, tx).await,
        Operation::Refresh => status(c).await,
        Operation::Disconnect => {
            let (ok, _) = c
                .launch(&["--no-auto-update", "logout"], false)?
                .collect(&[])
                .await?;
            if ok && matches!(status(c).await?, Outcome::SignedOut) {
                Ok(Outcome::SignedOut)
            } else {
                Err(Failure::Unavailable)
            }
        }
        Operation::Test => {
            let reply = turn(c, req, batch).await?;
            req.checked(batch, reply)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whoami_can_exit_successfully_without_a_login() {
        assert!(matches!(
            parse_status(br#"{"isAuthenticated":false,"hasAccessToken":false}"#),
            Ok(Outcome::SignedOut)
        ));
        assert!(matches!(
            parse_status(br#"{"isAuthenticated":false,"hasAccessToken":true}"#),
            Err(Failure::Expired)
        ));
    }
    #[test]
    fn only_the_official_device_prompt_is_recognized() {
        let token = uuid::Uuid::new_v4().simple().to_string();
        let s = format!(
            "Open https://accounts.x.ai/oauth2/device?user_code={}-{}",
            &token[..4],
            &token[4..8]
        );
        assert!(device(s.as_bytes(), false).is_none());
        assert!(device(s.as_bytes(), true).is_some());
        let msg = format!("{s}\n");
        assert!(device(msg.as_bytes(), false).is_some());
        assert!(device(
            msg.replace("accounts.x.ai", "unsafe.invalid").as_bytes(),
            true
        )
        .is_none());
    }

    #[test]
    fn grok_validates_originating_session_and_rejects_tools() {
        let handle = uuid::Uuid::new_v4().to_string();
        let record = serde_json::json!({"type":"result","session_id":handle,"model":"fixture","structured_output":{"actions":[]}});
        let bytes = serde_json::to_vec(&record).unwrap();
        let actual = parse_reply(true, &bytes, handle.clone()).unwrap();
        assert_eq!(actual.text, r#"{"actions":[]}"#);
        assert_eq!(actual.actual.as_deref(), Some("fixture"));
        assert!(matches!(
            parse_reply(true, &bytes, uuid::Uuid::new_v4().to_string()),
            Err(Failure::MissingSession)
        ));
        assert!(matches!(
            parse_reply(true, br#"{"tool_calls":[{}]}"#, handle.clone()),
            Err(Failure::Denied)
        ));
        assert!(matches!(
            parse_reply(false, br#"{"error":"rate limit"}"#, handle),
            Err(Failure::Limited)
        ));
    }
}
