//! Independent room metadata and authorized comment decoding. A room lookup
//! never grants any event capabilities.
use super::{valid_id, valid_room, Detection, Status};
use serde::Deserialize;
use std::time::Duration;

const URL: &str = "https://live.douyin.com/webcast/room/web/enter/";
const BODY_LIMIT: u64 = 2 * 1024 * 1024;

#[derive(Deserialize)]
struct Response {
    status_code: i64,
    data: Option<RoomData>,
    search_nil_info: Option<Notice>,
}

#[derive(Deserialize)]
struct Notice {
    search_nil_type: Option<String>,
}

#[derive(Deserialize)]
struct RoomData {
    #[serde(default)]
    data: Option<Vec<Details>>,
    #[serde(flatten)]
    direct: Details,
}

// Do not retain host details, stream URLs, guest lists or raw responses.
#[derive(Deserialize)]
struct Details {
    web_rid: Option<String>,
    status: Option<i32>,
    id_str: Option<String>,
    room_view_stats: Option<ViewStats>,
    user_count: Option<serde_json::Value>,
    user_count_str: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct ViewStats {
    display_long: Option<String>,
    display_value: Option<serde_json::Value>,
}

fn count(value: &serde_json::Value) -> Option<u64> {
    let n = if let Some(raw) = value.as_str() {
        if raw.len() > 12 || !raw.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        raw.parse().ok()?
    } else {
        value.as_u64()?
    };
    (n < 1_000_000_000_000).then_some(n)
}

type RoomInfo = (Status, Option<String>, Option<u64>);

#[derive(Debug, PartialEq)]
enum LookupError {
    // Only missing metadata may be checked against the normal room page.
    Inconclusive(&'static str),
    Stop(&'static str),
    Transient(&'static str),
}
impl From<&'static str> for LookupError {
    fn from(reason: &'static str) -> Self {
        Self::Stop(reason)
    }
}

fn decode(body: &[u8], room: &str) -> Result<RoomInfo, LookupError> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Err(LookupError::Inconclusive(
            "抖音没有返回房间详情，无法判断开播状态。",
        ));
    }
    let response: Response = serde_json::from_slice(body)
        .map_err(|_| "抖音返回的内容无法识别，可能需要验证。已停止检测。")?;
    if response.status_code != 0 {
        return Err("抖音未允许本次查询或房间不可用，已停止检测。".into());
    }
    if response
        .search_nil_info
        .is_some_and(|info| info.search_nil_type.as_deref() == Some("verify_check"))
    {
        return Err("抖音要求验证，已停止检测。".into());
    }
    let data = response.data.ok_or("抖音没有提供房间信息。")?;
    let details = match data.data {
        Some(mut entries) if entries.len() == 1 => entries.remove(0),
        Some(entries) if entries.len() > 1 => {
            return Err("返回了多个房间，无法确认目标。".into());
        }
        _ => data.direct,
    };
    if details.web_rid.as_deref().is_some_and(|id| id != room) {
        return Err("返回的房间号与请求不一致，已停止检测。".into());
    }
    // The reference CLI recognizes 2 as live. Other values do not prove
    // whether the room has never started, has ended, or is unavailable.
    match details.status {
        Some(2) => {
            let viewers = details
                .room_view_stats
                .filter(|v| {
                    v.display_long
                        .as_ref()
                        .is_some_and(|s| s.contains("在线") || s.contains("在看"))
                })
                .and_then(|v| v.display_value.as_ref().and_then(count))
                .or_else(|| details.user_count.as_ref().and_then(count))
                .or_else(|| details.user_count_str.as_ref().and_then(count));
            Ok((
                Status::Live,
                details.id_str.filter(|id| valid_id(id)),
                viewers,
            ))
        }
        _ => Err(LookupError::Inconclusive(
            "未取得明确的开播状态，无法区分未开播和已下播。",
        )),
    }
}

fn fetch(room: &str) -> Result<RoomInfo, LookupError> {
    if !valid_room(room) {
        return Err("房间号格式错误。".into());
    }
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(4)))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .get(URL)
        // Use the reference client's web channel and protocol version.
        // No invented browser fingerprint, login state or device credentials.
        .query_pairs([
            ("channel", "channel_pc_web"),
            ("pc_client_type", "1"),
            ("version_code", "170400"),
            ("version_name", "17.4.0"),
            ("update_version_code", "170400"),
            ("platform", "PC"),
            ("browser_language", "zh-CN"),
            ("cookie_enabled", "false"),
        ])
        .query("aid", "6383")
        .query("app_name", "douyin_web")
        .query("live_id", "1")
        .query("device_platform", "web")
        .query("enter_from", "web_live")
        .query("web_rid", room)
        .query("room_id_str", "")
        .query("enter_source", "")
        .header("accept", "application/json, text/plain, */*")
        .header("accept-language", "zh-CN,zh;q=0.9")
        .header("cache-control", "no-cache")
        .header("pragma", "no-cache")
        .header("referer", "https://www.douyin.com/")
        .header(
            "user-agent",
            concat!("LiveHelper/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|error| {
            LookupError::Transient(match error {
                ureq::Error::Timeout(_) => "房间查询超时，请检查服务端网络。",
                ureq::Error::HostNotFound => "无法解析抖音域名，请检查服务端网络。",
                _ => "服务端无法连接抖音，请检查网络和出站访问权限。",
            })
        })?;
    match response.status().as_u16() {
        200 => {}
        300..=399 | 401 | 403 => return Err("抖音要求跳转、验证或拒绝访问，已停止检测。".into()),
        429 => return Err("抖音限制了查询频率，已停止检测。".into()),
        _ => return Err(LookupError::Transient("抖音未返回可用的房间详情。")),
    }
    if response.headers().contains_key("x-vc-bdturing-parameters") {
        return Err("抖音要求验证，已停止检测。".into());
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(BODY_LIMIT)
        .read_to_vec()
        .map_err(|_| "房间详情超过限制或响应不完整。")?;
    decode(&bytes, room)
}

pub(super) fn check(mut report: Detection) -> (Detection, bool) {
    let page_allowed = match fetch(&report.room_id) {
        Ok((status, session_id, viewers)) => {
            report.viewer_count = viewers;
            report.status = status;
            report.session_id = session_id;
            report.detail = Some("房间正在直播，尚未接入聊天或进场来源。");
            true
        }
        Err(LookupError::Inconclusive(reason)) => {
            report.detail = Some(reason);
            true
        }
        Err(LookupError::Transient(reason)) => {
            report.detail = Some(reason);
            false
        }
        Err(LookupError::Stop(reason)) => {
            report.access_required = true;
            report.detail = Some(reason);
            false
        }
    };
    (report, page_allowed)
}

// PipeSDK event format documented by the live companion. The callback
// itself has no room identifier, so the caller must verify its outer scope.
#[derive(Deserialize)]
pub(super) struct Callback {
    #[serde(rename = "type")]
    category: String,
    #[serde(rename = "eventName")]
    name: String,
    params: Params,
}

#[derive(Deserialize)]
struct Params {
    payload: Vec<Message>,
}

// Deserializing this projection drops avatar URLs, badges and other metadata.
#[derive(Deserialize)]
struct Message {
    msg_type: u32,
    msg_type_str: String,
    msg_id: Option<String>,
    timestamp: Option<i64>,
    nickname: Option<String>,
    content: Option<String>,
}

impl Callback {
    pub(super) fn comments(self) -> crate::R<Vec<super::Payload>> {
        if self.category != "event" || self.name != "OPEN_LIVE_DATA" {
            return Err(super::unavailable());
        }
        let mut output = Vec::new();
        for item in self.params.payload {
            if item.msg_type != 2 && item.msg_type_str != "live_comment" {
                continue;
            }
            if item.msg_type != 2 || item.msg_type_str != "live_comment" {
                return Err(super::unavailable());
            }
            output.push(super::Payload::Chat {
                icons: vec![],
                event_id: item.msg_id.ok_or_else(super::unavailable)?,
                occurred_at: item.timestamp.ok_or_else(super::unavailable)?,
                nickname: item.nickname.ok_or_else(super::unavailable)?,
                viewer_id: None,
                text: item.content.ok_or_else(super::unavailable)?,
            });
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_incomplete_comments_and_ignore_other_interactions() {
        let parse = |kind: u32, label: &str| {
            let packet = serde_json::json!({
                "type":"event", "eventName":"OPEN_LIVE_DATA",
                "params":{"payload":[{"msg_type":kind, "msg_type_str":label}]}
            });
            serde_json::from_value::<Callback>(packet)
                .unwrap()
                .comments()
        };
        assert!(parse(1, "live_like").unwrap().is_empty());
        assert!(parse(3, "live_gift").unwrap().is_empty());
        assert!(parse(2, "live_comment").is_err());
        assert!(parse(1, "live_comment").is_err());
        assert!(parse(2, "live_gift").is_err());
    }

    #[test]
    fn page_probe_is_not_a_retry_after_refusal() {
        assert!(matches!(
            decode(b"", "1"),
            Err(LookupError::Inconclusive(_))
        ));
        for bytes in [
            r#"{"status_code":1}"#,
            r#"{"status_code":0,"search_nil_info":{"search_nil_type":"verify_check"},"data":{"status":2}}"#,
            r#"{"status_code":0,"data":{"web_rid":"2","status":2}}"#,
            "<html></html>",
        ] {
            assert!(matches!(
                decode(bytes.as_bytes(), "1"),
                Err(LookupError::Stop(_))
            ));
        }
    }

    #[test]
    fn empty_or_unexpected_responses_never_imply_offline() {
        for bytes in [
            "",
            " ",
            "<html>",
            "null",
            "{}",
            r#"{"status_code":0,"data":{"data":[]}}"#,
        ] {
            assert!(decode(bytes.as_bytes(), "1").is_err());
        }
    }

    #[test]
    fn lookup_preserves_scope_and_rejects_unconfirmed_status() {
        for (code, web_rid, status) in [(0, "2", 2), (1, "1", 2), (0, "1", -1)] {
            let data = serde_json::json!({
                "status_code":code, "data":{"data":[{"web_rid":web_rid,"status":status}]}
            });
            assert!(decode(&serde_json::to_vec(&data).unwrap(), "1").is_err());
        }
    }

    #[test]
    fn viewers_require_an_online_count_not_cumulative_views() {
        for (label, displayed, expected) in [
            ("10万+在线观众", "162000", Some(162000)),
            ("累计观看", "25000", None),
            ("在线观众", "10万+", None),
            ("在看", "0", Some(0)),
        ] {
            let body = serde_json::json!({"status_code":0,"data":{"status":2,"id_str":"9","stats":{"total_user":112233},
                "room_view_stats":{"display_long":label,"display_value":displayed}}});
            assert_eq!(
                decode(&serde_json::to_vec(&body).unwrap(), "1").unwrap().2,
                expected
            );
        }
    }

    #[test]
    fn both_response_shapes_use_the_explicit_session_id() {
        let details = serde_json::json!({"web_rid":"1", "status":2, "id_str":"9"});
        for data in [details.clone(), serde_json::json!({"data":[details]})] {
            let body = serde_json::json!({"status_code":0,"data":data});
            let (status, session, _) = decode(&serde_json::to_vec(&body).unwrap(), "1").unwrap();
            assert!(status == Status::Live);
            assert_eq!(session.as_deref(), Some("9"));
        }
    }
}
