//! `traffic_rollup` (every 15 min): moves finished Redis traffic counters into Postgres
//! (SPEC §17).
//!
//! - **API minutes** (`tr:api:{minute}`, listed in `tr:api:index`) at least
//!   [`MIN_AGE_MINUTES`] old are added into `traffic_hourly` (kind `api`, upsert-add);
//!   the flusher never writes minutes that old (see `analytics::LATE_AFTER_MINUTES`).
//! - **Page hours** (`tr:pv:{hour}` + the hour's visitor HyperLogLog) that ended at
//!   least [`PAGE_HOUR_GRACE_SECS`] ago are added as kind `page` rows plus one
//!   `visitors` row.
//! - **Days:** today's and yesterday's (Asia/Karachi) visitor and daily-active
//!   HyperLogLog counts go into `traffic_daily` (the larger value wins), and
//!   `page_views` is recomputed from the hourly page rows.
//!
//! Idempotent: each rolled-up minute or hour gets a Redis marker (`tr:done:api:…`,
//! `tr:done:pv:…`), set after the Postgres transaction commits, and marked buckets are
//! skipped. (A crash between the commit and the marker could count one bucket twice;
//! the other order could lose it.)

use std::collections::HashMap;
use std::time::Duration;

use anyhow::Context as _;
use domain::calendar::{karachi_date, karachi_midnight};
use redis::aio::ConnectionManager;
use time::OffsetDateTime;

use super::JobReport;
use crate::analytics::counters::{self, Cell};
use crate::analytics::{DONE_MARKER_TTL, Keys, hour_start, minute_label, parse_minute_label};
use crate::repo;
use crate::state::AppState;

/// API minutes are rolled up once they are at least this many minutes old.
pub const MIN_AGE_MINUTES: i64 = 5;
/// At most this many minutes per run (48 hours' worth).
pub const MAX_MINUTES_PER_RUN: usize = 2880;
/// Page hours are rolled up this long after they end.
pub const PAGE_HOUR_GRACE_SECS: i64 = 120;
/// How far back page hours are looked for (their keys live 48 hours).
pub const PAGE_HOURS_BACK: i64 = 47;

const REDIS_TIMEOUT: Duration = Duration::from_secs(10);

async fn query<T: redis::FromRedisValue>(
    redis: &ConnectionManager,
    pipe: &redis::Pipeline,
) -> anyhow::Result<T> {
    let mut conn = redis.clone();
    tokio::time::timeout(REDIS_TIMEOUT, pipe.query_async::<T>(&mut conn))
        .await
        .context("redis did not answer in time")?
        .context("redis error")
}

/// What one part of the rollup did.
#[derive(Debug, Clone, Copy, Default)]
struct Part {
    buckets: u32,
    rows: u32,
}

pub async fn run(state: &AppState, report: &mut JobReport) -> anyhow::Result<()> {
    let now = OffsetDateTime::now_utc();
    let api = roll_up_api(state, now).await?;
    let pages = roll_up_pages(state, now).await?;
    let days = roll_up_days(state, now).await?;
    report.processed = api.buckets + pages.buckets + days.buckets;
    report.succeeded = api.rows + pages.rows + days.rows;
    report.note = Some(format!(
        "api: {} minutes -> {} rows; pages: {} hours -> {} rows; days: {}",
        api.buckets, api.rows, pages.buckets, pages.rows, days.buckets
    ));
    Ok(())
}

async fn roll_up_api(state: &AppState, now: OffsetDateTime) -> anyhow::Result<Part> {
    let keys = state.analytics.keys();
    let redis = &state.redis;
    let mut pipe = redis::pipe();
    pipe.cmd("SMEMBERS").arg(keys.api_index());
    let (labels,): (Vec<String>,) = query(redis, &pipe).await?;

    let newest = now.unix_timestamp().div_euclid(60) - MIN_AGE_MINUTES;
    let mut garbage = Vec::new();
    let mut minutes = Vec::new();
    for label in labels {
        match parse_minute_label(&label) {
            Some(minute) if minute <= newest => minutes.push(minute),
            Some(_) => {}
            None => garbage.push(label),
        }
    }
    minutes.sort_unstable();
    minutes.truncate(MAX_MINUTES_PER_RUN);
    if minutes.is_empty() {
        forget(redis, keys, &garbage).await?;
        return Ok(Part::default());
    }

    let mut pipe = redis::pipe();
    for minute in &minutes {
        pipe.cmd("EXISTS").arg(keys.api_done(*minute));
    }
    let done: Vec<bool> = query(redis, &pipe).await?;
    let todo: Vec<i64> = minutes
        .iter()
        .zip(&done)
        .filter(|(_, done)| !**done)
        .map(|(minute, _)| *minute)
        .collect();

    let mut rows: HashMap<(i64, String, u8), Cell> = HashMap::new();
    if !todo.is_empty() {
        let mut pipe = redis::pipe();
        for minute in &todo {
            pipe.cmd("HGETALL").arg(keys.api_minute(*minute));
        }
        let hashes: Vec<HashMap<String, i64>> = query(redis, &pipe).await?;
        for (minute, hash) in todo.iter().zip(&hashes) {
            let hour = minute.div_euclid(60);
            for ((route, class), cell) in counters::decode_hash(hash) {
                rows.entry((hour, route, class)).or_default().add(&cell);
            }
        }
        let mut tx = state.db.begin().await?;
        for ((hour, route, class), cell) in &rows {
            repo::traffic::add_api(&mut tx, hour_start(*hour), route, *class, cell).await?;
        }
        tx.commit().await?;
    }

    // Mark the rolled-up minutes, then drop every handled label from the index.
    let mut pipe = redis::pipe();
    for minute in &todo {
        pipe.cmd("SET")
            .arg(keys.api_done(*minute))
            .arg(1)
            .arg("EX")
            .arg(DONE_MARKER_TTL.as_secs())
            .ignore();
    }
    let mut handled: Vec<String> = minutes.iter().map(|m| minute_label(*m)).collect();
    handled.extend(garbage);
    pipe.cmd("SREM")
        .arg(keys.api_index())
        .arg(&handled)
        .ignore();
    query::<()>(redis, &pipe).await?;

    Ok(Part {
        buckets: u32::try_from(todo.len()).unwrap_or(u32::MAX),
        rows: u32::try_from(rows.len()).unwrap_or(u32::MAX),
    })
}

async fn forget(
    redis: &ConnectionManager,
    keys: Keys<'_>,
    labels: &[String],
) -> anyhow::Result<()> {
    if labels.is_empty() {
        return Ok(());
    }
    let mut pipe = redis::pipe();
    pipe.cmd("SREM").arg(keys.api_index()).arg(labels).ignore();
    query::<()>(redis, &pipe).await
}

async fn roll_up_pages(state: &AppState, now: OffsetDateTime) -> anyhow::Result<Part> {
    let keys = state.analytics.keys();
    let redis = &state.redis;
    let now_hour = now.unix_timestamp().div_euclid(3600);
    // Hour H is finished once (H + 1) * 3600 + grace <= now.
    let last = (now.unix_timestamp() - PAGE_HOUR_GRACE_SECS).div_euclid(3600) - 1;
    let hours: Vec<i64> = (now_hour - PAGE_HOURS_BACK..=last).collect();
    if hours.is_empty() {
        return Ok(Part::default());
    }

    let mut pipe = redis::pipe();
    for hour in &hours {
        pipe.cmd("EXISTS").arg(keys.page_done(*hour));
    }
    let done: Vec<bool> = query(redis, &pipe).await?;
    let todo: Vec<i64> = hours
        .iter()
        .zip(&done)
        .filter(|(_, done)| !**done)
        .map(|(hour, _)| *hour)
        .collect();
    if todo.is_empty() {
        return Ok(Part::default());
    }

    let mut pipe = redis::pipe();
    for hour in &todo {
        pipe.cmd("HGETALL").arg(keys.page_hour(*hour));
    }
    let views: Vec<HashMap<String, i64>> = query(redis, &pipe).await?;
    let mut pipe = redis::pipe();
    for hour in &todo {
        pipe.cmd("PFCOUNT").arg(keys.visitors_hour(*hour));
    }
    let visitors: Vec<i64> = query(redis, &pipe).await?;

    let mut rows = 0_u32;
    let mut tx = state.db.begin().await?;
    for ((hour, views), visitors) in todo.iter().zip(&views).zip(&visitors) {
        let start = hour_start(*hour);
        for (path, count) in views {
            if *count > 0 && path.chars().count() <= 200 {
                repo::traffic::add_page(&mut tx, start, path, *count).await?;
                rows += 1;
            }
        }
        if *visitors > 0 {
            repo::traffic::set_hour_visitors(&mut tx, start, *visitors).await?;
            rows += 1;
        }
    }
    tx.commit().await?;

    let mut pipe = redis::pipe();
    for hour in &todo {
        pipe.cmd("SET")
            .arg(keys.page_done(*hour))
            .arg(1)
            .arg("EX")
            .arg(DONE_MARKER_TTL.as_secs())
            .ignore();
    }
    query::<()>(redis, &pipe).await?;

    Ok(Part {
        buckets: u32::try_from(todo.len()).unwrap_or(u32::MAX),
        rows,
    })
}

async fn roll_up_days(state: &AppState, now: OffsetDateTime) -> anyhow::Result<Part> {
    let keys = state.analytics.keys();
    let today = karachi_date(now);
    let days = [today.previous_day().unwrap_or(today), today];
    let mut pipe = redis::pipe();
    for day in days {
        pipe.cmd("PFCOUNT").arg(keys.visitors_day(day));
        pipe.cmd("PFCOUNT").arg(keys.dau_day(day));
    }
    let counts: Vec<i64> = query(&state.redis, &pipe).await?;
    let mut rows = 0_u32;
    for (day, pair) in days.iter().zip(counts.chunks(2)) {
        let [visitors, dau] = [pair.first(), pair.get(1)].map(|c| c.copied().unwrap_or(0));
        if visitors > 0 {
            repo::traffic::set_daily_max(&state.db, *day, "visitors", visitors).await?;
            rows += 1;
        }
        if dau > 0 {
            repo::traffic::set_daily_max(&state.db, *day, "dau", dau).await?;
            rows += 1;
        }
        let next = day.next_day().unwrap_or(*day);
        repo::traffic::refresh_daily_page_views(
            &state.db,
            *day,
            karachi_midnight(*day),
            karachi_midnight(next),
        )
        .await?;
        rows += 1;
    }
    Ok(Part {
        buckets: u32::try_from(days.len()).unwrap_or(u32::MAX),
        rows,
    })
}
