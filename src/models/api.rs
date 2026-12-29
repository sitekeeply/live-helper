//! One request per helper process. Killing the child closes its socket on
//! cancellation and keeps blocking TLS/DNS work off the Tokio runtime.
use super::{catalog, decision::RULES, observer, Failure, Input, Reply, Request, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{self, Read},
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncWriteExt, process::Command};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    provider: String,
    model: String,
    key: String,
    params: catalog::Params,
    input: String,
    image: Option<String>,
    isolated: bool,
    schema: Value,
}

pub(super) async fn turn(req: &Request, data: Input<'_>) -> Result<Reply> {
    let wire = Wire {
        provider: req.provider.to_owned(),
        model: req.model.to_owned(),
        key: req.key.clone().ok_or(Failure::Unconfigured)?,
        params: req.params.clone(),
        input: data.text().to_owned(),
        image: data.image().map(str::to_owned),
        isolated: data.isolated(),
        schema: data.schema(),
    };
    let mut process = Command::new(std::env::current_exe().map_err(|_| Failure::Unavailable)?);
    process.arg("--model-http-worker").env_clear();
    #[cfg(windows)]
    if let Some(dir) = std::env::var_os("SystemRoot") {
        process.env("SystemRoot", dir);
    }
    let mut child = process
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| Failure::Unavailable)?;
    let body = serde_json::to_vec(&wire).map_err(|_| Failure::Unavailable)?;
    child
        .stdin
        .take()
        .ok_or(Failure::Unavailable)?
        .write_all(&body)
        .await
        .map_err(|_| Failure::Unavailable)?;
    let output = child
        .wait_with_output()
        .await
        .map_err(|_| Failure::Unavailable)?;
    if !output.status.success() {
        return Err(Failure::Unavailable);
    }
    serde_json::from_slice(&output.stdout).map_err(|_| Failure::Unavailable)?
}

pub fn worker() {
    let mut input = Vec::new();
    let result = io::stdin()
        .lock()
        .take(832 * 1024)
        .read_to_end(&mut input)
        .map_err(|_| Failure::InvalidOutput)
        .and_then(|_| serde_json::from_slice::<Wire>(&input).map_err(|_| Failure::InvalidOutput))
        .and_then(|wire| {
            let providers = catalog::directory();
            let p = providers
                .iter()
                .find(|p| p.id == wire.provider)
                .ok_or(Failure::Unconfigured)?;
            let base = p.base.ok_or(Failure::Unconfigured)?;
            let body = wire.body(p)?;
            post(&format!("{base}/chat/completions"), &wire.key, body)
        });
    let _ = serde_json::to_writer(io::stdout().lock(), &result);
}
impl Wire {
    fn body(&self, provider: &catalog::Provider) -> Result<Value> {
        if provider.id != self.provider || provider.base.is_none() || !super::key_allowed(&self.key)
        {
            return Err(Failure::Unconfigured);
        }
        let params = provider
            .model(&self.model)
            .and_then(|m| m.validate(&self.params))
            .ok_or(Failure::Rejected)?;
        let rules = if self.isolated {
            if self.provider != "openai"
                || self.image.is_none()
                || self.schema != observer::schema()
                || self.input != observer::QUESTION
            {
                return Err(Failure::Rejected);
            }
            observer::RULES
        } else {
            RULES
        };
        let mut v = json!({"model":self.model,"messages":[{"role":"system","content":rules},{"role":"user","content":self.input}]});
        if let Some(url) = &self.image {
            if provider.id != "openai" || !url.starts_with("data:image/jpeg;base64,") {
                return Err(Failure::Rejected);
            }
            v["messages"][1]["content"] = json!([
                {"type":"text","text":self.input},
                {"type":"image_url","image_url":{"url":url}}
            ]);
        }
        for (name, value) in params {
            v[name] = value
        }
        match provider.id {
            "openai" => {
                v["response_format"] = json!({"type":"json_schema","json_schema":{
                "name": if self.isolated {"live_helper_observation"} else {"live_helper_decision"},"strict":true,"schema":self.schema}})
            }
            "deepseek" => {
                v["thinking"] = json!({"type":"disabled"});
                v["response_format"] = json!({"type":"json_object"});
            }
            "qwen" => v["enable_thinking"] = json!(false),
            _ => {}
        }
        Ok(v)
    }
}

fn post(url: &str, key: &str, body: Value) -> Result<Reply> {
    let config = ureq::Agent::config_builder()
        .https_only(!cfg!(test) || !url.starts_with("http://127.0.0.1:"))
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(45)))
        .build();
    let mut response = ureq::Agent::new_with_config(config)
        .post(url)
        .header("Authorization", format!("Bearer {key}"))
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .send(body.to_string().as_bytes())
        .map_err(|err| match err {
            ureq::Error::Timeout(_) => Failure::Timeout,
            _ => Failure::Unavailable,
        })?;
    let status = response.status().as_u16();
    match status {
        200 => {}
        401 => return Err(Failure::Expired),
        402 | 429 => return Err(Failure::Limited),
        403 => return Err(Failure::Denied),
        400 | 404 | 422 => return Err(Failure::Rejected),
        408 | 504 => return Err(Failure::Timeout),
        _ => return Err(Failure::Unavailable),
    }
    let raw = response
        .body_mut()
        .with_config()
        .limit(512 * 1024)
        .read_to_vec()
        .map_err(|_| Failure::InvalidOutput)?;
    let data: Value = serde_json::from_slice(&raw).map_err(|_| Failure::InvalidOutput)?;
    let msg = &data["choices"][0]["message"];
    if msg["tool_calls"].as_array().is_some_and(|v| !v.is_empty())
        || !msg["function_call"].is_null()
    {
        return Err(Failure::Denied);
    }
    let text = msg["content"]
        .as_str()
        .filter(|s| s.len() <= 8192)
        .ok_or(Failure::InvalidOutput)?;
    let actual = data["model"]
        .as_str()
        .filter(|x| !x.contains(key))
        .map(str::to_owned);
    Ok(Reply {
        text: text.into(),
        actual,
        handle: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Batch;
    #[test]
    fn every_api_builds_a_model_specific_request() {
        for p in catalog::directory()
            .into_iter()
            .filter(|p| p.base.is_some())
        {
            for model in &p.models {
                let b = Batch::sample(&Default::default());
                let mut wire = Wire {
                    provider: p.id.into(),
                    model: model.id.into(),
                    params: Default::default(),
                    key: uuid::Uuid::new_v4().to_string(),
                    input: b.input.clone(),
                    image: None,
                    isolated: false,
                    schema: b.schema(),
                };
                let body = wire.body(&p).unwrap();
                assert!(!body.to_string().contains(&wire.key));
                assert_eq!(body["model"], model.id);
                assert!(body["tools"].is_null());
                assert_eq!(
                    body.get("max_completion_tokens").is_some(),
                    p.id == "openai"
                );
                if p.id == "claude" || p.id == "kimi" {
                    assert!(body.get("temperature").is_none())
                }
                assert!(body["messages"][1]["content"].is_string());
                wire.image = Some("data:image/jpeg;base64,/9j/2Q==".into());
                if p.id == "openai" {
                    let multi = wire.body(&p).unwrap();
                    let parts = &multi["messages"][1]["content"];
                    assert_eq!(parts[0]["text"], b.input);
                    assert_eq!(
                        parts[1]["image_url"]["url"],
                        "data:image/jpeg;base64,/9j/2Q=="
                    );
                    wire.isolated = true;
                    assert!(wire.body(&p).is_err());
                    wire.input = observer::QUESTION.into();
                    wire.schema = observer::schema();
                    let vision = wire.body(&p).unwrap();
                    assert_eq!(vision["messages"][0]["content"], observer::RULES);
                    assert_eq!(
                        vision["response_format"]["json_schema"]["schema"],
                        observer::schema()
                    );
                    assert_eq!(
                        vision["messages"][1]["content"][0]["text"],
                        observer::QUESTION
                    );
                } else {
                    assert!(matches!(wire.body(&p), Err(Failure::Rejected)));
                }
                wire.image = None;
                wire.provider = "wrong-provider".into();
                assert!(wire.body(&p).is_err());
            }
        }
    }
    #[test]
    fn loopback_transport_maps_errors_and_never_follows_redirects() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        for (status, want) in [
            (200, None),
            (401, Some(Failure::Expired)),
            (429, Some(Failure::Limited)),
            (307, Some(Failure::Unavailable)),
            (403, Some(Failure::Denied)),
            (422, Some(Failure::Rejected)),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/chat/completions", listener.local_addr().unwrap());
            let key = uuid::Uuid::new_v4().to_string();
            let expected = key.clone();
            let handle = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                // Headers and body may arrive in separate reads. Closing with
                // unread request data can reset the socket before the response.
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut reader = BufReader::new((&stream).take(4096));
                let mut ok = false;
                let mut size = None;
                for line in reader.by_ref().lines() {
                    let line = line.unwrap();
                    if line.is_empty() {
                        break;
                    }
                    if let Some((field, value)) = line.split_once(':') {
                        if field.eq_ignore_ascii_case("authorization") {
                            ok = value
                                .trim()
                                .eq_ignore_ascii_case(&format!("Bearer {expected}"));
                        } else if field.eq_ignore_ascii_case("content-length") {
                            size = Some(value.trim().parse::<usize>().unwrap());
                        }
                    }
                }
                let mut payload = vec![0; size.unwrap()];
                reader.read_exact(&mut payload).unwrap();
                assert_eq!(
                    serde_json::from_slice::<Value>(&payload).unwrap(),
                    json!({"model":"example"})
                );
                let body = json!({"model":"returned","choices":[{"message":{"content":"{}"}}]})
                    .to_string();
                write!(stream,"HTTP/1.1 {status} Test\r\nLocation: http://127.0.0.1:9/\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
                ok
            });
            let r = post(&url, &key, json!({"model":"example"}));
            assert!(handle.join().unwrap());
            assert_eq!(r.as_ref().err().copied(), want);
            if let Ok(reply) = r {
                assert_eq!(reply.actual.as_deref(), Some("returned"))
            }
        }
    }
}
