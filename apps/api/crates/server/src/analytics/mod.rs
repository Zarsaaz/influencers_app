//! Traffic analytics for the owner console, cheap by design (SPEC §17): the request
//! path never touches Redis or Postgres for analytics.
//!
//! - **API requests:** [`record_request`] (a middleware) counts every response in
//!   memory ([`counters::ApiCounters`]): minute × route template (`MatchedPath`, or
//!   `unmatched`) × status class, with a latency histogram and the 429 count.
//!   `/health/*` and the page-view beacon are not counted.
//! - **Daily active users:** [`Analytics::record_active_user`] (called by the `AuthUser`
//!   extractor) adds the user id to an in-memory set per Asia/Karachi day.
//! - **Flush:** every 60 s [`Analytics::flush`] writes both to Redis in ONE pipeline:
//!   `HINCRBY tr:api:{yyyymmddHHMM} {route}|{class}|{metric} n` (+ `SADD tr:api:index`)
//!   and `PFADD tr:dau:{yyyymmdd} {user ids}`. Minute keys expire after 48 h. When
//!   Redis fails, the counts stay in memory for the next flush (bounded), and counts for
//!   minutes older than [`LATE_AFTER_MINUTES`] move to the current minute, so a minute
//!   that may already be rolled up is never written again.
//! - **Page views:** the beacon ([`beacon`]) writes `tr:pv:{yyyymmddHH}` (path → views)
//!   and the visitor HyperLogLogs `tr:uv:{yyyymmdd}` / `tr:uvh:{yyyymmddHH}` in one Lua
//!   call per page view, behind its rate limit.
//! - **Rollup:** the `traffic_rollup` job moves finished minutes and hours into
//!   `traffic_hourly` / `traffic_daily` (see `jobs::traffic_rollup`).
//!
//! Minute and hour keys are UTC; day keys are Asia/Karachi dates.

pub mod beacon;
pub mod counters;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::extract::{MatchedPath, Request, State};
use axum::middleware::Next;
use axum::response::Response;
use domain::calendar::karachi_date;
use redis::aio::ConnectionManager;
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time};
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use uuid::Uuid;

use self::counters::{ApiCounters, Cell, CellKey, UNMATCHED_ROUTE};
use crate::state::AppState;

/// How often the in-memory counters are written to Redis.
pub const FLUSH_INTERVAL: Duration = Duration::from_mins(1);
/// Counts retried after a failed flush that are older than this many minutes move to
/// the current minute (the rollup only reads minutes at least
/// `jobs::traffic_rollup::MIN_AGE_MINUTES` old, so it never misses them).
pub const LATE_AFTER_MINUTES: i64 = 2;
/// Minute and hour keys live this long.
pub const MINUTE_KEY_TTL: Duration = Duration::from_hours(48);
/// Day keys (HyperLogLogs) live this long, so yesterday is still there to roll up.
pub const DAY_KEY_TTL: Duration = Duration::from_hours(72);
/// Rollup markers live a little longer than the keys they mark.
pub const DONE_MARKER_TTL: Duration = Duration::from_hours(50);
/// At most this many (minute, route, class) cells wait in memory after failed flushes.
pub const MAX_PENDING_CELLS: usize = 20_000;
/// At most this many user ids per day wait in memory.
pub const MAX_PENDING_USERS: usize = 200_000;

const FLUSH_TIMEOUT: Duration = Duration::from_secs(5);
/// Paths never counted as API traffic.
const UNCOUNTED_PREFIX: &str = "/health";

/// Redis key names under the console prefix (`tr` by default).
#[derive(Debug, Clone, Copy)]
pub struct Keys<'a>(pub &'a str);

impl Keys<'_> {
    /// Hash of one UTC minute's API counters.
    pub fn api_minute(self, minute: i64) -> String {
        format!("{}:api:{}", self.0, minute_label(minute))
    }

    /// Set of minute labels flushed but not rolled up yet.
    pub fn api_index(self) -> String {
        format!("{}:api:index", self.0)
    }

    /// Marker: this minute is in `traffic_hourly`.
    pub fn api_done(self, minute: i64) -> String {
        format!("{}:done:api:{}", self.0, minute_label(minute))
    }

    /// Hash of one UTC hour's page views (path → views).
    pub fn page_hour(self, hour: i64) -> String {
        format!("{}:pv:{}", self.0, hour_label(hour))
    }

    /// Marker: this hour's page views are in `traffic_hourly`.
    pub fn page_done(self, hour: i64) -> String {
        format!("{}:done:pv:{}", self.0, hour_label(hour))
    }

    /// HyperLogLog of one Asia/Karachi day's visitors.
    pub fn visitors_day(self, day: Date) -> String {
        format!("{}:uv:{}", self.0, day_label(day))
    }

    /// HyperLogLog of one UTC hour's visitors.
    pub fn visitors_hour(self, hour: i64) -> String {
        format!("{}:uvh:{}", self.0, hour_label(hour))
    }

    /// HyperLogLog of one Asia/Karachi day's signed-in users.
    pub fn dau_day(self, day: Date) -> String {
        format!("{}:dau:{}", self.0, day_label(day))
    }

    /// A cached owner console response.
    pub fn cache(self, name: &str) -> String {
        format!("{}:cache:{name}", self.0)
    }
}

/// `202612021530`: a UTC minute (unix minute = unix time / 60).
pub fn minute_label(minute: i64) -> String {
    let at = OffsetDateTime::from_unix_timestamp(minute.saturating_mul(60))
        .unwrap_or(OffsetDateTime::UNIX_EPOCH);
    format!(
        "{:04}{:02}{:02}{:02}{:02}",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute()
    )
}

/// Reverses [`minute_label`].
pub fn parse_minute_label(label: &str) -> Option<i64> {
    if label.len() != 12 || !label.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = |range: std::ops::Range<usize>| label.get(range)?.parse::<u16>().ok();
    let year = i32::from(number(0..4)?);
    let month = Month::try_from(u8::try_from(number(4..6)?).ok()?).ok()?;
    let day = u8::try_from(number(6..8)?).ok()?;
    let hour = u8::try_from(number(8..10)?).ok()?;
    let minute = u8::try_from(number(10..12)?).ok()?;
    let at = PrimitiveDateTime::new(
        Date::from_calendar_date(year, month, day).ok()?,
        Time::from_hms(hour, minute, 0).ok()?,
    )
    .assume_utc();
    Some(at.unix_timestamp().div_euclid(60))
}

/// `2026120215`: a UTC hour (unix hour = unix time / 3600).
pub fn hour_label(hour: i64) -> String {
    let at = OffsetDateTime::from_unix_timestamp(hour.saturating_mul(3600))
        .unwrap_or(OffsetDateTime::UNIX_EPOCH);
    format!(
        "{:04}{:02}{:02}{:02}",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour()
    )
}

/// `20261202`: a calendar date.
pub fn day_label(day: Date) -> String {
    format!(
        "{:04}{:02}{:02}",
        day.year(),
        u8::from(day.month()),
        day.day()
    )
}

/// The instant a unix hour starts.
pub fn hour_start(hour: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(hour.saturating_mul(3600))
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

fn now_unix() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}

/// Why page-view beacons were dropped, plus how many were counted (since startup).
#[derive(Debug, Default)]
pub struct BeaconStats {
    pub accepted: AtomicU64,
    pub invalid: AtomicU64,
    pub bot: AtomicU64,
    pub prefetch: AtomicU64,
    pub rate_limited: AtomicU64,
    pub unavailable: AtomicU64,
}

impl BeaconStats {
    pub fn dropped(&self) -> u64 {
        [
            &self.invalid,
            &self.bot,
            &self.prefetch,
            &self.rate_limited,
            &self.unavailable,
        ]
        .iter()
        .map(|counter| counter.load(Ordering::Relaxed))
        .sum()
    }
}

/// What a flush wrote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FlushReport {
    pub ok: bool,
    /// (minute, route, class) cells written.
    pub cells: usize,
    /// Distinct minutes written.
    pub minutes: usize,
    /// User ids added to the daily-active HyperLogLogs.
    pub users: usize,
}

#[derive(Debug, Default)]
struct Pending {
    cells: HashMap<CellKey, Cell>,
    users: HashMap<Date, HashSet<Uuid>>,
}

/// The in-memory side of analytics, shared by the middleware, the `AuthUser` extractor,
/// the beacon and the flusher.
pub struct Analytics {
    prefix: String,
    api: ApiCounters,
    active_users: Mutex<HashMap<Date, HashSet<Uuid>>>,
    /// Counts kept after a failed flush.
    pending: Mutex<Pending>,
    flush_lock: tokio::sync::Mutex<()>,
    pub beacon: BeaconStats,
    /// Unix seconds of the last successful flush (0: none yet).
    last_flush_ok: AtomicI64,
    flush_failures: AtomicU64,
    /// Cells or user ids dropped because too much was waiting.
    flush_dropped: AtomicU64,
    started: Instant,
}

impl std::fmt::Debug for Analytics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Analytics")
            .field("prefix", &self.prefix)
            .finish_non_exhaustive()
    }
}

impl Analytics {
    pub fn new(prefix: impl Into<String>) -> Self {
        Self {
            prefix: prefix.into(),
            api: ApiCounters::new(),
            active_users: Mutex::new(HashMap::new()),
            pending: Mutex::new(Pending::default()),
            flush_lock: tokio::sync::Mutex::new(()),
            beacon: BeaconStats::default(),
            last_flush_ok: AtomicI64::new(0),
            flush_failures: AtomicU64::new(0),
            flush_dropped: AtomicU64::new(0),
            started: Instant::now(),
        }
    }

    pub fn keys(&self) -> Keys<'_> {
        Keys(&self.prefix)
    }

    /// Counts one API response (in memory only).
    pub fn record_api(&self, route: &str, status: u16, latency: Duration) {
        self.api.record(route, status, latency, now_unix());
    }

    /// Notes a signed-in user as active today (in memory only).
    pub fn record_active_user(&self, user_id: Uuid) {
        let today = karachi_date(OffsetDateTime::now_utc());
        let mut users = self
            .active_users
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let set = users.entry(today).or_default();
        if set.len() < MAX_PENDING_USERS {
            set.insert(user_id);
        }
    }

    /// When the last flush succeeded, if any.
    pub fn last_flush_ok(&self) -> Option<OffsetDateTime> {
        match self.last_flush_ok.load(Ordering::Relaxed) {
            0 => None,
            secs => OffsetDateTime::from_unix_timestamp(secs).ok(),
        }
    }

    /// Seconds since the last successful flush (or since startup, before the first).
    pub fn flush_lag_secs(&self) -> u64 {
        match self.last_flush_ok.load(Ordering::Relaxed) {
            0 => self.started.elapsed().as_secs(),
            secs => u64::try_from(now_unix().saturating_sub(secs)).unwrap_or(0),
        }
    }

    pub fn flush_failures(&self) -> u64 {
        self.flush_failures.load(Ordering::Relaxed)
    }

    pub fn flush_dropped(&self) -> u64 {
        self.flush_dropped.load(Ordering::Relaxed)
    }

    /// Writes everything counted since the last successful flush to Redis in one
    /// pipeline. On failure the counts are kept for the next flush.
    pub async fn flush(&self, redis: &ConnectionManager) -> FlushReport {
        let _serialized = self.flush_lock.lock().await;
        let now_minute = now_unix().div_euclid(60);
        let mut batch =
            std::mem::take(&mut *self.pending.lock().unwrap_or_else(PoisonError::into_inner));
        counters::merge(&mut batch.cells, self.api.drain());
        let users = std::mem::take(
            &mut *self
                .active_users
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        for (day, ids) in users {
            batch.users.entry(day).or_default().extend(ids);
        }
        self.rebucket_late(&mut batch, now_minute);

        if batch.cells.is_empty() && batch.users.is_empty() {
            self.last_flush_ok.store(now_unix(), Ordering::Relaxed);
            return FlushReport {
                ok: true,
                ..FlushReport::default()
            };
        }

        let keys = self.keys();
        let mut pipe = redis::pipe();
        let mut minutes: HashSet<i64> = HashSet::new();
        for (key, cell) in &batch.cells {
            let hash = keys.api_minute(key.minute);
            for (field, value) in counters::encode_fields(&key.route, key.class, cell) {
                pipe.cmd("HINCRBY")
                    .arg(&hash)
                    .arg(field)
                    .arg(value)
                    .ignore();
            }
            minutes.insert(key.minute);
        }
        for minute in &minutes {
            pipe.cmd("EXPIRE")
                .arg(keys.api_minute(*minute))
                .arg(MINUTE_KEY_TTL.as_secs())
                .ignore();
            pipe.cmd("SADD")
                .arg(keys.api_index())
                .arg(minute_label(*minute))
                .ignore();
        }
        if !minutes.is_empty() {
            pipe.cmd("EXPIRE")
                .arg(keys.api_index())
                .arg(MINUTE_KEY_TTL.as_secs())
                .ignore();
        }
        let mut user_count = 0;
        for (day, ids) in &batch.users {
            if ids.is_empty() {
                continue;
            }
            user_count += ids.len();
            let key = keys.dau_day(*day);
            let mut cmd = redis::cmd("PFADD");
            cmd.arg(&key);
            for id in ids {
                cmd.arg(id.simple().to_string());
            }
            pipe.add_command(cmd).ignore();
            pipe.cmd("EXPIRE")
                .arg(&key)
                .arg(DAY_KEY_TTL.as_secs())
                .ignore();
        }

        let mut conn = redis.clone();
        let result = tokio::time::timeout(FLUSH_TIMEOUT, pipe.query_async::<()>(&mut conn)).await;
        let report = FlushReport {
            ok: false,
            cells: batch.cells.len(),
            minutes: minutes.len(),
            users: user_count,
        };
        match result {
            Ok(Ok(())) => {
                self.last_flush_ok.store(now_unix(), Ordering::Relaxed);
                FlushReport { ok: true, ..report }
            }
            outcome => {
                let error = match outcome {
                    Ok(Err(error)) => error.to_string(),
                    _ => format!("redis did not answer within {FLUSH_TIMEOUT:?}"),
                };
                self.flush_failures.fetch_add(1, Ordering::Relaxed);
                tracing::warn!(
                    %error,
                    cells = report.cells,
                    "analytics flush failed; keeping the counts for the next flush"
                );
                self.keep_for_next_flush(batch);
                report
            }
        }
    }

    /// Moves cells of minutes older than [`LATE_AFTER_MINUTES`] to `now_minute`.
    fn rebucket_late(&self, batch: &mut Pending, now_minute: i64) {
        let late: Vec<CellKey> = batch
            .cells
            .keys()
            .filter(|key| key.minute < now_minute - LATE_AFTER_MINUTES)
            .cloned()
            .collect();
        for key in late {
            if let Some(cell) = batch.cells.remove(&key) {
                batch
                    .cells
                    .entry(CellKey {
                        minute: now_minute,
                        ..key
                    })
                    .or_default()
                    .add(&cell);
            }
        }
        if batch.cells.len() > MAX_PENDING_CELLS {
            let extra = batch.cells.len() - MAX_PENDING_CELLS;
            let drop: Vec<CellKey> = batch.cells.keys().take(extra).cloned().collect();
            for key in drop {
                batch.cells.remove(&key);
            }
            self.flush_dropped
                .fetch_add(u64::try_from(extra).unwrap_or(u64::MAX), Ordering::Relaxed);
        }
    }

    fn keep_for_next_flush(&self, batch: Pending) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        counters::merge(&mut pending.cells, batch.cells);
        let mut dropped = 0_usize;
        for (day, ids) in batch.users {
            let set = pending.users.entry(day).or_default();
            for id in ids {
                if set.len() < MAX_PENDING_USERS {
                    set.insert(id);
                } else {
                    dropped += 1;
                }
            }
        }
        // Yesterday's users are only useful until the rollup finalizes yesterday.
        if pending.users.len() > 3 {
            let mut days: Vec<Date> = pending.users.keys().copied().collect();
            days.sort_unstable();
            for day in days.iter().take(days.len() - 3) {
                dropped += pending.users.remove(day).map_or(0, |ids| ids.len());
            }
        }
        if dropped > 0 {
            self.flush_dropped.fetch_add(
                u64::try_from(dropped).unwrap_or(u64::MAX),
                Ordering::Relaxed,
            );
        }
    }
}

/// Middleware: counts every response in memory (no I/O). Attach outermost, so the
/// status and latency include every other layer.
pub async fn record_request(
    State(analytics): State<Arc<Analytics>>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if path.starts_with(UNCOUNTED_PREFIX) || path == beacon::BEACON_PATH {
        return next.run(request).await;
    }
    let route = request.extensions().get::<MatchedPath>().cloned();
    let started = Instant::now();
    let response = next.run(request).await;
    analytics.record_api(
        route.as_ref().map_or(UNMATCHED_ROUTE, MatchedPath::as_str),
        response.status().as_u16(),
        started.elapsed(),
    );
    response
}

/// Flushes every [`FLUSH_INTERVAL`] until `shutdown`, then once more.
pub fn spawn_flusher(state: &AppState, shutdown: CancellationToken) {
    let analytics = state.analytics.clone();
    let redis = state.redis.clone();
    state.background.spawn(
        async move {
            let first = tokio::time::Instant::now() + FLUSH_INTERVAL;
            let mut ticks = tokio::time::interval_at(first, FLUSH_INTERVAL);
            ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    () = shutdown.cancelled() => {
                        analytics.flush(&redis).await;
                        break;
                    }
                    _ = ticks.tick() => {
                        analytics.flush(&redis).await;
                    }
                }
            }
        }
        .instrument(tracing::info_span!("analytics_flush")),
    );
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    #[test]
    fn labels() {
        let at = datetime!(2026-12-02 15:30:59 UTC).unix_timestamp();
        let minute = at.div_euclid(60);
        assert_eq!(minute_label(minute), "202612021530");
        assert_eq!(parse_minute_label("202612021530"), Some(minute));
        assert_eq!(parse_minute_label("2026120215"), None);
        assert_eq!(parse_minute_label("202613021530"), None);
        assert_eq!(hour_label(at.div_euclid(3600)), "2026120215");
        assert_eq!(day_label(date!(2026 - 01 - 05)), "20260105");
        assert_eq!(
            hour_start(at.div_euclid(3600)),
            datetime!(2026-12-02 15:00 UTC)
        );
        let keys = Keys("tr");
        assert_eq!(keys.api_minute(minute), "tr:api:202612021530");
        assert_eq!(keys.api_done(minute), "tr:done:api:202612021530");
        assert_eq!(keys.page_hour(at.div_euclid(3600)), "tr:pv:2026120215");
        assert_eq!(keys.dau_day(date!(2026 - 12 - 02)), "tr:dau:20261202");
        assert_eq!(keys.visitors_day(date!(2026 - 12 - 02)), "tr:uv:20261202");
        assert_eq!(keys.cache("overview"), "tr:cache:overview");
    }

    #[test]
    fn late_counts_move_to_the_current_minute() {
        let analytics = Analytics::new("t");
        let now_minute = 1_000_000;
        let mut cell = Cell::default();
        cell.record(5, false);
        let key = |minute| CellKey {
            minute,
            route: "/a".into(),
            class: 2,
        };
        let mut batch = Pending::default();
        batch.cells.insert(key(now_minute - 10), cell);
        batch.cells.insert(key(now_minute - 1), cell);
        batch.cells.insert(key(now_minute), cell);
        analytics.rebucket_late(&mut batch, now_minute);
        assert_eq!(batch.cells.len(), 2);
        assert_eq!(batch.cells[&key(now_minute)].count, 2);
        assert_eq!(batch.cells[&key(now_minute - 1)].count, 1);
    }

    #[test]
    fn active_users_are_deduplicated_per_day() {
        let analytics = Analytics::new("t");
        let id = Uuid::now_v7();
        analytics.record_active_user(id);
        analytics.record_active_user(id);
        analytics.record_active_user(Uuid::now_v7());
        let users = analytics.active_users.lock().unwrap();
        assert_eq!(users.values().map(HashSet::len).sum::<usize>(), 2);
    }
}
