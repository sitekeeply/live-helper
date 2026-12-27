//! Server-side Chromium controlled over a private pipe. No debugger port, user
//! profile, external scripts or executable paths supplied by the Web UI.
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{env, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStderr, ChildStdin, ChildStdout, Command},
    task::JoinHandle,
    time::timeout,
};

pub fn valid_room(room: &str) -> bool {
    (1..=24).contains(&room.len()) && room.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Unknown,
    Live,
    Offline,
    Ended,
    Blocked,
    #[serde(rename = "login_required")]
    LoginRequired,
    Moved,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageStatus {
    pub state: State,
    pub session: Option<String>,
    #[serde(default)]
    pub player_visible: bool,
    #[serde(default)]
    pub chat_panel_visible: bool,
    #[serde(default)]
    pub chat_list_visible: bool,
    #[serde(default)]
    pub chat_rows_visible: bool,
    pub viewer_count: Option<u64>,
}

pub struct Browser {
    child: Child,
    errors: JoinHandle<Option<&'static str>>,
    _profile: Option<tempfile::TempDir>,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    sequence: u64,
    session: Option<String>,
    frame: String,
    world: Option<u64>,
}

// Browser diagnostics can include sensitive URLs. Return only known reasons.
fn classify_error(line: &str) -> Option<&'static str> {
    if line.contains("live-helper: virtual display unavailable")
        || line.contains("Failed to initialize Wayland")
    {
        Some("无法启动独立虚拟显示器，请检查 GNOME Shell 和 D-Bus。")
    } else if line.contains("Running as root without") {
        Some("Chromium 需要普通账户或独立的临时系统用户。")
    } else if line.contains("No usable sandbox") || line.contains("Failed to move to new namespace")
    {
        Some("Chromium 没有可用的沙箱，请检查浏览器的用户命名空间权限。")
    } else if line.contains("sandbox_host_linux") && line.contains("Operation not permitted") {
        Some("Chromium 沙箱所需的系统调用不可用。")
    } else if line.contains("error while loading shared libraries") {
        Some("Chromium 缺少运行所需的动态库。")
    } else {
        None
    }
}

async fn diagnostics(mut stderr: ChildStderr) -> Option<&'static str> {
    let mut buf = [0u8; 4096];
    let mut line = Vec::new();
    let mut reason = None;
    while let Ok(n) = stderr.read(&mut buf).await {
        if n == 0 {
            break;
        }
        for &byte in &buf[..n] {
            if byte == b'\n' {
                reason = reason.or_else(|| classify_error(&String::from_utf8_lossy(&line)));
                line.clear();
            } else if line.len() < 4096 {
                line.push(byte);
            }
        }
    }
    reason.or_else(|| classify_error(&String::from_utf8_lossy(&line)))
}

fn virtual_display(mode: &str, isolated: bool) -> Result<bool> {
    match mode {
        "" | "headless" => Ok(false),
        "wayland" if isolated => Ok(true),
        "wayland" => bail!("虚拟显示器需要 Linux 和 LIVE_HELPER_CHROMIUM_SYSTEMD=1。"),
        _ => bail!("LIVE_HELPER_CHROMIUM_DISPLAY 只支持 headless 或 wayland。"),
    }
}

impl Browser {
    fn launch(offline: bool, rendering: bool) -> Result<Self> {
        let binary = env::var_os("CHROMIUM_BIN").unwrap_or_else(|| "chromium".into());
        let isolated = cfg!(target_os = "linux")
            && env::var("LIVE_HELPER_CHROMIUM_SYSTEMD").as_deref() == Ok("1");
        // Video frames need a stable surface from the first frame. A desktop
        // compositor can resize a new Wayland window after the first capture.
        let display = !rendering
            && virtual_display(
                &env::var("LIVE_HELPER_CHROMIUM_DISPLAY").unwrap_or_default(),
                isolated,
            )?;
        if display {
            ensure!(
                std::path::Path::new(&binary)
                    .file_name()
                    .is_some_and(|name| name != "chrome-headless-shell"),
                "虚拟显示器需要完整的 Chrome 或 Chromium。"
            );
        }
        let mut profile = None;
        let mut cmd;
        let user_data;
        if isolated {
            // Use Ubuntu's existing Chrome AppArmor profile for Chromium's own
            // sandbox. Each process gets a dynamic user and a fresh private /tmp.
            ensure!(
                std::path::Path::new(&binary).is_absolute(),
                "请配置 Chromium 绝对路径"
            );
            cmd = Command::new("/usr/bin/systemd-run");
            cmd.args([
                "--system",
                "--quiet",
                "--wait",
                "--pipe",
                "--collect",
                "--expand-environment=no",
                "-p",
                "DynamicUser=yes",
                "-p",
                "ProtectHome=yes",
                "-p",
                "ProtectSystem=strict",
                "-p",
                "PrivateTmp=yes",
                "-p",
                "WorkingDirectory=/tmp",
                "-p",
                "AppArmorProfile=chrome",
                "--setenv=HOME=/tmp",
                "--setenv=XDG_CONFIG_HOME=/tmp",
                "--setenv=XDG_CACHE_HOME=/tmp",
            ]);
            if display {
                cmd.args(["-p", "PrivateDevices=yes"]);
            }
            cmd.args(["--", "/bin/sh"]);
            user_data = "/tmp/profile".to_owned();
        } else {
            let dir = tempfile::Builder::new().prefix("live-check-").tempdir()?;
            cmd = Command::new("/bin/sh");
            cmd.env_clear()
                .env("PATH", env::var_os("PATH").unwrap_or_default())
                .env("HOME", dir.path())
                .env("XDG_CONFIG_HOME", dir.path())
                .env("XDG_CACHE_HOME", dir.path())
                .env("TMPDIR", dir.path());
            user_data = dir.path().display().to_string();
            profile = Some(dir);
        }
        // Chromium expects CDP on file descriptors 3 and 4. The script is
        // constant and never receives room data, URLs or text from the page.
        let launcher = if display {
            include_str!("wayland.sh")
        } else {
            r#"exec "$@" 3<&0 4>&1 </dev/null >/dev/null"#
        };
        cmd.args(["-c", launcher, "live-helper"])
            .arg(binary)
            .arg(if display {
                "--ozone-platform=wayland"
            } else {
                "--headless"
            })
            .args([
                "--remote-debugging-pipe",
                "--no-first-run",
                "--disable-extensions",
                "--disable-background-networking",
                "--disable-sync",
                "--disable-breakpad",
                "--disable-crash-reporter",
                "--mute-audio",
                "--disable-gpu",
                "--lang=zh-CN",
                "--window-size=1366,900",
            ])
            .arg(format!("--user-data-dir={user_data}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if offline {
            cmd.arg("--host-resolver-rules=MAP * ~NOTFOUND");
            // Match OBS browser-app.cpp for the muted, offline display tests.
            // Never set an autoplay policy on the room collector.
            #[cfg(test)]
            cmd.arg("--autoplay-policy=no-user-gesture-required");
        }
        let mut child = cmd
            .arg("about:blank")
            .spawn()
            .context("无法启动 Chromium")?;
        let errors = tokio::spawn(diagnostics(
            child.stderr.take().context("无法获取启动诊断")?,
        ));
        let input = child.stdin.take().context("无法写入浏览器")?;
        let output = BufReader::new(child.stdout.take().context("无法读取浏览器")?);
        Ok(Self {
            child,
            errors,
            _profile: profile,
            input,
            output,
            sequence: 0,
            session: None,
            frame: String::new(),
            world: None,
        })
    }

    async fn call(&mut self, method: &str, params: Value, page: bool) -> Result<Value> {
        self.sequence += 1;
        let mut request = json!({"id":self.sequence,"method":method,"params":params});
        if page {
            request["sessionId"] = json!(self.session.as_ref().context("页面尚未连接")?);
        }
        let mut bytes = serde_json::to_vec(&request)?;
        bytes.push(0);
        self.input.write_all(&bytes).await?;
        loop {
            let mut packet = Vec::new();
            (&mut self.output)
                // Only offline canvas captures may carry a full HD PNG.
                .take(if method == "Page.captureScreenshot" {
                    12 * 1024 * 1024
                } else {
                    512 * 1024
                })
                .read_until(0, &mut packet)
                .await?;
            ensure!(packet.pop() == Some(0), "Chromium 通信中断");
            let mut reply: Value = serde_json::from_slice(&packet).context("无法识别浏览器响应")?;
            if reply["id"].as_u64() == Some(self.sequence) {
                ensure!(reply.get("error").is_none(), "Chromium 操作失败 ({method})");
                return Ok(reply["result"].take());
            }
        }
    }

    async fn navigate(&mut self, room: Option<&str>) -> Result<()> {
        let context = self
            .call(
                "Target.createBrowserContext",
                json!({"disposeOnDetach":true}),
                false,
            )
            .await?;
        let ctx = context["browserContextId"]
            .as_str()
            .context("无法创建临时会话")?;
        self.call(
            "Browser.setDownloadBehavior",
            json!({"browserContextId":ctx,"behavior":"deny"}),
            false,
        )
        .await?;
        let target = self
            .call(
                "Target.createTarget",
                json!({"url":"about:blank","browserContextId":ctx}),
                false,
            )
            .await?;
        let attached = self
            .call(
                "Target.attachToTarget",
                json!({"targetId":target["targetId"],"flatten":true}),
                false,
            )
            .await?;
        self.session = Some(
            attached["sessionId"]
                .as_str()
                .context("无法连接页面")?
                .to_owned(),
        );
        if let Some(room) = room {
            let nav = self
                .call(
                    "Page.navigate",
                    json!({"url":format!("https://live.douyin.com/{room}")}),
                    true,
                )
                .await?;
            ensure!(nav.get("errorText").is_none(), "直播页面打开失败");
            self.frame = nav["frameId"]
                .as_str()
                .context("页面没有主框架")?
                .to_owned();
        } else {
            // The virtual desktop may resize a new window while the isolated
            // layout tests are comparing positions across several updates.
            #[cfg(test)]
            self.call(
                "Emulation.setDeviceMetricsOverride",
                json!({"width":1366,"height":768,"deviceScaleFactor":1,"mobile":false}),
                true,
            )
            .await?;
            let tree = self.call("Page.getFrameTree", json!({}), true).await?;
            self.frame = tree["frameTree"]["frame"]["id"]
                .as_str()
                .context("缺少空白页")?
                .to_owned();
        }
        Ok(())
    }

    pub async fn open(room: Option<&str>) -> Result<Self> {
        Self::open_page(room, false).await
    }
    pub(crate) async fn renderer() -> Result<Self> {
        Self::open_page(None, true).await
    }
    async fn open_page(room: Option<&str>, rendering: bool) -> Result<Self> {
        ensure!(room.is_none_or(valid_room), "请输入 1 至 24 位数字房间号");
        let mut browser = Self::launch(room.is_none(), rendering)?;
        let result = timeout(Duration::from_secs(12), browser.navigate(room))
            .await
            .context("打开直播页面超时")
            .and_then(|r| r);
        if let Err(err) = result {
            if let Some(reason) = browser.close().await {
                bail!("{reason}");
            }
            return Err(err);
        }
        Ok(browser)
    }

    // Evaluate only our packaged code in an isolated JS world. A navigation
    // destroys the world. Never reattach an active observer to a different page.
    pub async fn evaluate(&mut self, script: &str) -> Result<Value> {
        if self.world.is_none() {
            let context = self
                .call(
                    "Page.createIsolatedWorld",
                    json!({"frameId":self.frame,"worldName":"LiveHelper"}),
                    true,
                )
                .await?;
            self.world = Some(
                context["executionContextId"]
                    .as_u64()
                    .context("无法创建隔离环境")?,
            );
        }
        let mut result = self
            .call(
                "Runtime.evaluate",
                json!({
                    "expression":script,"contextId":self.world,"returnByValue":true,
                    "silent":true,"timeout":2000
                }),
                true,
            )
            .await?;
        ensure!(
            result.get("exceptionDetails").is_none() && result["result"].get("value").is_some(),
            "页面检查失败"
        );
        Ok(result["result"]["value"].take())
    }

    pub(crate) async fn canvas_size(&mut self, width: u32, height: u32) -> Result<()> {
        self.call(
            "Emulation.setDeviceMetricsOverride",
            json!({"width":width,"height":height,"deviceScaleFactor":1,"mobile":false}),
            true,
        )
        .await?;
        Ok(())
    }
    pub(crate) async fn capture(&mut self) -> Result<Vec<u8>> {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        let image = self
            .call(
                "Page.captureScreenshot",
                json!({"format":"png","fromSurface":true,"optimizeForSpeed":true}),
                true,
            )
            .await?;
        Ok(STANDARD.decode(image["data"].as_str().context("缺少宠物画面")?)?)
    }

    pub async fn inspect(&mut self, room: &str) -> Result<PageStatus> {
        ensure!(valid_room(room), "无效的房间号");
        // Page.navigate can return before the initial about:blank was replaced.
        for _ in 0..20 {
            let tree = self.call("Page.getFrameTree", json!({}), true).await?;
            if tree["frameTree"]["frame"]["url"] != "about:blank" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let install = format!("{}('{}')", include_str!("room.js"), room);
        self.evaluate(&install).await?;
        let mut ready = None;
        for attempt in 0..=20 {
            let report: PageStatus =
                serde_json::from_value(self.evaluate("liveRoom.probe()").await?)?;
            match report.state {
                State::Live if report.chat_list_visible => {
                    ensure!(
                        report.session.as_deref().is_some_and(valid_room),
                        "场次标识无效"
                    );
                    // The empty list shell can precede the initial batch by
                    // several seconds. Let it populate before subscribing so
                    // the initial snapshot does not count as new interaction.
                    // Quiet rooms can still start after the bounded wait.
                    if report.chat_rows_visible && ready == report.session && attempt >= 4 {
                        return Ok(report);
                    }
                    ready = report.session.clone();
                }
                State::Live | State::Unknown => ready = None,
                _ => return Ok(report),
            }
            if attempt == 20 {
                return Ok(report);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        unreachable!()
    }

    pub async fn close(mut self) -> Option<&'static str> {
        let _ = timeout(
            Duration::from_secs(1),
            self.call("Browser.close", json!({}), false),
        )
        .await;
        drop(self.input);
        let exit = match timeout(Duration::from_secs(3), self.child.wait()).await {
            Ok(r) => r.ok(),
            Err(_) => {
                let _ = self.child.kill().await;
                self.child.wait().await.ok()
            }
        };
        if let Ok(Ok(Some(reason))) = timeout(Duration::from_secs(1), self.errors).await {
            return Some(reason);
        }
        match exit.and_then(|s| s.code()) {
            Some(0) => None,
            Some(127) => Some("找不到 Chromium，请检查 CHROMIUM_BIN。"),
            Some(126) => Some("Chromium 无法执行，请检查执行权限。"),
            _ => Some("Chromium 已意外退出，请检查沙箱和运行账户。"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn virtual_display_requires_isolated_service() {
        assert!(!virtual_display("", false).unwrap());
        assert!(!virtual_display("headless", true).unwrap());
        assert!(virtual_display("wayland", true).unwrap());
        assert!(virtual_display("wayland", false).is_err());
        assert!(virtual_display("unknown", true).is_err());
        assert!(classify_error("live-helper: virtual display unavailable").is_some());
    }

    #[test]
    fn fixed_origin_and_sanitized_errors() {
        assert!(valid_room("1"));
        for invalid in ["", "../", "--help", "1?x", "1234567890123456789012345"] {
            assert!(!valid_room(invalid));
        }
        assert!(classify_error("Running as root without --no-sandbox").is_some());
        assert!(classify_error("No usable sandbox!").is_some());
        assert!(classify_error("unrecognized diagnostic").is_none());
    }
}
