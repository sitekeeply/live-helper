//! One room probe per service, independent of open management tabs.
//! A probe only reports status. An opted-in start revalidates the exact
//! target and session through the same path as a manual start.
use super::{
    conflict, ensure_target, internal, now, App, Collector, Detection, Json, Room, State, R,
};
use serde_json::{json, Value};
use std::{sync::Mutex, time::Duration};
use tokio::{sync::Notify, time::Instant};

pub(crate) const DEFAULT_SECONDS: u64 = 60;

#[derive(Clone, PartialEq)]
pub(crate) struct Schedule {
    pub enabled: bool,
    pub seconds: u64,
    pub auto_collect: bool,
    pub held_session: Option<String>,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            enabled: true,
            seconds: DEFAULT_SECONDS,
            auto_collect: false,
            held_session: None,
        }
    }
}
const CHANGE_DELAY: Duration = Duration::from_secs(1);

pub(crate) fn automatic() -> bool {
    std::env::var("LIVE_HELPER_ROOM_MONITOR").as_deref() != Ok("0")
}

#[derive(Default)]
pub(super) struct Monitor {
    data: Mutex<Snapshot>,
    wake: Notify,
}

#[derive(Default)]
struct Snapshot {
    room: String,
    schedule: Schedule,
    starting: bool,
    epoch: u64,
    report: Option<Detection>,
    checked_at: Option<i64>,
    due: Option<Instant>,
    checking: bool,
    active: bool,
    paused: bool,
    failure: Option<&'static str>,
}

impl Snapshot {
    fn schedule_next(&mut self, soon: bool) {
        self.due = (!self.room.is_empty()
            && self.schedule.enabled
            && automatic()
            && !self.paused
            && !self.active
            && !self.checking
            && !self.starting)
            .then(|| {
                Instant::now()
                    + if soon {
                        CHANGE_DELAY
                    } else {
                        Duration::from_secs(self.schedule.seconds)
                    }
            });
    }

    fn reset(&mut self, room: &str) {
        *self = Self {
            room: room.to_owned(),
            epoch: self.epoch.wrapping_add(1),
            schedule: std::mem::take(&mut self.schedule),
            ..Self::default()
        };
        self.schedule_next(true);
    }

    fn configure(&mut self, room: &str, schedule: Schedule) {
        if self.room != room {
            self.schedule = schedule;
            // A manual API subscription may predate the first saved room.
            // room_edit already verified that the active room matches.
            if self.active {
                self.room = room.to_owned();
            } else {
                self.reset(room);
            }
            return;
        }
        if self.schedule == schedule {
            return;
        }
        let enabled = !self.schedule.enabled && schedule.enabled;
        let armed = !self.schedule.auto_collect && schedule.auto_collect;
        let invalidate = self.schedule.auto_collect != schedule.auto_collect
            || self.schedule.enabled != schedule.enabled;
        self.schedule = schedule;
        // An interval change does not discard an active probe or a live source.
        if invalidate {
            self.epoch = self.epoch.wrapping_add(1);
            self.checking = false;
            self.starting = false;
        }
        self.schedule_next(enabled || armed || self.checked_at.is_none());
    }

    fn start_request(&mut self, epoch: u64) -> Option<super::Start> {
        let report = self.report.as_ref()?;
        let session = report.session_id.as_ref()?;
        if self.epoch != epoch
            || self.active
            || self.paused
            || self.checking
            || self.starting
            || !self.schedule.auto_collect
            || self.schedule.held_session.as_ref() == Some(session)
            || !report.source
            || report.status != super::Status::Live
            || !super::valid_id(session)
            || report.capabilities.is_empty()
        {
            return None;
        }
        self.starting = true;
        self.due = None;
        Some(super::Start {
            room_id: self.room.clone(),
            session_id: session.clone(),
        })
    }

    fn permits(&self, room: &str, ticket: Option<u64>) -> bool {
        if self.active || self.paused || (!self.room.is_empty() && self.room != room) {
            return false;
        }
        match ticket {
            Some(ticket) => self.starting && self.schedule.auto_collect && self.epoch == ticket,
            None => !self.starting,
        }
    }

    fn finish(&mut self, epoch: u64, result: &R<Json<Detection>>) {
        if self.epoch != epoch || self.active {
            return;
        }
        self.checking = false;
        self.checked_at = Some(now());
        self.report = None;
        self.failure = None;
        self.paused = false;
        match result {
            Ok(Json(report)) if report.room_id == self.room => {
                self.paused = report.access_required;
                self.report = Some(report.clone());
            }
            Err(e) => self.failure = Some(e.1),
            _ => {}
        }
        self.schedule_next(false);
    }
    fn view(&self) -> Value {
        if self.room.is_empty() {
            return Value::Null;
        }
        let mut value = self.report.as_ref().map_or_else(
            || {
                json!({
                    "room_id":self.room,"status":"unknown","source":false,
                    "session_id":null,"capabilities":[],"detail":self.failure
                })
            },
            |report| json!(report),
        );
        value["checking"] = json!(self.checking || self.checked_at.is_none() && self.due.is_some());
        value["checked_at"] = json!(self.checked_at);
        value["paused"] = json!(self.paused);
        value["starting"] = json!(self.starting);
        value["auto_collect_held"] = json!(
            self.schedule.auto_collect
                && self
                    .report
                    .as_ref()
                    .is_some_and(|r| r.status == super::Status::Live
                        && r.session_id.is_some()
                        && r.session_id == self.schedule.held_session)
        );
        value
    }
}

impl Collector {
    pub(super) fn configured_room(&self) -> R<String> {
        Ok(self
            .monitor
            .data
            .lock()
            .map_err(|_| internal())?
            .room
            .clone())
    }
    // Follow the collection -> model lock order for room edits. Keep the
    // current subscription stable until the preference has been committed.
    pub(crate) fn room_edit(&self, room: &str) -> R<impl Drop + '_> {
        if !room.is_empty() {
            ensure_target(room)?;
        }
        let guard = self.current.lock().map_err(|_| internal())?;
        if guard
            .as_ref()
            .is_some_and(|c| c.cancel.is_some() && c.run.room_id != room)
        {
            return Err(conflict());
        }
        Ok(guard)
    }
    pub(crate) fn configure_room(&self, room: &str, schedule: Schedule) -> R<()> {
        let mut s = self.monitor.data.lock().map_err(|_| internal())?;
        if s.room != room || s.schedule != schedule {
            s.configure(room, schedule);
            self.monitor.wake.notify_one();
        }
        Ok(())
    }
    pub(super) fn permits_start(&self, room: &str, ticket: Option<u64>) -> R<()> {
        let s = self.monitor.data.lock().map_err(|_| internal())?;
        if !s.permits(room, ticket) {
            return Err(conflict());
        }
        Ok(())
    }
    // A start always revalidates the room. A failure must retire the earlier
    // positive probe, including when a login wall appeared during subscribe.
    pub(super) fn start_failed(
        &self,
        room: &str,
        session: &str,
        report: Option<&Detection>,
        error: &crate::Fault,
        ticket: Option<u64>,
    ) {
        if let Ok(mut s) = self.monitor.data.lock() {
            if !s.permits(room, ticket)
                || s.room != room
                || s.report.as_ref().and_then(|r| r.session_id.as_deref()) != Some(session)
            {
                return;
            }
            s.epoch = s.epoch.wrapping_add(1);
            s.report = report
                .filter(|r| matches!(r.status, super::Status::Ended | super::Status::Offline))
                .cloned();
            s.failure = Some(error.1);
            s.checked_at = Some(now());
            s.checking = false;
            s.paused = report.is_some_and(|r| r.access_required);
            #[cfg(unix)]
            if super::browser::needs_access(error) {
                s.paused = true;
            }
            s.starting = false;
            s.schedule_next(false);
            self.monitor.wake.notify_one();
        }
    }

    pub(super) fn room_started(&self, room: &str, ticket: Option<u64>) -> R<()> {
        let mut s = self.monitor.data.lock().map_err(|_| internal())?;
        if !s.permits(room, ticket) {
            return Err(conflict());
        }
        s.epoch = s.epoch.wrapping_add(1);
        s.checking = false;
        s.starting = false;
        s.due = None;
        s.active = true;
        self.monitor.wake.notify_one();
        Ok(())
    }
    pub(super) fn room_stopped(&self, reason: &str, session: &str) {
        if let Ok(mut s) = self.monitor.data.lock() {
            if !s.active {
                return;
            }
            let room = s.room.clone();
            s.reset(&room);
            if matches!(reason, "manual" | "limit" | "invalid" | "ended" | "changed")
                && s.schedule.auto_collect
            {
                s.schedule.held_session = Some(session.to_owned());
            }
            if reason != "manual" {
                s.schedule_next(false);
            }
            if matches!(reason, "blocked" | "login_required") {
                s.paused = true;
                s.due = None;
                s.failure = Some(if reason == "blocked" {
                    "需要验证，恢复访问后请重新检测。"
                } else {
                    "需要登录，恢复访问后请重新检测。"
                });
            }
            self.monitor.wake.notify_one();
        }
    }
}

// A response from before a settings change or a new capture cannot change
// the currently displayed room, even after a quick switch from A to B to A.
async fn run_check(app: App, room: Room, expected: Option<u64>) -> R<Json<Detection>> {
    let monitor = &app.collector.monitor;
    let epoch = {
        let mut s = monitor.data.lock().map_err(|_| internal())?;
        if expected.is_some_and(|e| {
            e != s.epoch
                || s.active
                || s.paused
                || s.room != room.room_id
                || !s.schedule.enabled
                || s.due.is_none_or(|due| due > Instant::now())
        }) {
            return Err(conflict());
        }
        if s.room == room.room_id && !s.room.is_empty() && room.check_details {
            if s.checking || s.active || s.starting {
                return Err(conflict());
            }
            s.checking = true;
            s.due = None;
            Some(s.epoch)
        } else {
            None
        }
    };
    let result = super::lookup(&app, room).await;
    if let Some(epoch) = epoch {
        let launch = {
            let mut s = monitor.data.lock().map_err(|_| internal())?;
            s.finish(epoch, &result);
            s.start_request(epoch)
        };
        monitor.wake.notify_one();
        if let Some(request) = launch {
            // The request belongs to this configuration generation. Closing a
            // tab cannot interrupt it; editing or disabling the rule can.
            let service = app.clone();
            tokio::spawn(async move {
                if let Err(error) = super::begin(&service, &request, Some(epoch)).await {
                    service.collector.start_failed(
                        &request.room_id,
                        &request.session_id,
                        None,
                        &error,
                        Some(epoch),
                    );
                }
            });
        }
    }
    result
}

pub async fn check(State(app): State<App>, Json(room): Json<Room>) -> R<Json<Detection>> {
    // A closed dialog must not strand a shared lookup in the checking state.
    tokio::spawn(run_check(app, room, None))
        .await
        .map_err(|_| internal())?
}

pub async fn room(State(app): State<App>) -> R<Json<Value>> {
    let active = app.collector.current.lock().map_err(|_| internal())?;
    if let Some(current) = active.as_ref().filter(|c| c.cancel.is_some()) {
        let run = &current.run;
        return Ok(Json(
            json!({"room_id":run.room_id,"session_id":run.session_id,"status":"live",
            "viewer_count":run.viewer_count,"checked_at":run.last_contact_at,"checking":false,
            "source":true,"browser":run.browser,"capabilities":current.allowed}),
        ));
    }
    let data = app.collector.monitor.data.lock().map_err(|_| internal())?;
    Ok(Json(data.view()))
}

pub(crate) async fn supervise(app: App) {
    if !automatic() {
        return std::future::pending::<()>().await;
    }
    let monitor = &app.collector.monitor;
    loop {
        let next = monitor
            .data
            .lock()
            .ok()
            .and_then(|s| s.due.map(|due| (due, s.room.clone(), s.epoch)));
        if let Some((due, room_id, epoch)) = next {
            tokio::select! {
                _=monitor.wake.notified()=>continue,
                _=tokio::time::sleep_until(due)=>{}
            }
            let _ = run_check(
                app.clone(),
                Room {
                    room_id,
                    check_details: true,
                },
                Some(epoch),
            )
            .await;
        } else {
            monitor.wake.notified().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report(room: &str, paused: bool) -> R<Json<Detection>> {
        Ok(Json(Detection {
            room_id: room.into(),
            status: super::super::Status::Live,
            session_id: Some("0123".into()),
            source: true,
            capabilities: vec![super::super::Kind::Chat],
            browser: true,
            detail: None,
            viewer_count: Some(234),
            access_required: paused,
        }))
    }
    #[test]
    fn first_room_save_keeps_manual_subscription() {
        let mut s = Snapshot {
            active: true,
            ..Snapshot::default()
        };
        s.configure("1", Schedule::default());
        assert!(s.active && s.due.is_none());
        assert!(!s.permits("1", None));
    }

    #[test]
    fn a_stopped_session_or_revoked_ticket_cannot_start() {
        let mut s = Snapshot::default();
        let mut schedule = Schedule {
            auto_collect: true,
            held_session: Some("0123".into()),
            ..Schedule::default()
        };
        s.configure("1", schedule.clone());
        s.finish(s.epoch, &report("1", false));
        assert!(s.start_request(s.epoch).is_none());
        schedule.held_session = None;
        s.configure("1", schedule);
        let ticket = s.epoch;
        assert!(s.start_request(ticket).is_some());
        assert!(s.permits("1", Some(ticket)));
        s.configure("1", Schedule::default());
        assert!(!s.permits("1", Some(ticket)));
        assert!(!s.starting);
    }

    #[test]
    fn late_results_do_not_revive_an_old_room() {
        let mut s = Snapshot::default();
        s.reset("1");
        let stale = s.epoch;
        s.reset("2");
        s.reset("1");
        s.finish(stale, &report("1", false));
        assert!(s.report.is_none());
        s.finish(s.epoch, &report("1", false));
        assert_eq!(s.view()["viewer_count"], 234);
        assert!(s
            .due
            .is_some_and(|at| at > Instant::now() + Duration::from_secs(58)));
        s.finish(s.epoch, &Err(conflict()));
        assert_eq!(s.view()["status"], "unknown");
        assert!(s.view()["viewer_count"].is_null());
        s.reset("");
        assert!(s.view().is_null() && s.due.is_none());
    }
    #[test]
    fn failed_revalidation_clears_old_permission() {
        let c = Collector::default();
        c.configure_room("1", Schedule::default()).unwrap();
        {
            let mut s = c.monitor.data.lock().unwrap();
            let epoch = s.epoch;
            s.finish(epoch, &report("1", false));
        }
        let denied = report("1", true).unwrap();
        c.start_failed("1", "0123", Some(&denied.0), &conflict(), None);
        assert!(c.permits_start("1", None).is_err());
        let s = c.monitor.data.lock().unwrap();
        assert!(s.paused && s.due.is_none() && s.report.is_none());
        assert_eq!(s.view()["status"], "unknown");
    }

    #[test]
    fn access_restrictions_require_a_manual_check() {
        let mut s = Snapshot::default();
        s.reset("1");
        s.finish(s.epoch, &report("1", true));
        assert!(s.paused && s.due.is_none());
        s.finish(s.epoch, &report("1", false));
        assert!(!s.paused && s.due.is_some());
    }
}
