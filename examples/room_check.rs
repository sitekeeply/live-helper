//! One-shot diagnostics. Never print page text, identities, URLs or chat.
#[cfg(unix)]
#[expect(dead_code, reason = "the one-shot diagnostic skips the OBS renderer")]
#[path = "../src/collection/chromium.rs"]
mod chromium;

#[cfg(unix)]
#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    use anyhow::{ensure, Context};
    use std::time::Duration;
    use tokio::time::timeout;
    let mut args = std::env::args().skip(1);
    let arg = args
        .next()
        .context("用法：room_check <数字房间号 | --self-test>")?;
    ensure!(args.next().is_none(), "只接受一个参数");
    let room = (arg != "--self-test").then_some(arg.as_str());
    let mut browser = chromium::Browser::open(room).await?;
    let result = timeout(Duration::from_secs(16), async {
        if let Some(room) = room {
            let state = browser.inspect(room).await?;
            println!("{}",serde_json::json!({
                "state":state.state,"has_session":state.session.is_some(),
                "player_visible":state.player_visible,"chat_panel_visible":state.chat_panel_visible,
                "chat_list_visible":state.chat_list_visible,
                "chat_rows_visible":state.chat_rows_visible
            }));
        } else {
            ensure!(browser.evaluate("location.href === 'about:blank'").await? == true,"自检异常");
            println!("后台 Chromium 空白页自检通过");
        }
        Ok::<_,anyhow::Error>(())
    }).await;
    if let Some(message) = browser.close().await {
        anyhow::bail!("{message}")
    }
    result.context("页面检查超时")?
}

#[cfg(not(unix))]
fn main() {
    eprintln!("此检查工具需要 Unix 管道。");
    std::process::exit(1);
}
