//! Capability URLs for a frozen voice. Only the creation response contains the API key.
use super::{bad, data::*, internal, App, Fault, R};
use axum::{
    extract::{rejection::QueryRejection, Path, Query, State},
    http::StatusCode,
    response::Response,
    Json,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

#[derive(Clone, Serialize, Deserialize)]
pub struct Link {
    id: String,
    key_hash: [u8; 32],
    voice: Voice,
    created_at: i64,
    expires_at: Option<i64>,
}

impl Link {
    fn active(&self, now: i64) -> bool {
        self.expires_at.is_none_or(|end| now < end)
    }

    fn summary(&self) -> Value {
        json!({
            "id": self.id, "created_at": self.created_at, "expires_at": self.expires_at,
            "expired": !self.active(Utc::now().timestamp()),
            "engine": self.voice.engine, "speed": self.voice.speed
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    ttl_seconds: Option<i64>,
}

fn unknown() -> Fault {
    Fault(StatusCode::NOT_FOUND, "音色或链接不存在")
}

pub async fn list(State(a): State<App>, Path(voice_id): Path<String>) -> R<Json<Value>> {
    let db = a.db.lock().unwrap();
    if !db.voices.iter().any(|v| v.id == voice_id) {
        return Err(unknown());
    }
    let links = db
        .links
        .iter()
        .rev()
        .filter(|l| l.voice.id == voice_id)
        .map(Link::summary)
        .collect::<Vec<_>>();
    Ok(Json(json!(links)))
}

pub async fn create(
    State(a): State<App>,
    Path(voice_id): Path<String>,
    Json(opts): Json<Options>,
) -> R<Json<Value>> {
    let now = Utc::now().timestamp();
    let expires_at = match opts.ttl_seconds {
        None => None,
        Some(ttl @ 1..=315_576_000) => Some(now + ttl),
        _ => return Err(bad("有效期应为 1 秒至 10 年，或选择永久有效")),
    };
    let mut db = a.db.lock().unwrap();
    let voice = db
        .voices
        .iter()
        .find(|v| v.id == voice_id)
        .cloned()
        .ok_or_else(unknown)?;
    a.validate_voice(&voice)?;
    let engine = a.engine(&voice.engine)?;
    engine
        .validate_files(&voice, &a.paths)
        .map_err(|_| bad("请先设置可用的参考音频和权重"))?;
    let mut next: Vec<_> = db.links.iter().filter(|l| l.active(now)).cloned().collect();
    if next.iter().filter(|l| l.voice.id == voice_id).count() >= 100 {
        return Err(bad("此音色已有 100 条有效链接，请先撤销不用的链接"));
    }
    let key = format!("{}{}", id(), id());
    let link = Link {
        id: id(),
        key_hash: Sha256::digest(key.as_bytes()).into(),
        voice,
        created_at: now,
        expires_at,
    };
    let mut result = link.summary();
    result["url"] = json!(format!("/api/tts/{}?apikey={key}", link.id));
    next.push(link);
    save(&a.paths.data, "links.json", &next).map_err(|_| internal())?;
    db.links = next;
    Ok(Json(result))
}

// Revoke before committing a voice deletion. Re-creating an ID must never revive its keys.
pub fn remove(db: &mut Db, paths: &Paths, voice_id: &str, link_id: Option<&str>) -> R<()> {
    let keep = |l: &Link| l.voice.id != voice_id || link_id.is_some_and(|id| l.id != id);
    let next = db.links.iter().filter(|l| keep(l)).collect::<Vec<_>>();
    if next.len() == db.links.len() {
        return if link_id.is_some() {
            Err(unknown())
        } else {
            Ok(())
        };
    }
    save(&paths.data, "links.json", &next).map_err(|_| internal())?;
    db.links.retain(keep);
    Ok(())
}

pub async fn revoke(
    State(a): State<App>,
    Path((voice_id, link_id)): Path<(String, String)>,
) -> R<Json<Value>> {
    remove(
        &mut a.db.lock().unwrap(),
        &a.paths,
        &voice_id,
        Some(&link_id),
    )?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Params {
    #[serde(default)]
    apikey: String,
    text: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Speech {
    text: String,
}

type Parsed = Result<Query<Params>, QueryRejection>;

fn authorize(a: &App, id: &str, params: Parsed) -> R<(Voice, Option<String>)> {
    let Query(p) = params.map_err(|_| bad("请仅提供 apikey 和 text"))?;
    let hash: [u8; 32] = Sha256::digest(p.apikey.as_bytes()).into();
    let now = Utc::now().timestamp();
    let db = a.db.lock().unwrap();
    let link = db
        .links
        .iter()
        .find(|l| {
            l.id == id
                && bool::from(l.key_hash.ct_eq(&hash))
                && l.active(now)
                && db.voices.iter().any(|v| v.id == l.voice.id)
        })
        .ok_or(Fault(StatusCode::UNAUTHORIZED, "API 密钥无效或已过期"))?;
    Ok((link.voice.clone(), p.text))
}

pub async fn by_query(State(a): State<App>, Path(id): Path<String>, params: Parsed) -> R<Response> {
    let (voice, text) = authorize(&a, &id, params)?;
    super::synthesize(a, voice, text.unwrap_or_default(), None).await
}

pub async fn by_body(
    State(a): State<App>,
    Path(id): Path<String>,
    params: Parsed,
    Json(body): Json<Speech>,
) -> R<Response> {
    let (voice, query_text) = authorize(&a, &id, params)?;
    if query_text.is_some() {
        return Err(bad("POST 请求请仅在 JSON 中提供 text"));
    }
    super::synthesize(a, voice, body.text, None).await
}
