//! Official clients only. Each service instance and provider has a different
//! OS-owned state directory. No personal profile, project tree or inherited key.
use super::{Failure, Operation, Outcome, Request, Result};
use axum::http::Uri;
use serde::Serialize;
use serde_json::Value;
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::{Child, ChildStdin, Command},
    sync::mpsc,
};

pub struct Client {
    bin: PathBuf,
    scope: String,
}
impl Client {
    pub fn installed(provider: &str, data: &std::path::Path) -> Option<Self> {
        if !cfg!(target_os = "linux")
            || std::env::var("LIVE_HELPER_AGENT_SYSTEMD").as_deref() != Ok("1")
        {
            return None;
        }
        let client = Self::profile(provider, data)?;
        (client.bin.is_file() && std::path::Path::new("/usr/bin/systemd-run").is_file())
            .then_some(client)
    }

    fn profile(provider: &str, data: &std::path::Path) -> Option<Self> {
        use sha2::{Digest, Sha256};
        let name = match provider {
            "codex" => "codex",
            "grok-build" => "grok",
            _ => return None,
        };
        let bin = PathBuf::from("/opt/live-helper/agents").join(name);
        let digest = format!("{:x}", Sha256::digest(data.as_os_str().as_encoded_bytes()));
        Some(Self {
            bin,
            scope: format!("{name}-{}", &digest[..16]),
        })
    }

    pub fn launch(&self, args: &[&str], capture_stderr: bool) -> Result<Pipe> {
        let unit = format!("lh-model-{}.service", uuid::Uuid::new_v4().simple());
        Pipe::spawn(self.command(&unit, args), Some(unit), capture_stderr)
    }

    fn command(&self, unit: &str, args: &[&str]) -> Command {
        // Each launch keeps its own unit for cancellation. The dynamic user
        // must instead follow the shared profile: concurrent chat and vision
        // units would otherwise take ownership of each other's 0700 state.
        let state = format!("live-helper-{}", self.scope);
        let home = format!("/var/lib/{state}");
        let mut cmd = Command::new("/usr/bin/systemd-run");
        cmd.env_clear()
            .args([
                "--system",
                "--quiet",
                "--wait",
                "--pipe",
                "--collect",
                "--expand-environment=no",
            ])
            .arg(format!("--unit={unit}"))
            .args([
                "-p",
                "DynamicUser=yes",
                "-p",
                "PrivateTmp=yes",
                "-p",
                "PrivateDevices=yes",
                "-p",
                "ProtectHome=yes",
                "-p",
                "ProtectSystem=strict",
                "-p",
                "NoNewPrivileges=yes",
                "-p",
                "RestrictSUIDSGID=yes",
                "-p",
                "LimitCORE=0",
                "-p",
                "StateDirectoryMode=0700",
                "-p",
                "WorkingDirectory=/tmp",
                "-p",
                "NoExecPaths=/",
                "-p",
                "ProtectProc=invisible",
                "-p",
                "RuntimeMaxSec=960",
                "-p",
                "TasksMax=128",
                "-p",
                "MemoryMax=1G",
                "-p",
                "UnsetEnvironment=OPENAI_API_KEY XAI_API_KEY CODEX_API_KEY ANTHROPIC_API_KEY",
            ])
            .arg("-p")
            .arg(format!("User=lh-{}", self.scope))
            .arg("-p")
            .arg(format!("StateDirectory={state}"))
            .arg("-p")
            .arg(format!("ExecPaths={}", self.bin.display()))
            .arg(format!("--setenv=HOME={home}"))
            .args([
                "--setenv=NO_COLOR=1",
                "--setenv=TERM=dumb",
                "--setenv=LANG=C.UTF-8",
            ])
            .arg("--")
            .arg(&self.bin)
            .args(args);
        cmd
    }
}

pub struct Pipe {
    pub child: Option<Child>,
    pub input: Option<ChildStdin>,
    unit: Option<String>,
    pub interrupt: Option<Value>,
}
impl Pipe {
    pub fn spawn(mut cmd: Command, unit: Option<String>, capture: bool) -> Result<Self> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if capture {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| Failure::Unavailable)?;
        let input = child.stdin.take();
        Ok(Self {
            child: Some(child),
            input,
            unit,
            interrupt: None,
        })
    }
    pub async fn send(&mut self, bytes: &[u8]) -> Result<()> {
        self.input
            .as_mut()
            .ok_or(Failure::Unavailable)?
            .write_all(bytes)
            .await
            .map_err(|_| Failure::Unavailable)
    }
    pub async fn finish(&mut self) -> Result<bool> {
        self.input.take();
        let status = self
            .child
            .as_mut()
            .unwrap()
            .wait()
            .await
            .map_err(|_| Failure::Unavailable)?;
        self.unit.take();
        self.child.take();
        Ok(status.success())
    }
    pub async fn collect(mut self, stdin: &[u8]) -> Result<(bool, Vec<u8>)> {
        self.send(stdin).await?;
        self.input.take();
        let out = self
            .child
            .as_mut()
            .unwrap()
            .stdout
            .take()
            .ok_or(Failure::Unavailable)?;
        let bytes = bounded(out, 256 * 1024).await?;
        let ok = self.finish().await?;
        Ok((ok, bytes))
    }
}
impl Drop for Pipe {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let mut stdin = self.input.take();
        let interrupt = self.interrupt.take();
        let unit = self.unit.take();
        // An outer timeout or cancel must not leave a login or inference unit active.
        tokio::spawn(async move {
            let _ = tokio::time::timeout(Duration::from_millis(650), async {
                if let (Some(pipe), Some(stop)) = (stdin.as_mut(), interrupt) {
                    let _ = pipe.write_all(format!("{stop}\n").as_bytes()).await;
                }
                drop(stdin);
                let _ = child.wait().await;
            })
            .await;
            if let Some(name) = unit {
                let _ = Command::new("/usr/bin/systemctl")
                    .args(["stop", "--no-block", &name])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await;
            }
            let _ = child.kill().await;
        });
    }
}
async fn bounded(r: impl AsyncRead + Unpin, limit: u64) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    r.take(limit + 1)
        .read_to_end(&mut buf)
        .await
        .map_err(|_| Failure::Unavailable)?;
    if buf.len() as u64 > limit {
        return Err(Failure::InvalidOutput);
    }
    Ok(buf)
}

#[derive(Serialize, Clone)]
pub struct Device {
    pub url: String,
    pub code: String,
}
impl Device {
    pub fn new(provider: &str, url: &str, code: &str) -> Result<Self> {
        let uri = url.parse::<Uri>().map_err(|_| Failure::Denied)?;
        let host = uri.authority().map(|a| a.as_str()).unwrap_or_default();
        let valid = match provider {
            "codex" => matches!(host, "auth.openai.com" | "chatgpt.com"),
            "grok-build" => matches!(
                host,
                "accounts.x.ai" | "accounts.grok.com" | "grok.com" | "auth.x.ai" | "auth.grok.com"
            ),
            _ => false,
        };
        if !valid
            || uri.scheme_str() != Some("https")
            || url.len() > 1024
            || url.contains('\\')
            || !(4..=24).contains(&code.len())
            || !code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(Failure::Denied);
        }
        Ok(Self {
            url: url.into(),
            code: code.into(),
        })
    }
}

pub async fn run(req: &Request, tx: mpsc::Sender<Device>, batch: &super::Batch) -> Result<Outcome> {
    let client = req.client.as_ref().ok_or(Failure::Unavailable)?;
    let outcome = match req.provider {
        "codex" => super::codex::run(client, req, tx, batch).await?,
        "grok-build" => super::grok::run(client, req, tx, batch).await?,
        _ => return Err(Failure::Unavailable),
    };
    if matches!(req.operation, Operation::Login) && matches!(outcome, Outcome::SignedOut) {
        return Err(Failure::Expired);
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simultaneous_units_share_only_their_own_profile_identity() {
        let settings = |provider, data: &str, unit| {
            let client = Client::profile(provider, std::path::Path::new(data)).unwrap();
            let cmd = client.command(unit, &[]);
            let args = cmd
                .as_std()
                .get_args()
                .map(|v| v.to_str().unwrap())
                .collect::<Vec<_>>();
            let field = |prefix: &str| {
                let mut values = args.iter().filter_map(|v| v.strip_prefix(prefix));
                let value = values.next().unwrap().to_owned();
                assert!(values.next().is_none());
                value
            };
            assert_eq!(field("--unit="), unit);
            assert!(args.contains(&"DynamicUser=yes"));
            assert!(args.contains(&"StateDirectoryMode=0700"));
            assert!(args.contains(&"PrivateTmp=yes"));
            let user = field("User=");
            let state = field("StateDirectory=");
            assert!(user.len() <= 31);
            assert_eq!(field("--setenv=HOME="), format!("/var/lib/{state}"));
            (user, state)
        };
        let main = settings("codex", "abc", "main.service");
        let vision = settings("codex", "abc", "vision.service");
        assert_eq!(main, vision);
        // Existing connections must keep the original profile path.
        assert_eq!(main.1, "live-helper-codex-ba7816bf8f01cfea");
        assert_eq!(main.0, "lh-codex-ba7816bf8f01cfea");
        for other in [
            settings("codex", "other", "other.service"),
            settings("grok-build", "abc", "grok.service"),
        ] {
            assert_ne!(other.0, main.0);
            assert_ne!(other.1, main.1);
        }
    }

    #[test]
    fn device_urls_are_provider_bound() {
        let code = uuid::Uuid::new_v4().simple().to_string();
        let c = &code[..8];
        for url in [
            "http://auth.openai.com/",
            "https://auth.openai.com.example.org/",
            "https://auth.openai.com@invalid/",
            "https://accounts.x.ai/",
        ] {
            assert!(Device::new("codex", url, c).is_err());
        }
        assert!(Device::new("codex", "https://auth.openai.com/", c).is_ok());
        assert!(Device::new("grok-build", "https://accounts.x.ai/", c).is_ok());
    }
}
