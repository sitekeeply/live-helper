//! DOM source for the signed-out public room page. The browser and all of
//! its state belong to one check or one manually started subscription.
use super::{
    chromium::{Browser, PageStatus, State},
    conflict, valid_room, Detection, Frame, Kind, PageStats, Payload, Status,
};
use crate::{bad, Fault, R};
use axum::http::StatusCode;
use serde::Deserialize;
use std::time::Duration;
use tokio::time::{sleep, timeout};

const LOGIN_REQUIRED: &str = "后台直播页要求登录，当前访客会话无法继续。请在恢复访问后重新检测。";
const VERIFICATION_REQUIRED: &str = "页面要求验证，已关闭浏览器。";

pub(super) fn needs_access(error: &Fault) -> bool {
    matches!(error.1, LOGIN_REQUIRED | VERIFICATION_REQUIRED)
}

fn problem(message: &'static str) -> Fault {
    Fault(StatusCode::BAD_GATEWAY, message)
}

fn interrupted() -> Fault {
    problem("后台浏览器通信中断，请重新检测房间。")
}

async fn inspect(room: &str) -> R<(Browser, PageStatus)> {
    let mut browser = Browser::open(Some(room)).await.map_err(|error| {
        let message = error
            .downcast_ref::<&'static str>()
            .copied()
            .unwrap_or("无法启动后台浏览器，请检查 CHROMIUM_BIN 和浏览器沙箱。");
        problem(message)
    })?;
    let status = timeout(Duration::from_secs(14), browser.inspect(room)).await;
    match status {
        Ok(Ok(page)) => Ok((browser, page)),
        failure => {
            let diagnostic = browser.close().await;
            Err(problem(diagnostic.unwrap_or(if failure.is_err() {
                "房间页面加载超时，未启动采集。"
            } else {
                "无法读取直播页状态，未启动采集。"
            })))
        }
    }
}

fn apply(report: &mut Detection, page: PageStatus) {
    let previous_session = report.session_id.take();
    report.status = Status::Unknown;
    let previous_count = report.viewer_count.take();
    report.access_required = matches!(
        page.state,
        State::Blocked | State::LoginRequired | State::Moved
    );
    report.source = false;
    report.capabilities.clear();
    report.browser = true;
    report.detail = Some(match page.state {
        State::Live if previous_session.is_some() && previous_session != page.session => {
            "检测期间直播场次已变化，请重新检测。"
        }
        State::Live => {
            report.status = Status::Live;
            report.viewer_count = page.viewer_count.or(previous_count);
            if page.chat_list_visible
                && page.chat_panel_visible
                && page.session.as_deref().is_some_and(valid_room)
            {
                report.session_id = page.session;
                report.source = true;
                report.capabilities = vec![Kind::Chat, Kind::Join, Kind::Gift];
                if page.chat_rows_visible {
                    "直播中，已看到聊天行。启动后接收网页新增的聊天、进场和送礼提示。"
                } else {
                    "直播中，聊天列表已加载，暂未看到消息行。启动后等待新的互动。"
                }
            } else {
                "房间正在直播，但未确认场次或聊天列表，暂时无法启动采集。"
            }
        }
        State::Ended => {
            report.status = Status::Ended;
            "直播已结束。下次开播后请重新检测。"
        }
        State::Offline => {
            report.status = Status::Offline;
            "主播暂未开播。开播后请重新检测。"
        }
        State::Blocked => VERIFICATION_REQUIRED,
        State::LoginRequired => LOGIN_REQUIRED,
        State::Moved => "页面房间或场次与目标不符，已关闭浏览器。",
        State::Unknown if page.player_visible => "播放器可见，未确认目标房间开播。请稍后重新检测。",
        State::Unknown => "未找到可核实的房间状态，已关闭浏览器。",
    });
}

pub(super) async fn check(mut report: Detection) -> Detection {
    report.browser = true;
    match inspect(&report.room_id).await {
        Ok((browser, page)) => {
            let _ = browser.close().await;
            apply(&mut report, page);
        }
        Err(error) => report.detail = Some(error.1),
    }
    report
}

pub(super) struct Subscription {
    browser: Browser,
    room: String,
    session: String,
    pub(super) stats: Option<PageStats>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    state: String,
    session: Option<String>,
    stats: Option<PageStats>,
    #[serde(default)]
    events: Vec<Payload>,
}

impl Subscription {
    pub(super) async fn connect(report: &mut Detection, expected: &str) -> R<Self> {
        if !valid_room(expected) {
            return Err(bad("请先检测并确认当前直播场次。"));
        }
        let (browser, page) = inspect(&report.room_id).await?;
        apply(report, page);
        if !report.source || report.session_id.as_deref() != Some(expected) {
            let _ = browser.close().await;
            return Err(if report.source {
                conflict()
            } else {
                bad(report.detail.unwrap_or("请重新检测房间。"))
            });
        }
        Ok(Self {
            browser,
            room: report.room_id.clone(),
            session: expected.to_owned(),
            stats: None,
        })
    }

    pub(super) async fn subscribe(&mut self) -> R<()> {
        let ack = timeout(
            Duration::from_secs(4),
            self.browser.evaluate(include_str!("observe.js")),
        )
        .await
        .map_err(|_| interrupted())?
        .map_err(|_| interrupted())?;
        match ack["state"].as_str() {
            Some("live") if ack["session"].as_str() == Some(&self.session) => Ok(()),
            Some("login_required") => Err(bad(LOGIN_REQUIRED)),
            Some("blocked") => Err(bad(VERIFICATION_REQUIRED)),
            _ => Err(conflict()),
        }
    }

    pub(super) async fn next(&mut self) -> Result<Vec<Frame>, &'static str> {
        sleep(Duration::from_millis(450)).await;
        let output = timeout(
            Duration::from_secs(5),
            self.browser.evaluate("takeLiveEvents()"),
        )
        .await
        .map_err(|_| "disconnected")?
        .map_err(|_| "disconnected")?;
        let batch: Batch = serde_json::from_value(output).map_err(|_| "invalid")?;
        match batch.state.as_str() {
            "live"
                if batch.session.as_deref() == Some(&self.session) && batch.events.len() <= 256 => {
            }
            "ended" => return Err("ended"),
            "changed" => return Err("changed"),
            "blocked" => return Err("blocked"),
            "login_required" => return Err("login_required"),
            "limit" => return Err("limit"),
            "disconnected" => return Err("disconnected"),
            _ => return Err("invalid"),
        }
        self.stats = batch.stats;
        batch
            .events
            .into_iter()
            .map(|payload| {
                if !matches!(
                    payload,
                    Payload::Chat { .. } | Payload::Join { .. } | Payload::Gift { .. }
                ) {
                    return Err("invalid");
                }
                Ok(Frame {
                    room_id: self.room.clone(),
                    session_id: self.session.clone(),
                    payload,
                })
            })
            .collect()
    }

    pub(super) async fn close(self) {
        let _ = self.browser.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Detection {
        Detection {
            room_id: "1".into(),
            status: Status::Unknown,
            session_id: None,
            capabilities: vec![],
            source: false,
            browser: false,
            detail: None,
            viewer_count: None,
            access_required: false,
        }
    }

    #[test]
    fn only_a_confirmed_live_page_with_a_list_offers_interaction() {
        for state in [
            State::Live,
            State::Unknown,
            State::Blocked,
            State::LoginRequired,
            State::Ended,
            State::Offline,
            State::Moved,
        ] {
            for list in [false, true] {
                for session in [None, Some("2".to_owned())] {
                    let mut result = report();
                    let available = state == State::Live && list && session.is_some();
                    apply(
                        &mut result,
                        PageStatus {
                            state,
                            session,
                            player_visible: true,
                            chat_panel_visible: true,
                            chat_list_visible: list,
                            chat_rows_visible: false,
                            viewer_count: Some(14),
                        },
                    );
                    assert!(result.browser);
                    assert_eq!(result.viewer_count, (state == State::Live).then_some(14));
                    assert_eq!(result.source, available);
                    assert_eq!(result.session_id.is_some(), available);
                    assert_eq!(result.capabilities.len(), if available { 3 } else { 0 });
                    if state == State::Ended {
                        assert!(result.status == Status::Ended)
                    }
                }
            }
        }
    }

    #[test]
    fn mixed_sessions_never_enable_start() {
        let mut result = report();
        result.session_id = Some("1".to_owned());
        apply(
            &mut result,
            PageStatus {
                state: State::Live,
                session: Some("2".to_owned()),
                player_visible: true,
                chat_panel_visible: true,
                chat_list_visible: true,
                chat_rows_visible: true,
                viewer_count: Some(14),
            },
        );
        assert!(result.status == Status::Unknown && result.session_id.is_none());
        assert!(!result.source && result.capabilities.is_empty());
    }

    // Isolated DOM contract test. Only about:blank is opened. No HTTP,
    // platform data, user profile, service, saved event or proxy is involved.
    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_collection_view() -> anyhow::Result<()> {
        let mut browser = Browser::open(None).await?;
        // The fixture intercepts the console's status calls inside about:blank.
        // Drive the real timer callback on demand, without a running service.
        browser
            .evaluate(include_str!("../../tests/collection-ui.js"))
            .await?;
        let code = format!(
            "{};\n{}\ntrue",
            include_str!("../../static/models.js"),
            include_str!("../../static/live.js")
        );
        browser.evaluate(&code).await?;
        for step in [
            "waiting",
            "empty",
            "changes",
            "countOnly",
            "pendingBody",
            "messages",
            "giftTab",
            "filters",
            "assistantTab",
            "assistantConsent",
            "assistantResponses",
            "assistantAnchor",
            "continuousStart",
            "changeVoice",
            "continuousStop",
            "assistantReturn",
            "reading",
            "newRow",
            "stopped",
            "guestStop",
        ] {
            for _ in 0..50 {
                if browser.evaluate("snapshotRead()").await? == true {
                    break;
                }
                sleep(Duration::from_millis(10)).await;
            }
            let check = format!("verifyStep('{step}')");
            assert_eq!(browser.evaluate(&check).await?, true, "{step}");
        }
        assert!(browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_model_panel() -> anyhow::Result<()> {
        let mut browser = Browser::open(None).await?;
        let script = format!(
            "{};\n{}",
            include_str!("../../static/models.js"),
            include_str!("../../tests/models-ui.js")
        );
        assert_eq!(browser.evaluate(&script).await?, true);
        for _ in 0..80 {
            let result = browser.evaluate("modelCheck").await?;
            if result != "running" {
                assert_eq!(result, "ok");
                assert!(browser.close().await.is_none());
                return Ok(());
            }
            sleep(Duration::from_millis(25)).await;
        }
        anyhow::bail!("model panel test did not finish")
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_obs_source() -> anyhow::Result<()> {
        let mut browser = Browser::open(None).await?;
        let script = format!(
            "const overlayPage={};\n{};\n{};\n{};\n{};\ncheckOverlay().then(()=>overlayResult='ok',e=>overlayResult=e.message);true",
            serde_json::to_string(include_str!("../../static/overlay.html"))?,
            include_str!("../../tests/overlay-ui.js"),
            include_str!("../../static/pet-player.js"),
            include_str!("../../static/captions.js"),
            include_str!("../../static/overlay.js")
        );
        browser.evaluate(&script).await?;
        for _ in 0..240 {
            let result = browser.evaluate("globalThis.overlayResult||''").await?;
            if result != "" {
                assert!(browser.close().await.is_none());
                assert_eq!(result, "ok");
                return Ok(());
            }
            sleep(Duration::from_millis(30)).await;
        }
        anyhow::bail!("overlay test timeout")
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_pet_preview() -> anyhow::Result<()> {
        let mut browser = Browser::open(None).await?;
        let script = format!(
            "{};\n{};\n{};\n{};\n{};\n{};\n{};\ncheckPets().then(()=>petCheck='ok',e=>petCheck=e.message);true",
            include_str!("../../tests/pets-ui.js"),
            include_str!("../../static/pet-player.js"),
            include_str!("../../static/captions.js"),
            include_str!("../../static/caption-editor.js"),
            include_str!("../../static/pets.js"),
            include_str!("../../static/stream-preview.js"),
            include_str!("../../static/live.js")
        );
        assert_eq!(browser.evaluate(&script).await?, true);
        // Allow the server-side draft debounce and the deliberately
        // delayed multi-row asset recovery checks to finish.
        for _ in 0..240 {
            let result = browser.evaluate("petCheck").await?;
            if result != "running" {
                assert_eq!(result, "ok");
                assert!(browser.close().await.is_none());
                return Ok(());
            }
            sleep(Duration::from_millis(25)).await;
        }
        anyhow::bail!("pet preview test did not finish")
    }

    async fn offline_room() -> anyhow::Result<Subscription> {
        let mut browser = Browser::open(None).await?;
        let script = format!(
            "(location=>({})('1'))({{origin:'https://live.douyin.com',pathname:'/1'}})",
            include_str!("room.js")
        );
        browser.evaluate(&script).await?;
        browser.evaluate(r#"(() => {
            const el=(tag,cls,text='') => {
                const n=document.createElement(tag); n.className=cls; n.textContent=text;return n
            }
            const s=el('script','')
            s.type='application/json'
            document.head.append(s)
            globalThis.setInfo=(n,id='2',rid='1')=>{
                const room={id_str:id,status:n,title:'" } { \\ '}
                s.textContent='self.__pace_f.push('+JSON.stringify([1,JSON.stringify({roomStore:{roomInfo:{web_rid:rid,roomId:id,room}}})])+')'
            }
            setInfo(2)
            const parent=el('div','')
            parent.id='chatroom'
            const feed=el('div','webcast-chatroom___list')
            parent.append(feed)
            document.body.append(parent)
            globalThis.addRow=(id,type,text)=>{
                const row=el('div','webcast-chatroom___item')
                if(id) row.dataset.msgId=id
                row.append(el('span','webcast-chatroom___nickname','N：'),el('span','webcast-chatroom___'+type,text))
                feed.append(row)
                return row
            }
            globalThis.slot=addRow('old','content-with-emoji-text','old')
            return true
        })()"#).await?;
        assert_eq!(browser.evaluate("liveRoom.probe().state").await?, "live");
        Ok(Subscription {
            browser,
            room: "1".to_owned(),
            session: "2".to_owned(),
            stats: None,
        })
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_chromium_lifecycle() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(
                r#"(() => {
            addRow('old','content-with-emoji-text','old')
            const row=addRow('new','content-with-emoji-text','直播已结束')
            row.firstElementChild.dataset.userId='112233'
            row.parentElement.append(row)
            addRow(null,'display-text','进入了直播间').dataset.id='transient-banner'
            addRow(null,'display-text','为主播点赞了')
            addRow(null,'content-with-emoji-text','进入了直播间')
            return true
        })()"#,
            )
            .await?;
        let batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 3);
        let stats = sub.stats.unwrap();
        assert_eq!(stats.candidate_rows, 5);
        assert!(stats.new_nodes >= 5);
        assert_eq!(stats.visible_rows, 6);
        assert!(!stats.input_present);
        assert!(
            matches!(&batch[0].payload,Payload::Chat{event_id,text,..} if event_id=="msg:new" && text=="直播已结束")
        );
        assert!(
            matches!(&batch[0].payload,Payload::Chat{viewer_id:Some(key),..} if key=="uid:112233")
        );
        assert!(matches!(
            &batch[1].payload,
            Payload::Join {
                viewer_id: None,
                ..
            }
        ));
        assert!(matches!(
            &batch[2].payload,
            Payload::Chat {
                viewer_id: None,
                ..
            }
        ));
        assert!(sub.next().await.unwrap().is_empty());
        sub.browser.evaluate("setInfo(4);document.body.append(Object.assign(document.createElement('p'),{textContent:'直播已结束'}));true").await?;
        assert_eq!(
            sub.browser.evaluate("liveRoom.probe().state").await?,
            "ended"
        );
        sub.browser
            .evaluate("document.body.lastChild.remove();setInfo(2,'3','9');true")
            .await?;
        assert_eq!(
            sub.browser.evaluate("liveRoom.probe().state").await?,
            "unknown"
        );
        sub.browser.evaluate("document.body.append(Object.assign(document.createElement('p'),{id:'captcha',textContent:'!'}));true").await?;
        assert!(matches!(sub.next().await, Err("blocked")));
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_delayed_guest_login() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(include_str!("../../tests/collection-login.js"))
            .await?;
        let chat = sub.next().await.unwrap();
        assert_eq!(chat.len(), 1);
        assert!(
            matches!(&chat[0].payload, Payload::Chat { text, .. } if text == "登录后继续观看直播")
        );
        sub.browser.evaluate("delayLogin()").await?;
        assert!(matches!(sub.next().await, Err("login_required")));
        assert_eq!(
            sub.browser.evaluate("liveRoom.probe().state").await?,
            "login_required"
        );
        // A closed overlay must not release buffered events or resume a run.
        assert_eq!(
            sub.browser.evaluate("hideLogin();takeLiveEvents()").await?,
            serde_json::json!({"state":"login_required"})
        );
        assert_eq!(
            sub.browser
                .evaluate("showCover();liveRoom.probe().state")
                .await?,
            "login_required"
        );
        assert_eq!(
            sub.browser.evaluate(include_str!("observe.js")).await?,
            serde_json::json!({"state":"login_required"})
        );
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_guest_login_console() -> anyhow::Result<()> {
        let mut browser = Browser::open(None).await?;
        browser
            .evaluate(include_str!("../../tests/collection-ui.js"))
            .await?;
        // The operator may reopen the console long after the guest session ended.
        let script = format!(
            "guestStopped();\n{}\ntrue",
            include_str!("../../static/live.js")
        );
        browser.evaluate(&script).await?;
        assert_eq!(browser.evaluate("verifyGuestStop()").await?, true);
        assert_eq!(browser.evaluate("editStoppedRoom();true").await?, true);
        assert_eq!(browser.evaluate("editedRoomPreserved()").await?, true);
        assert!(browser.close().await.is_none());
        Ok(())
    }

    fn offline_receiver(sub: &Subscription, started: i64) -> crate::collection::Current {
        use crate::collection::{tests::test_run, Current, Run};
        let (cancel, _closed) = tokio::sync::oneshot::channel();
        Current {
            book: crate::collection::visitors::Book::memory(),
            run: Run {
                room_id: sub.room.clone(),
                session_id: sub.session.clone(),
                browser: true,
                page: sub.stats,
                ..test_run(started)
            },
            last_report: std::time::Instant::now(),
            allowed: vec![Kind::Chat, Kind::Join, Kind::Gift],
            seen: Default::default(),
            cancel: Some(cancel),
        }
    }

    async fn displayed_events(
        sub: &mut Subscription,
        started: i64,
        batch: Vec<Frame>,
    ) -> anyhow::Result<serde_json::Value> {
        let mut current = offline_receiver(sub, started);
        for frame in batch {
            current.receive(frame).unwrap();
        }
        current.report();
        assert_eq!(current.run.event_count, current.run.events.len());
        assert_eq!(
            current.run.chat_count,
            current
                .run
                .events
                .iter()
                .filter(|e| e.kind == Kind::Chat)
                .count()
        );
        // Only replace transport. Render the same serialized data and script
        // used by the status endpoint and the live console.
        sub.browser
            .evaluate(include_str!("../../tests/collection-ui.js"))
            .await?;
        let script = format!(
            "useSnapshot({});\n{}\ntrue",
            serde_json::to_string(&current.run)?,
            include_str!("../../static/live.js")
        );
        sub.browser.evaluate(&script).await?;
        sub.browser.evaluate("displayedRows()").await
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_dom_to_console() -> anyhow::Result<()> {
        use crate::collection::now;
        let mut sub = offline_room().await?;
        let started = now();
        sub.subscribe().await.unwrap();
        // A script element executes in the page world. Only DOM nodes are
        // shared with our observer, never the test or collector globals.
        assert_eq!(
            sub.browser
                .evaluate(include_str!("../../tests/collection-page.js"))
                .await?,
            true
        );
        let batch = sub.next().await.unwrap();
        assert_eq!(
            displayed_events(&mut sub, started, batch).await?,
            serde_json::json!([["N", "第二条 🎙️"], ["T", "第一条"]])
        );
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_virtual_slot_reuse_to_console() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-virtual.js"))
            .await?;
        let started = crate::collection::now();
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate("const {add, list, initial} = virtual; const one = add(41, '模拟甲', '第一条'); true")
            .await?;
        let mut batch = sub.next().await.unwrap();
        sub.browser
            .evaluate("one.pos.remove(); const two = add(41, '模拟乙', '第二条'); true")
            .await?;
        batch.extend(sub.next().await.unwrap());
        assert_eq!(batch.len(), 2);
        // Removing and remounting the same occupant must not replay it.
        sub.browser
            .evaluate("const copy = two.pos.cloneNode(true); two.pos.replaceWith(copy); true")
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        // The same viewer can say something else at a capped index. Two
        // simultaneous positions with identical contents are still distinct.
        sub.browser
            .evaluate(
                r#"
                copy.remove()
                const three = add(41, '模拟乙', '第三条')
                const four = add(42, '模拟乙', '第三条')
                initial.pos.remove()
                const five = add(40, '模拟丙', '第四条')
                true
                "#,
            )
            .await?;
        batch.extend(sub.next().await.unwrap());
        // Reuse the element itself, without changing its current position.
        sub.browser
            .evaluate(
                "three.nick.firstChild.data='模拟丁';three.body.firstChild.data='第五条';true",
            )
            .await?;
        batch.extend(sub.next().await.unwrap());
        let stats = sub.stats.unwrap();
        assert_eq!(stats.chat_rows, 6);
        assert_eq!(stats.slot_reuses, 4);
        assert_eq!(stats.slot_redraws, 1);
        assert_eq!(
            displayed_events(&mut sub, started, batch).await?,
            serde_json::json!([
                ["模拟丁", "第五条"],
                ["模拟丙", "第四条"],
                ["模拟乙", "第三条"],
                ["模拟乙", "第三条"],
                ["模拟乙", "第二条"],
                ["模拟甲", "第一条"]
            ])
        );
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_virtual_shift_then_redraw() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-virtual.js"))
            .await?;
        let started = crate::collection::now();
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(
                r#"
                const {add, initial} = virtual
                const first = add(41, '模拟甲', '一')
                const second = add(42, '模拟乙', '二')
                const third = add(43, '模拟丙', '三')
                true
                "#,
            )
            .await?;
        let mut batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 3);
        // A capped list moves the surviving rows and appends at its old tail.
        sub.browser
            .evaluate(
                r#"
                initial.pos.remove()
                first.pos.dataset.index = '40'
                second.pos.dataset.index = '41'
                third.pos.dataset.index = '42'
                const last = add(43, '模拟丁', '四')
                true
                "#,
            )
            .await?;
        let appended = sub.next().await.unwrap();
        assert_eq!(appended.len(), 1);
        batch.extend(appended);
        sub.browser
            .evaluate(
                r#"
                for (const line of [first, second, third, last]) {
                    line.pos.replaceWith(line.pos.cloneNode(true))
                }
                true
                "#,
            )
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        assert_eq!(sub.stats.unwrap().slot_redraws, 4);
        assert_eq!(
            displayed_events(&mut sub, started, batch).await?,
            serde_json::json!([
                ["模拟丁", "四"],
                ["模拟丙", "三"],
                ["模拟乙", "二"],
                ["模拟甲", "一"]
            ])
        );
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_virtual_list_wraps_after_a_thousand_chats() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-virtual.js"))
            .await?;
        let mut current = offline_receiver(&sub, crate::collection::now());
        sub.subscribe().await.unwrap();
        // The list wraps, the server's run and deduplication set do not.
        for page in 0..12 {
            sub.browser
                .evaluate(&format!(
                    r#"(() => {{
                        const {{list, add}} = virtual
                        list.replaceChildren()
                        for (let i = {page} * 100; i < ({page} + 1) * 100; ++i) {{
                            add(100 + i % 1000, '模拟甲', '第' + i + '条')
                        }}
                        return true
                    }})()"#
                ))
                .await?;
            let batch = sub.next().await.unwrap();
            assert_eq!(batch.len(), 100);
            for frame in batch {
                current.receive(frame).unwrap();
            }
        }
        let stats = sub.stats.unwrap();
        assert_eq!(stats.slot_reuses, 200);
        assert_eq!(stats.chat_rows, 1200);
        assert_eq!(current.run.chat_count, 1200);
        assert_eq!(current.run.event_count, 1200);
        assert_eq!(current.run.events.len(), crate::collection::DISPLAY_LIMIT);
        assert_eq!(
            current.run.events.back().unwrap().text.as_deref(),
            Some("第1199条")
        );
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_virtual_chat_to_console() -> anyhow::Result<()> {
        use crate::collection::now;
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-virtual.js"))
            .await?;
        assert_eq!(
            sub.browser
                .evaluate("liveRoom.controls().feed === virtual.list")
                .await?,
            true
        );
        let started = now();
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(
                r#"
                const {initial, list, banner, add} = virtual
                list.append(initial.pos.cloneNode(true))
                const line = add(41, '模拟甲', '文本：来了')
                const hidden = add(42, '隐藏', '隐藏')
                hidden.nick.hidden = true
                const invalid = add(43, '无分隔符', '误报')
                invalid.nick.lastChild.remove()
                const badge = add(44, '徽章', '误报')
                badge.nick.remove()
                banner.append(line.row.cloneNode(true))
                true
                "#,
            )
            .await?;
        let mut batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 1);
        // A reposition and a new name must not cause a second event.
        sub.browser
            .evaluate("line.pos.dataset.index='45';line.nick.firstChild.data='模拟乙';true")
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        sub.browser
            .evaluate("line.body.firstChild.data='进入了直播间';true")
            .await?;
        let recycled = sub.next().await.unwrap();
        assert_eq!(recycled.len(), 1);
        batch.extend(recycled);
        sub.browser
            .evaluate(
                r#"
                line.body.firstChild.data='同一行编辑'
                list.append(line.pos.cloneNode(true))
                const fresh = add(46, '模拟丙', '多段')
                fresh.content.append(fresh.body.cloneNode(true))
                fresh.content.lastChild.textContent = '消息'
                true
                "#,
            )
            .await?;
        batch.extend(sub.next().await.unwrap());
        assert_eq!(
            displayed_events(&mut sub, started, batch).await?,
            serde_json::json!([
                ["模拟丙", "多段消息"],
                ["模拟乙", "进入了直播间"],
                ["模拟甲", "文本：来了"]
            ])
        );
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_virtual_notices_and_emoji() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-virtual.js"))
            .await?;
        let started = crate::collection::now();
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(
                r#"
                const {add, announce, make, banner} = virtual
                const first = add(50, '模拟甲', '来了')
                const emoji = make('img')
                emoji.alt = '[加油]'
                first.body.append(emoji, '！')
                const next = add(51, '模拟乙', '')
                next.body.append(emoji.cloneNode(true))
                const arrival = announce('模拟丙', '来了')
                announce('模拟丁', '点赞了')
                announce('模拟戊：', '来了')
                announce('模拟己', '加入直播间')
                true
                "#,
            )
            .await?;
        let mut batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 4);
        sub.browser
            .evaluate(
                r#"
                banner.append(arrival)
                first.pos.dataset.index = '52'
                first.body.replaceChildren(emoji.cloneNode(true))
                true
                "#,
            )
            .await?;
        batch.extend(sub.next().await.unwrap());
        assert_eq!(
            displayed_events(&mut sub, started, batch).await?,
            serde_json::json!([
                ["模拟甲", "[加油]"],
                ["模拟己", "进入了直播间"],
                ["模拟丙", "进入了直播间"],
                ["模拟乙", "[加油]"],
                ["模拟甲", "来了[加油]！"]
            ])
        );
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_rich_messages_to_console() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-virtual.js"))
            .await?;
        let started = crate::collection::now();
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(include_str!("../../tests/collection-rich.js"))
            .await?;
        let batch = sub.next().await.unwrap();
        let stats = sub.stats.unwrap();
        // Repainting the same explicit gift ID must not add a second row.
        assert_eq!(stats.gift_rows, 11);
        assert_eq!(stats.unmatched_gift_rows, 1);
        assert_eq!(stats.chat_rows, 8);
        assert_eq!(stats.emoji_rows, 6);
        assert_eq!(stats.emoji_previews, 1);
        let rows = displayed_events(&mut sub, started, batch).await?;
        assert_eq!(
            rows,
            serde_json::json!([
                ["无冒号聊天", "送出了花束 ×1"],
                ["浮条", "赠送了星星 ×3"],
                ["短提示", "送出[气球]"],
                ["副列表", "送出了花束 ×5"],
                ["分段", "送出星星 ×2"],
                ["混排", "送出了[鲜花] ×9"],
                ["独立提醒", "送出了[气球] ×6"],
                ["后到的表情", "左[加油]右"],
                ["图片", "✨  好"],
                ["礼物丙", "赠送了鲜花 ×1"],
                ["礼物乙", "送出了[小心心] ×5"],
                ["礼物甲", "送出[玫瑰] ×2"],
                ["通知", "送出了小心心 ×3"],
                ["文字", "送出了玫瑰 ×8"],
                ["标签", "[比心]"],
                ["大表情", "[表情]"],
                ["图文", "🎙️开始[笑][加油]中间[鼓掌]结束"],
                ["纯表情", "[鼓掌]"]
            ])
        );
        let check = sub.browser.evaluate(r#"(() => {
            const root = document.getElementById('live').shadowRoot
            const img = root.querySelector('.message img')
            if (!img || !img.src.startsWith('data:image/webp;base64,') || img.alt !== '[红方块]' ||
                img.previousSibling.data!=='✨ ' || img.nextSibling.data!==' 好') return false
            root.getElementById('giftTab').click()
            const gifts = root.querySelectorAll('#eventRows .event')
            return gifts.length === 10 && [...gifts].every(row=>row.querySelector('.tag').textContent === '礼物')
        })()"#).await?;
        assert_eq!(check, true);
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_inline_gift_records_from_virtual_list() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-virtual.js"))
            .await?;
        let started = crate::collection::now();
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(include_str!("../../tests/collection-inline-gifts.js"))
            .await?;
        let batch = sub.next().await.unwrap();
        let stats = sub.stats.unwrap();
        assert_eq!(
            (stats.gift_rows, stats.chat_rows, stats.emoji_rows),
            (3, 0, 0)
        );
        assert_eq!(batch.len(), 3);
        for (frame, expected) in
            batch
                .iter()
                .zip(["送出了小心心 ×1", "送出了小心心 ×1", "送出了666 ×1"])
        {
            assert!(matches!(&frame.payload,Payload::Gift {text,nickname,..}
                if nickname == "模拟观众" && text == expected));
        }
        sub.browser
            .evaluate("giftList.windowRows.replaceWith(giftList.windowRows.cloneNode(true));true")
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        let rows = displayed_events(&mut sub, started, batch).await?;
        assert_eq!(
            rows,
            serde_json::json!([
                ["模拟观众", "送出了666 ×1"],
                ["模拟观众", "送出了小心心 ×1"],
                ["模拟观众", "送出了小心心 ×1"]
            ])
        );
        let result = sub
            .browser
            .evaluate(
                r#"(() => {
            const root=document.getElementById('live').shadowRoot
            root.getElementById('giftTab').click()
            return displayedRows()
        })()"#,
            )
            .await?;
        assert_eq!(rows, result);
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_inline_gift_names_and_lookalikes() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-virtual.js"))
            .await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-inline-gifts.js"))
            .await?;
        let started = crate::collection::now();
        sub.subscribe().await.unwrap();
        sub.browser.evaluate("giftList.variants();true").await?;
        let batch = sub.next().await.unwrap();
        let stats = sub.stats.unwrap();
        assert_eq!(
            (stats.gift_rows, stats.chat_rows, stats.emoji_rows),
            (4, 2, 1)
        );
        let gifts: Vec<_> = batch
            .iter()
            .filter_map(|frame| match &frame.payload {
                Payload::Gift { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            gifts,
            [
                "赠送了玫瑰 ×12",
                "送出了520 ×88",
                "送出了限定 星河🚀 ×99",
                "送出了人气票 ×1200"
            ]
        );
        let mut current = offline_receiver(&sub, started);
        for frame in batch {
            current.receive(frame).unwrap();
        }
        assert_eq!((current.run.gift_count, current.run.chat_count), (4, 2));
        assert_eq!(current.run.interactions(0).len(), 2);
        assert!(current.run.arrivals_after(0).is_none());
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_inline_gift_partial_and_transient_cards() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-virtual.js"))
            .await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-inline-gifts.js"))
            .await?;
        let started = crate::collection::now();
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate("globalThis.completeGift=giftList.split();true")
            .await?;
        let mut batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 1);
        assert!(matches!(&batch[0].payload, Payload::Gift {text,..} if text=="送出了短暂提示 ×3"));
        sub.browser.evaluate("completeGift();true").await?;
        batch.extend(sub.next().await.unwrap());
        assert_eq!(batch.len(), 2);
        assert!(matches!(&batch[1].payload, Payload::Gift {text,..} if text=="送出了稍后加载 ×21"));
        let mut current = offline_receiver(&sub, started);
        for frame in batch {
            current.receive(frame).unwrap();
        }
        assert_eq!((current.run.gift_count, current.run.chat_count), (2, 0));
        assert!(current.run.interactions(0).is_empty());
        assert!(current.run.arrivals_after(0).is_none());
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_gift_tray_is_display_only() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-gift-tray.js"))
            .await?;
        sub.browser.evaluate("trayDemo.setup();true").await?;
        let started = crate::collection::now();
        sub.subscribe().await.unwrap();
        sub.browser.evaluate("trayDemo.first();true").await?;
        let mut batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 1);
        assert!(
            matches!(&batch[0].payload, Payload::Gift {nickname, text, event_id, ..}
            if nickname=="模拟甲" && text=="送出了花束 ×3" && event_id=="msg:tray-a")
        );
        sub.browser.evaluate("trayDemo.next();true").await?;
        batch.extend(sub.next().await.unwrap());
        assert_eq!(batch.len(), 2);
        assert!(
            matches!(&batch[1].payload, Payload::Gift {nickname, text, ..}
            if nickname=="模拟乙" && text=="送[心形]")
        );
        sub.browser.evaluate("trayDemo.duplicate();true").await?;
        batch.extend(sub.next().await.unwrap());
        assert_eq!(batch.len(), 3);
        let mut current = offline_receiver(&sub, started);
        for frame in batch {
            current.receive(frame).unwrap();
        }
        assert_eq!(current.run.gift_count, 2);
        assert_eq!(current.run.chat_count, 0);
        assert!(current.run.interactions(0).is_empty());
        assert!(current.run.arrivals_after(0).is_none());
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_gift_tray_reuse_and_session_change() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-gift-tray.js"))
            .await?;
        sub.browser
            .evaluate(
                r#"
            const {setup, make, slots, shell} = trayDemo
            setup()
            slots[0].append(make('旧卡', '送出', '旧花', 'old-gift'))
            true
        "#,
            )
            .await?;
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(
                r#"
            slots[0].append(' ×6')
            slots[1].append(make('新卡', '赠送了', '心形'))
            setTimeout(() => slots[1].firstChild.dataset.messageId='late-id',95)
            true
        "#,
            )
            .await?;
        let batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 1);
        assert!(
            matches!(&batch[0].payload, Payload::Gift {nickname, event_id, ..}
            if nickname=="新卡" && event_id=="msg:late-id")
        );
        let stats = sub.stats.unwrap();
        assert!(stats.gift_tray_present && stats.gift_tray_changes > 0);
        assert_eq!(stats.gift_tray_rows, 1);
        assert_eq!(stats.dom_changes, 0);
        sub.browser
            .evaluate(
                r#"
            slots[0].replaceChildren(make('新卡二', '送出', '新花', 'next-gift'))
            slots[1].firstChild.append(' ×4')
            true
        "#,
            )
            .await?;
        let batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 1);
        assert!(
            matches!(&batch[0].payload, Payload::Gift {nickname, text, ..}
            if nickname=="新卡二" && text=="送出新花")
        );
        sub.browser
            .evaluate(
                r#"
            slots[1].replaceChildren(make('换场', '送出', '新花', 'next-2'))
            setTimeout(() => setInfo(2, '3'), 125)
            true
        "#,
            )
            .await?;
        assert!(matches!(sub.next().await, Err("changed")));
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_gift_tray_mount_and_controls() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(include_str!("../../tests/collection-gift-tray.js"))
            .await?;
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(
                r#"
            const {setup, make, slots, shell, el, effect, menu} = trayDemo
            setup()
            effect.append(make('动画', '送出', '假的'))
            menu.append(make('礼物面板', '送出', '假的'))
            const btn=el('button')
            btn.append(make('按钮', '送出', '假的'))
            slots[0].append(btn)
            slots[1].append(el('div','','谁送出了星星'))
            true
        "#,
            )
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        assert!(sub.stats.unwrap().gift_tray_present);
        sub.browser
            .evaluate(
                r#"
            slots[0].replaceChildren(make('模拟丙','送出','气球','gift-c'))
            slots[1].replaceChildren(make('观众：','送出','文字','typed'))
            true
        "#,
            )
            .await?;
        let batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 1);
        assert!(
            matches!(&batch[0].payload, Payload::Gift {nickname, text, ..}
            if nickname=="模拟丙" && text=="送出气球")
        );
        sub.browser
            .evaluate(
                r#"
            shell.remove()
            true
        "#,
            )
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        assert!(!sub.stats.unwrap().gift_tray_present);
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_transient_gift_does_not_cross_sessions() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(
                r#"(() => {
            const card = addRow('brief','gift-message','送出了星星')
            setTimeout(() => {
                card.remove()
                setInfo(2,'3')
            },180)
            return true
        })()"#,
            )
            .await?;
        assert!(matches!(sub.next().await, Err("changed")));
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_select_chat_list() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        // A generic log can precede the actual chat list. Ignore decorative
        // changes there and never resume on it when the real list goes away.
        sub.browser
            .evaluate(
                r#"
            globalThis.feed=slot.parentElement
            globalThis.logPanel=document.createElement('div')
            logPanel.dataset.e2e='live-chat-room'
            logPanel.innerHTML='<div role="log">status</div>'
            document.body.prepend(logPanel)
            globalThis.label=document.createTextNode('text')
            feed.append(label)
            true
        "#,
            )
            .await?;
        assert_eq!(
            sub.browser
                .evaluate("liveRoom.controls().feed===feed")
                .await?,
            true
        );
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(
                r#"
            logPanel.firstChild.textContent='updated'
            label.data='changed'
            true
        "#,
            )
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        let stats = sub.stats.unwrap();
        assert_eq!(stats.dom_changes, 1);
        assert_eq!(stats.text_changes, 1);
        assert_eq!(stats.new_nodes, 0);
        assert_eq!(stats.candidate_rows, 0);
        sub.browser
            .evaluate("addRow('current','content-with-emoji-text','正文');true")
            .await?;
        let batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 1);
        assert!(matches!(&batch[0].payload, Payload::Chat{text,..} if text=="正文"));
        sub.browser.evaluate("feed.remove();true").await?;
        assert!(matches!(sub.next().await, Err("disconnected")));
        assert_eq!(
            sub.browser
                .evaluate("liveRoom.controls().feed===logPanel.firstChild")
                .await?,
            true
        );
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_delayed_and_short_lived_rows() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(
                r#"
            globalThis.feed=slot.parentElement
            globalThis.older=addRow('archive','content-with-emoji-text','启动前')
            older.className=''
            true
        "#,
            )
            .await?;
        sub.subscribe().await.unwrap();
        sub.browser
            .evaluate(
                r#"
            const itemClass=slot.className
            globalThis.late=addRow('late','content-with-emoji-text','异步生成')
            late.className=''
            setTimeout(()=>{
              older.className=itemClass
              late.className=itemClass
              slot.classList.add('animated')
              feed.classList.add('animated')
            },20)
            globalThis.brief=addRow('brief','content-with-emoji-text','短暂可见')
            setTimeout(()=>brief.remove(),240)
            true
        "#,
            )
            .await?;
        let batch = sub.next().await.unwrap();
        let mut received = Vec::new();
        for frame in batch {
            let Payload::Chat { event_id, text, .. } = frame.payload else {
                panic!("expected only new chat messages")
            };
            received.push((event_id, text));
        }
        received.sort();
        assert_eq!(
            received,
            [
                ("msg:brief".to_owned(), "短暂可见".to_owned()),
                ("msg:late".to_owned(), "异步生成".to_owned()),
            ]
        );
        let stats = sub.stats.unwrap();
        assert_eq!(stats.candidate_rows, 2);
        assert_eq!(stats.unmatched_rows, 0);
        sub.browser
            .evaluate("late.classList.toggle('animated');feed.append(late);true")
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }

    #[tokio::test]
    #[ignore = "requires a sandbox-capable Chromium; runs offline"]
    async fn offline_reused_message_rows() -> anyhow::Result<()> {
        let mut sub = offline_room().await?;
        sub.browser
            .evaluate(
                r#"
            globalThis.blank=addRow(null,'content-with-emoji-text','')
            blank.firstChild.textContent=''
            blank.lastChild.append(document.createTextNode(''))
            globalThis.anonymous=addRow(null,'content-with-emoji-text','initial')
            true
        "#,
            )
            .await?;
        sub.subscribe().await.unwrap();
        // An in-place update has no new element. A fresh ID and a body
        // mutation distinguish a recycled message row from a mere edit.
        sub.browser
            .evaluate(
                r#"
            slot.dataset.msgId='second'
            slot.lastChild.firstChild.data='新发言'
            anonymous.lastChild.textContent='edited'
            true
        "#,
            )
            .await?;
        let batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 1, "a recycled row should produce one new chat");
        assert!(matches!(&batch[0].payload, Payload::Chat{event_id,text,..}
            if event_id=="msg:second" && text=="新发言"));
        assert_eq!(sub.stats.unwrap().new_nodes, 0);
        assert_eq!(sub.stats.unwrap().dom_changes, 3);
        assert_eq!(sub.stats.unwrap().text_changes, 2);

        sub.browser
            .evaluate(
                r#"
            slot.lastChild.textContent='corrected'
            slot.parentElement.append(slot)
            true
        "#,
            )
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        sub.browser
            .evaluate(
                r#"
            slot.dataset.msgId='third'
            slot.firstChild.textContent='T：'
            slot.lastChild.append(document.createElement('i'))
            true
        "#,
            )
            .await?;
        assert!(
            sub.next().await.unwrap().is_empty(),
            "an ID or nickname alone cannot replay the old body"
        );
        sub.browser
            .evaluate(
                r#"
            slot.lastChild.textContent='补齐正文'
            blank.firstChild.textContent='U：'
            blank.lastChild.firstChild.data='填充空行'
            true
        "#,
            )
            .await?;
        let batch = sub.next().await.unwrap();
        assert_eq!(batch.len(), 2);
        assert!(
            matches!(&batch[0].payload, Payload::Chat{event_id,nickname,text,..}
            if event_id=="msg:third" && nickname=="T" && text=="补齐正文")
        );
        assert!(matches!(&batch[1].payload, Payload::Chat{event_id,text,..}
            if event_id.starts_with("node:") && text=="填充空行"));
        sub.browser
            .evaluate(
                r#"
            slot.dataset.msgId='old'
            slot.lastChild.textContent='old'
            blank.lastChild.textContent='edit'
            true
        "#,
            )
            .await?;
        assert!(sub.next().await.unwrap().is_empty());
        assert!(sub.browser.close().await.is_none());
        Ok(())
    }
}
