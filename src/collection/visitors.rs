//! Per-room visitor counts and operator rules. Never persist chat text or
//! platform account IDs. A name-only row describes one broadcast, not a person.
use super::{bad, id, internal, App, Collector, Fault, Json, Kind, State, StatusCode, R};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

const PAGE: u32 = 50;
const SCHEMA: &str = "
PRAGMA foreign_keys=ON;
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
CREATE TABLE IF NOT EXISTS visitors(
 id INTEGER PRIMARY KEY,
 room TEXT NOT NULL, fingerprint BLOB NOT NULL, stable INTEGER NOT NULL,
 nickname TEXT NOT NULL, first_at INTEGER NOT NULL, last_at INTEGER NOT NULL,
 joins INTEGER NOT NULL DEFAULT 0, chats INTEGER NOT NULL DEFAULT 0,
 sessions INTEGER NOT NULL DEFAULT 0,
 alias TEXT NOT NULL DEFAULT '', is_host INTEGER NOT NULL DEFAULT 0,
 ignored INTEGER NOT NULL DEFAULT 0, revision TEXT NOT NULL DEFAULT '',
 UNIQUE(room,fingerprint)
);
CREATE INDEX IF NOT EXISTS by_room ON visitors(room,last_at DESC,id DESC);
CREATE INDEX IF NOT EXISTS by_name ON visitors(room,stable,nickname);
CREATE TABLE IF NOT EXISTS visits(
 visitor INTEGER NOT NULL REFERENCES visitors(id),
 broadcast BLOB NOT NULL, joins INTEGER NOT NULL, chats INTEGER NOT NULL,
 last_at INTEGER NOT NULL, PRIMARY KEY(visitor,broadcast)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS nickname_rules(
 room TEXT NOT NULL,nickname TEXT NOT NULL,alias TEXT NOT NULL,
 is_host INTEGER NOT NULL,ignored INTEGER NOT NULL,revision TEXT NOT NULL,
 PRIMARY KEY(room,nickname)
) WITHOUT ROWID;
CREATE VIEW IF NOT EXISTS directory AS
 SELECT v.id,v.room,v.stable,v.nickname,v.first_at,v.last_at,v.joins,v.chats,v.sessions,
 coalesce(r.alias,v.alias) AS alias,coalesce(r.is_host,v.is_host) AS is_host,
 coalesce(r.ignored,v.ignored) AS ignored,coalesce(r.revision,v.revision) AS revision,
 r.revision IS NOT NULL AS shared
 FROM visitors v LEFT JOIN nickname_rules r
 ON v.stable=0 AND v.room=r.room AND v.nickname=r.nickname;
";

fn unavailable() -> Fault {
    Fault(
        StatusCode::SERVICE_UNAVAILABLE,
        "访客记录不可用，请检查数据目录和磁盘空间",
    )
}
fn changed() -> Fault {
    Fault(StatusCode::CONFLICT, "访客设置或直播间已变化，请刷新后重试")
}
fn fingerprint(parts: &[&str]) -> [u8; 32] {
    let mut h = Sha256::new();
    for part in parts {
        h.update((part.len() as u64).to_be_bytes());
        h.update(part.as_bytes());
    }
    h.finalize().into()
}

#[derive(Clone)]
pub(super) struct Book(Arc<Mutex<Connection>>);

#[derive(Clone, Default, Serialize)]
pub(super) struct Policy {
    pub id: i64,
    pub alias: String,
    pub is_host: bool,
    pub ignored: bool,
}
impl Policy {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            alias: row.get("alias")?,
            is_host: row.get("is_host")?,
            ignored: row.get("ignored")?,
        })
    }
    pub fn allows(&self, kind: Kind) -> bool {
        !(self.ignored || self.is_host && kind == Kind::Join)
    }
}

impl Book {
    fn open(data: &Path) -> anyhow::Result<Self> {
        let dir = data.join("visitors");
        if !dir.try_exists()? {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                fs::DirBuilder::new().mode(0o700).create(&dir)?;
            }
            #[cfg(not(unix))]
            fs::create_dir(&dir)?;
        }
        let meta = dir.symlink_metadata()?;
        anyhow::ensure!(meta.is_dir(), "invalid visitor directory");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            anyhow::ensure!(
                meta.permissions().mode() & 0o077 == 0,
                "insecure visitor directory"
            );
        }
        let path = dir.join("visitors.sqlite3");
        if !path.try_exists()? {
            let mut file = fs::OpenOptions::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                file.mode(0o600);
            }
            file.write(true).create_new(true).open(&path)?;
        }
        let meta = path.symlink_metadata()?;
        anyhow::ensure!(meta.is_file(), "invalid visitor database");
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            anyhow::ensure!(
                meta.permissions().mode() & 0o077 == 0 && meta.nlink() == 1,
                "insecure visitor database"
            );
        }
        Ok(Self::initialize(Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?)?)
    }
    fn initialize(db: Connection) -> rusqlite::Result<Self> {
        db.busy_timeout(Duration::from_millis(500))?;
        db.execute_batch(SCHEMA)?;
        Ok(Self(Arc::new(Mutex::new(db))))
    }
    #[cfg(test)]
    pub(super) fn memory() -> Self {
        Self::initialize(Connection::open_in_memory().unwrap()).unwrap()
    }

    // Called only after source, broadcast, timestamp and duplicate checks.
    pub(super) fn record(
        &self,
        run: &super::Run,
        kind: Kind,
        viewer: Option<&str>,
        nickname: &str,
        at: i64,
    ) -> R<Policy> {
        let (room, session) = run.target();
        let name = nickname.trim();
        let key = match viewer {
            Some(account) => {
                fingerprint(&[room, if run.browser { "page" } else { "source" }, account])
            }
            None if !name.is_empty() => fingerprint(&[room, "name", session, name]),
            // An unnamed event cannot identify even a same-name group.
            None => fingerprint(&[room, "anonymous", &id()]),
        };
        let broadcast = fingerprint(&[room, session]);
        let mut db = self.0.lock().map_err(|_| internal())?;
        // A visible gift may use an existing alias. Never create a visitor,
        // record a chat, or retain a gift history from that notice.
        if kind == Kind::Gift {
            return db.query_row(
                "SELECT id,alias,is_host,ignored FROM directory WHERE id=(SELECT id FROM visitors WHERE room=?1 AND fingerprint=?2)",
                params![room, key.as_slice()], Policy::read,
            ).optional().map(Option::unwrap_or_default).map_err(|_| unavailable());
        }
        let mut record = || -> rusqlite::Result<Policy> {
            let tx = db.transaction()?;
            let visitor: i64 = tx
                .prepare_cached(
                    "
                INSERT INTO visitors(room,fingerprint,stable,nickname,first_at,last_at)
                VALUES(?1,?2,?3,?4,?5,?5)
                ON CONFLICT(room,fingerprint) DO UPDATE SET
                 nickname=coalesce(nullif(excluded.nickname,''),visitors.nickname),
                 last_at=excluded.last_at
                RETURNING id",
                )?
                .query_row(
                    params![room, key.as_slice(), viewer.is_some(), name, at],
                    |r| r.get(0),
                )?;
            let joins = kind == Kind::Join;
            let chats = kind == Kind::Chat;
            let first: bool = tx
                .prepare_cached(
                    "
                INSERT INTO visits(visitor,broadcast,joins,chats,last_at) VALUES(?1,?2,?3,?4,?5)
                ON CONFLICT(visitor,broadcast) DO UPDATE SET
                 joins=joins+excluded.joins,chats=chats+excluded.chats,last_at=excluded.last_at
                RETURNING joins+chats=1",
                )?
                .query_row(
                    params![visitor, broadcast.as_slice(), joins, chats, at],
                    |r| r.get(0),
                )?;
            tx.prepare_cached("UPDATE visitors SET joins=joins+?1,chats=chats+?2,sessions=sessions+?3 WHERE id=?4")?.execute(params![joins,chats,first,visitor])?;
            let policy = tx
                .prepare_cached("SELECT id,alias,is_host,ignored FROM directory WHERE id=?1")?
                .query_row([visitor], Policy::read)?;
            tx.commit()?;
            Ok(policy)
        };
        record().map_err(|_| unavailable())
    }
}

impl Collector {
    pub(super) fn book(&self, data: &Path) -> R<Book> {
        let mut slot = self.directory.lock().map_err(|_| internal())?;
        if let Some(book) = slot.as_ref() {
            return Ok(book.clone());
        }
        let book = Book::open(data).map_err(|_| unavailable())?;
        *slot = Some(book.clone());
        Ok(book)
    }
}

#[derive(Default, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Filter {
    #[default]
    All,
    Joined,
    Spoke,
    Hosts,
    Ignored,
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    filter: Filter,
    search: String,
    page: u32,
    current: bool,
    id: Option<i64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    room_id: String,
    id: i64,
    revision: String,
    alias: String,
    is_host: bool,
    ignored: bool,
    shared: bool,
}
impl Edit {
    fn validate(&mut self) -> R<()> {
        if self.alias.chars().any(|c| {
            c.is_control() || matches!(c,'\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        }) {
            return Err(bad("别名中不能有换行或控制字符"));
        }
        self.alias = self.alias.trim().to_owned();
        if self.alias.chars().count() > 24 {
            return Err(bad("别名最多 24 个字"));
        }
        if self.shared && self.alias.is_empty() && !self.is_host && !self.ignored {
            self.shared = false;
        }
        Ok(())
    }
}

impl Book {
    fn list(&self, room: &str, live: Option<&str>, query: &Query) -> R<Value> {
        if query.search.len() > 512 {
            return Err(bad("搜索内容过长"));
        }
        let db = self.0.lock().map_err(|_| internal())?;
        let search = query.search.trim();
        let scope = query
            .current
            .then(|| fingerprint(&[room, live.unwrap_or_default()]));
        let base = if query.current {
            "SELECT d.id,d.nickname,d.stable,d.alias,d.is_host,d.ignored,d.revision,d.shared,
             d.first_at,d.sessions,t.joins,t.chats,t.last_at FROM directory d
             JOIN visits t ON t.visitor=d.id AND t.broadcast=?2"
        } else {
            "SELECT * FROM directory d"
        };
        let sql = format!(
            "{base} WHERE d.room=?1 AND (?3='' OR instr(lower(d.nickname),lower(?3))>0
            OR instr(lower(d.alias),lower(?3))>0) AND (?4 IS NULL OR d.id=?4)"
        );
        let read = || -> rusqlite::Result<Value> {
            let bind = params![room, scope.as_ref().map(|h| h.as_slice()), search, query.id];
            let counters=db.prepare_cached(&format!(
                "SELECT count(*),total(joins>0),total(chats>0),total(is_host),total(ignored) FROM ({sql})"
            ))?.query_row(bind,|r|Ok([r.get::<_,u32>(0)?,r.get::<_,f64>(1)? as u32,r.get::<_,f64>(2)? as u32,
                r.get::<_,f64>(3)? as u32,r.get::<_,f64>(4)? as u32]))?;
            let [all, joined, spoke, hosts, ignored] = counters;
            let (predicate, count) = match query.filter {
                Filter::All => ("1", all),
                Filter::Joined => ("joins>0", joined),
                Filter::Spoke => ("chats>0", spoke),
                Filter::Hosts => ("is_host", hosts),
                Filter::Ignored => ("ignored", ignored),
            };
            let pages = count.div_ceil(PAGE).max(1);
            let page = query.page.clamp(1, pages);
            let mut select=db.prepare_cached(&format!(
                "SELECT * FROM ({sql}) WHERE {predicate} ORDER BY last_at DESC,id DESC LIMIT {PAGE} OFFSET ?5"
            ))?;
            let rows=select.query_map(params![room,scope.as_ref().map(|h|h.as_slice()),search,query.id,(page-1)*PAGE],|r|{
                Ok(json!({"id":r.get::<_,i64>("id")?, "nickname":r.get::<_,String>("nickname")?,
                    "stable":r.get::<_,bool>("stable")?,"alias":r.get::<_,String>("alias")?,
                    "is_host":r.get::<_,bool>("is_host")?,"ignored":r.get::<_,bool>("ignored")?,
                    "shared":r.get::<_,bool>("shared")?,"revision":r.get::<_,String>("revision")?,
                    "first_at":r.get::<_,i64>("first_at")?,"last_at":r.get::<_,i64>("last_at")?,
                    "joins":r.get::<_,i64>("joins")?,"chats":r.get::<_,i64>("chats")?,
                    "sessions":r.get::<_,i64>("sessions")?}))
            })?.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(
                json!({"room_id":room,"active":live.is_some(),"page":page,"pages":pages,
              "totals":{"all":all,"joined":joined,"spoke":spoke,"hosts":hosts,"ignored":ignored},
              "rows":rows}),
            )
        };
        read().map_err(|_| unavailable())
    }

    fn edit(&self, edit: &Edit, live: Option<&str>) -> R<Vec<Policy>> {
        let mut db = self.0.lock().map_err(|_| internal())?;
        let tx = db.transaction().map_err(|_| unavailable())?;
        let (stable,shared,name)=tx.query_row(
            "SELECT stable,shared,nickname FROM directory WHERE id=?1 AND room=?2 AND revision=?3",
            params![edit.id,edit.room_id,edit.revision],
            |r|Ok((r.get::<_,bool>(0)?,r.get::<_,bool>(1)?,r.get::<_,String>(2)?))
        ).optional().map_err(|_|unavailable())?.ok_or_else(changed)?;
        let rev = id();
        if edit.shared {
            if stable || name.is_empty() {
                return Err(bad("此记录不能按昵称匹配"));
            }
            tx.execute("INSERT INTO nickname_rules(room,nickname,alias,is_host,ignored,revision)
                    VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(room,nickname) DO UPDATE SET
                    alias=excluded.alias,is_host=excluded.is_host,ignored=excluded.ignored,revision=excluded.revision",
                    params![edit.room_id,name,edit.alias,edit.is_host,edit.ignored,rev]).map_err(|_|unavailable())?;
        } else {
            if shared {
                tx.execute(
                    "DELETE FROM nickname_rules WHERE room=?1 AND nickname=?2",
                    params![edit.room_id, name],
                )
                .map_err(|_| unavailable())?;
                // Invalidate other tabs which may predate the shared rule.
                tx.execute(
                    "UPDATE visitors SET revision=?1 WHERE room=?2 AND stable=0 AND nickname=?3",
                    params![rev, edit.room_id, name],
                )
                .map_err(|_| unavailable())?;
            }
            tx.execute(
                "UPDATE visitors SET alias=?1,is_host=?2,ignored=?3,revision=?4 WHERE id=?5",
                params![edit.alias, edit.is_host, edit.ignored, rev, edit.id],
            )
            .map_err(|_| unavailable())?;
        }
        let mut changed = vec![tx
            .query_row(
                "SELECT * FROM directory WHERE id=?1",
                [edit.id],
                Policy::read,
            )
            .map_err(|_| unavailable())?];
        // A nickname rule edited from an older broadcast can affect the current
        // name group too. Never assign it to a known account with the same name.
        if let Some(session) = live.filter(|_| shared || edit.shared) {
            let key = fingerprint(&[&edit.room_id, "name", session, &name]);
            if let Some(other) = tx
                .query_row(
                    "SELECT d.* FROM directory d JOIN visitors v ON d.id=v.id
               WHERE v.room=?1 AND v.fingerprint=?2 AND v.id<>?3",
                    params![edit.room_id, key.as_slice(), edit.id],
                    Policy::read,
                )
                .optional()
                .map_err(|_| unavailable())?
            {
                changed.push(other);
            }
        }
        tx.commit().map_err(|_| unavailable())?;
        Ok(changed)
    }
}

pub async fn list(State(app): State<App>, Json(query): Json<Query>) -> R<Json<Value>> {
    // Search terms stay out of access logs. Never accept an arbitrary room ID.
    let (room, session) = {
        let current = app.collector.current.lock().map_err(|_| internal())?;
        if let Some(c) = current.as_ref().filter(|c| c.cancel.is_some()) {
            (c.run.room_id.clone(), Some(c.run.session_id.clone()))
        } else {
            (app.collector.configured_room()?, None)
        }
    };
    tokio::task::spawn_blocking(move || {
        app.collector
            .book(&app.paths.data)?
            .list(&room, session.as_deref(), &query)
            .map(Json)
    })
    .await
    .map_err(|_| internal())?
}
pub async fn edit(State(app): State<App>, Json(mut edit): Json<Edit>) -> R<Json<Value>> {
    edit.validate()?;
    let mut slot = app.collector.current.lock().map_err(|_| internal())?;
    let active = slot.as_mut().filter(|c| c.cancel.is_some());
    let room = if let Some(c) = active.as_ref() {
        c.run.room_id.clone()
    } else {
        app.collector.configured_room()?
    };
    if room.is_empty() || room != edit.room_id {
        return Err(changed());
    }
    let session = active.as_ref().map(|c| c.run.session_id.as_str());
    let policies = app.collector.book(&app.paths.data)?.edit(&edit, session)?;
    if let Some(current) = active {
        for policy in policies {
            current.run.apply_visitor(&policy);
            app.models.visitor_changed(&current.run.run_id, policy.id);
        }
    }
    Ok(Json(json!({"saved":true})))
}
