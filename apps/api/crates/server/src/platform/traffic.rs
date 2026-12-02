//! Traffic numbers for the owner console: rolled-up rows from Postgres plus the Redis
//! counters that the `traffic_rollup` job has not moved yet (minutes and hours without
//! a `tr:done:…` marker), so the current hour is always included. When Redis can't be
//! read, only rolled-up data is shown (`live: false`).

use std::collections::HashMap;
use std::time::Duration;

use anyhow::Context as _;
use domain::calendar::{karachi_date, karachi_midnight};
use time::{Date, OffsetDateTime};

use crate::analytics::counters::{self, Cell, LATENCY_BUCKETS, p95_ms};
use crate::analytics::{hour_start, parse_minute_label};
use crate::error::AppError;
use crate::platform::view::{
    PlatformActiveUsers, PlatformApiHealth, PlatformApiPoint, PlatformApiTotals, PlatformDayCount,
    PlatformEndpointStats, PlatformPageViews, PlatformTraffic, PlatformTrafficPoint, rate,
};
use crate::repo;
use crate::state::AppState;

const REDIS_TIMEOUT: Duration = Duration::from_secs(2);
/// Page hour keys live 48 hours; older hours are only in Postgres.
const LIVE_PAGE_HOURS: i64 = 47;
const TOP: usize = 20;

/// `range` of `GET /platform/traffic`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrafficRange {
    Day,
    Week,
    Month,
}

impl TrafficRange {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "24h" => Some(Self::Day),
            "7d" => Some(Self::Week),
            "30d" => Some(Self::Month),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Day => "24h",
            Self::Week => "7d",
            Self::Month => "30d",
        }
    }

    /// Hourly buckets in the range.
    const fn hours(self) -> i64 {
        match self {
            Self::Day => 24,
            Self::Week => 7 * 24,
            Self::Month => 30 * 24,
        }
    }

    /// Daily buckets in the range (24h spans today and yesterday).
    const fn days(self) -> i64 {
        match self {
            Self::Day => 2,
            Self::Week => 7,
            Self::Month => 30,
        }
    }

    /// The default granularity.
    pub const fn default_granularity(self) -> Granularity {
        match self {
            Self::Day | Self::Week => Granularity::Hour,
            Self::Month => Granularity::Day,
        }
    }
}

/// `granularity` of `GET /platform/traffic`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Granularity {
    Hour,
    /// Asia/Karachi days.
    Day,
}

impl Granularity {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "hour" => Some(Self::Hour),
            "day" => Some(Self::Day),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "hour",
            Self::Day => "day",
        }
    }
}

async fn query<T: redis::FromRedisValue>(
    state: &AppState,
    pipe: &redis::Pipeline,
) -> anyhow::Result<T> {
    let mut conn = state.redis.clone();
    tokio::time::timeout(REDIS_TIMEOUT, pipe.query_async::<T>(&mut conn))
        .await
        .context("redis did not answer in time")?
        .context("redis error")
}

/// API minutes in [`from_minute`, `to_minute`) that are flushed but not rolled up.
pub async fn pending_api(
    state: &AppState,
    from_minute: i64,
    to_minute: i64,
) -> anyhow::Result<Vec<(i64, HashMap<(String, u8), Cell>)>> {
    let keys = state.analytics.keys();
    let mut pipe = redis::pipe();
    pipe.cmd("SMEMBERS").arg(keys.api_index());
    let (labels,): (Vec<String>,) = query(state, &pipe).await?;
    let mut minutes: Vec<i64> = labels
        .iter()
        .filter_map(|label| parse_minute_label(label))
        .filter(|minute| (from_minute..to_minute).contains(minute))
        .collect();
    minutes.sort_unstable();
    if minutes.is_empty() {
        return Ok(Vec::new());
    }
    let mut pipe = redis::pipe();
    for minute in &minutes {
        pipe.cmd("EXISTS").arg(keys.api_done(*minute));
    }
    let done: Vec<bool> = query(state, &pipe).await?;
    let todo: Vec<i64> = minutes
        .into_iter()
        .zip(done)
        .filter(|(_, done)| !done)
        .map(|(minute, _)| minute)
        .collect();
    if todo.is_empty() {
        return Ok(Vec::new());
    }
    let mut pipe = redis::pipe();
    for minute in &todo {
        pipe.cmd("HGETALL").arg(keys.api_minute(*minute));
    }
    let hashes: Vec<HashMap<String, i64>> = query(state, &pipe).await?;
    Ok(todo
        .into_iter()
        .zip(hashes.iter().map(counters::decode_hash))
        .collect())
}

/// Every API minute of the last `minutes` minutes, straight from the minute hashes
/// (rolled up or not), summed per `(route, class)`.
pub async fn recent_api(
    state: &AppState,
    minutes: i64,
) -> anyhow::Result<HashMap<(String, u8), Cell>> {
    let keys = state.analytics.keys();
    let now_minute = OffsetDateTime::now_utc().unix_timestamp().div_euclid(60);
    let mut pipe = redis::pipe();
    for minute in (now_minute - minutes + 1)..=now_minute {
        pipe.cmd("HGETALL").arg(keys.api_minute(minute));
    }
    let hashes: Vec<HashMap<String, i64>> = query(state, &pipe).await?;
    let mut cells: HashMap<(String, u8), Cell> = HashMap::new();
    for hash in &hashes {
        for (key, cell) in counters::decode_hash(hash) {
            cells.entry(key).or_default().add(&cell);
        }
    }
    Ok(cells)
}

/// Page hours in [`from_hour`, `to_hour`] (at most the last 48 hours) that are not
/// rolled up: `(hour, views per path, unique visitors)`.
pub async fn pending_pages(
    state: &AppState,
    from_hour: i64,
    to_hour: i64,
) -> anyhow::Result<Vec<(i64, HashMap<String, i64>, i64)>> {
    let keys = state.analytics.keys();
    let now_hour = OffsetDateTime::now_utc().unix_timestamp().div_euclid(3600);
    let hours: Vec<i64> =
        (from_hour.max(now_hour - LIVE_PAGE_HOURS)..=to_hour.min(now_hour)).collect();
    if hours.is_empty() {
        return Ok(Vec::new());
    }
    let mut pipe = redis::pipe();
    for hour in &hours {
        pipe.cmd("EXISTS").arg(keys.page_done(*hour));
    }
    let done: Vec<bool> = query(state, &pipe).await?;
    let todo: Vec<i64> = hours
        .into_iter()
        .zip(done)
        .filter(|(_, done)| !done)
        .map(|(hour, _)| hour)
        .collect();
    if todo.is_empty() {
        return Ok(Vec::new());
    }
    let mut pipe = redis::pipe();
    for hour in &todo {
        pipe.cmd("HGETALL").arg(keys.page_hour(*hour));
    }
    let views: Vec<HashMap<String, i64>> = query(state, &pipe).await?;
    let mut pipe = redis::pipe();
    for hour in &todo {
        pipe.cmd("PFCOUNT").arg(keys.visitors_hour(*hour));
    }
    let visitors: Vec<i64> = query(state, &pipe).await?;
    Ok(todo
        .into_iter()
        .zip(views)
        .zip(visitors)
        .map(|((hour, views), visitors)| (hour, views, visitors))
        .collect())
}

/// Live HyperLogLog counts of `days` (visitors when `dau` is false).
async fn live_day_counts(state: &AppState, days: &[Date], dau: bool) -> anyhow::Result<Vec<i64>> {
    let keys = state.analytics.keys();
    let mut pipe = redis::pipe();
    for day in days {
        let key = if dau {
            keys.dau_day(*day)
        } else {
            keys.visitors_day(*day)
        };
        pipe.cmd("PFCOUNT").arg(key);
    }
    query(state, &pipe).await
}

/// Daily counts of `kind` for `days` (oldest first): rolled up, raised to the live
/// HyperLogLog count for today and yesterday.
async fn day_series(
    state: &AppState,
    kind: &str,
    days: &[Date],
) -> Result<(HashMap<Date, i64>, bool), AppError> {
    let (Some(first), Some(last)) = (days.first(), days.last()) else {
        return Ok((HashMap::new(), true));
    };
    let mut counts: HashMap<Date, i64> = repo::traffic::daily(&state.db, kind, *first, *last)
        .await?
        .into_iter()
        .collect();
    let today = karachi_date(OffsetDateTime::now_utc());
    let recent: Vec<Date> = days
        .iter()
        .copied()
        .filter(|day| *day >= today.previous_day().unwrap_or(today))
        .collect();
    let mut live = true;
    match live_day_counts(state, &recent, kind == "dau").await {
        Ok(values) => {
            for (day, value) in recent.iter().zip(values) {
                let slot = counts.entry(*day).or_insert(0);
                *slot = (*slot).max(value);
            }
        }
        Err(error) => {
            tracing::warn!(
                error = format!("{error:#}"),
                "live traffic counts unavailable"
            );
            live = false;
        }
    }
    Ok((counts, live))
}

/// Daily active users today and over the last 7 days.
pub async fn active_users(state: &AppState) -> Result<PlatformActiveUsers, AppError> {
    let today = karachi_date(OffsetDateTime::now_utc());
    let days: Vec<Date> = (0..7)
        .rev()
        .filter_map(|back| today.checked_sub(time::Duration::days(back)))
        .collect();
    let (counts, _) = day_series(state, "dau", &days).await?;
    let series: Vec<PlatformDayCount> = days
        .iter()
        .map(|day| PlatformDayCount {
            day: day.to_string(),
            count: counts.get(day).copied().unwrap_or(0),
        })
        .collect();
    Ok(PlatformActiveUsers {
        today: counts.get(&today).copied().unwrap_or(0),
        series,
    })
}

/// API health over the last hour.
pub async fn api_health(state: &AppState) -> PlatformApiHealth {
    const WINDOW: i64 = 60;
    let (cells, live) = match recent_api(state, WINDOW).await {
        Ok(cells) => (cells, true),
        Err(error) => {
            tracing::warn!(
                error = format!("{error:#}"),
                "live API counters unavailable"
            );
            (HashMap::new(), false)
        }
    };
    let totals = Totals::from_cells(cells.iter().map(|((_, class), cell)| (*class, cell)));
    PlatformApiHealth {
        window_minutes: WINDOW,
        requests: totals.requests,
        client_errors: totals.client_errors,
        server_errors: totals.server_errors,
        rate_limited: totals.rate_limited,
        error_rate_5xx: rate(totals.server_errors, totals.requests),
        p95_ms: p95_ms(&totals.buckets),
        live,
    }
}

/// Requests, errors and the merged latency histogram of some cells.
#[derive(Debug, Default, Clone, Copy)]
struct Totals {
    requests: i64,
    client_errors: i64,
    server_errors: i64,
    rate_limited: i64,
    latency_ms_sum: i64,
    buckets: [u64; LATENCY_BUCKETS],
}

fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

impl Totals {
    fn add(&mut self, class: u8, cell: &Cell) {
        let count = signed(cell.count);
        self.requests += count;
        match class {
            4 => self.client_errors += count,
            5 => self.server_errors += count,
            _ => {}
        }
        self.rate_limited += signed(cell.rate_limited);
        self.latency_ms_sum += signed(cell.latency_ms_sum);
        for (mine, theirs) in self.buckets.iter_mut().zip(cell.buckets) {
            *mine += theirs;
        }
    }

    fn from_cells<'a>(cells: impl Iterator<Item = (u8, &'a Cell)>) -> Self {
        let mut totals = Self::default();
        for (class, cell) in cells {
            totals.add(class, cell);
        }
        totals
    }
}

/// `GET /platform/traffic`.
#[expect(clippy::too_many_lines, reason = "one pass over each data source")]
pub async fn traffic(
    state: &AppState,
    range: TrafficRange,
    granularity: Granularity,
) -> Result<PlatformTraffic, AppError> {
    let now = OffsetDateTime::now_utc();
    let by_day = granularity == Granularity::Day;
    let today = karachi_date(now);
    let now_hour = now.unix_timestamp().div_euclid(3600);
    let (buckets, days): (Vec<OffsetDateTime>, Vec<Date>) = if by_day {
        let days: Vec<Date> = (0..range.days())
            .rev()
            .filter_map(|back| today.checked_sub(time::Duration::days(back)))
            .collect();
        (days.iter().map(|d| karachi_midnight(*d)).collect(), days)
    } else {
        let first = now_hour - (range.hours() - 1);
        ((first..=now_hour).map(hour_start).collect(), Vec::new())
    };
    let from = buckets.first().copied().unwrap_or(now);
    let to = if by_day {
        karachi_midnight(today.next_day().unwrap_or(today))
    } else {
        hour_start(now_hour + 1)
    };
    // Bucket start (unix seconds) of an instant.
    let bucket_of = |at: OffsetDateTime| -> i64 {
        if by_day {
            karachi_midnight(karachi_date(at)).unix_timestamp()
        } else {
            at.unix_timestamp().div_euclid(3600) * 3600
        }
    };

    // API requests: rollups, then live minutes.
    let mut api_series: HashMap<(i64, u8), Cell> = HashMap::new();
    for row in repo::traffic::api_by_bucket(&state.db, from, to, by_day).await? {
        if let Some(bucket) = row.bucket {
            api_series
                .entry((bucket.unix_timestamp(), row.class()))
                .or_default()
                .add(&row.cell());
        }
    }
    let mut api_routes: HashMap<(String, u8), Cell> = HashMap::new();
    for row in repo::traffic::api_by_route(&state.db, from, to).await? {
        if let Some(route) = &row.key {
            api_routes
                .entry((route.clone(), row.class()))
                .or_default()
                .add(&row.cell());
        }
    }
    let mut live = true;
    let minutes = pending_api(
        state,
        from.unix_timestamp().div_euclid(60),
        to.unix_timestamp().div_euclid(60),
    )
    .await;
    match minutes {
        Ok(minutes) => {
            for (minute, cells) in minutes {
                let bucket =
                    bucket_of(OffsetDateTime::from_unix_timestamp(minute * 60).unwrap_or(now));
                for ((route, class), cell) in cells {
                    api_series.entry((bucket, class)).or_default().add(&cell);
                    api_routes.entry((route, class)).or_default().add(&cell);
                }
            }
        }
        Err(error) => {
            tracing::warn!(
                error = format!("{error:#}"),
                "live API counters unavailable"
            );
            live = false;
        }
    }

    // Page views and visitors: rollups, then live hours.
    let kind_by_bucket = |rows: Vec<(OffsetDateTime, i64)>| -> HashMap<i64, i64> {
        rows.into_iter()
            .map(|(bucket, count)| (bucket.unix_timestamp(), count))
            .collect()
    };
    let mut views =
        kind_by_bucket(repo::traffic::counts_by_bucket(&state.db, "page", from, to, by_day).await?);
    let mut pages: HashMap<String, i64> = repo::traffic::top_pages(&state.db, from, to, 200)
        .await?
        .into_iter()
        .collect();
    let mut visitors: HashMap<i64, i64> = if by_day {
        let (counts, day_live) = day_series(state, "visitors", &days).await?;
        live &= day_live;
        counts
            .into_iter()
            .map(|(day, count)| (karachi_midnight(day).unix_timestamp(), count))
            .collect()
    } else {
        kind_by_bucket(
            repo::traffic::counts_by_bucket(&state.db, "visitors", from, to, false).await?,
        )
    };
    match pending_pages(state, from.unix_timestamp().div_euclid(3600), now_hour).await {
        Ok(hours) => {
            for (hour, by_path, hour_visitors) in hours {
                let bucket = bucket_of(hour_start(hour));
                for (path, count) in by_path {
                    *views.entry(bucket).or_default() += count;
                    *pages.entry(path).or_default() += count;
                }
                if !by_day {
                    let slot = visitors.entry(bucket).or_default();
                    *slot = (*slot).max(hour_visitors);
                }
            }
        }
        Err(error) => {
            tracing::warn!(error = format!("{error:#}"), "live page views unavailable");
            live = false;
        }
    }

    let page_views: Vec<PlatformTrafficPoint> = buckets
        .iter()
        .map(|at| PlatformTrafficPoint {
            at: *at,
            count: views.get(&at.unix_timestamp()).copied().unwrap_or(0),
        })
        .collect();
    let visitor_points: Vec<PlatformTrafficPoint> = buckets
        .iter()
        .map(|at| PlatformTrafficPoint {
            at: *at,
            count: visitors.get(&at.unix_timestamp()).copied().unwrap_or(0),
        })
        .collect();
    let mut top_pages: Vec<PlatformPageViews> = pages
        .into_iter()
        .filter(|(_, views)| *views > 0)
        .map(|(path, views)| PlatformPageViews { path, views })
        .collect();
    top_pages.sort_by(|a, b| b.views.cmp(&a.views).then_with(|| a.path.cmp(&b.path)));
    top_pages.truncate(TOP);

    let api: Vec<PlatformApiPoint> = buckets
        .iter()
        .map(|at| {
            let totals = Totals::from_cells((2..=5).filter_map(|class| {
                api_series
                    .get(&(at.unix_timestamp(), class))
                    .map(|cell| (class, cell))
            }));
            PlatformApiPoint {
                at: *at,
                requests: totals.requests,
                client_errors: totals.client_errors,
                server_errors: totals.server_errors,
                rate_limited: totals.rate_limited,
                p95_ms: p95_ms(&totals.buckets),
            }
        })
        .collect();
    let all = Totals::from_cells(api_routes.iter().map(|((_, class), cell)| (*class, cell)));
    let mut per_route: HashMap<&str, Totals> = HashMap::new();
    for ((route, class), cell) in &api_routes {
        per_route.entry(route).or_default().add(*class, cell);
    }
    let mut top_endpoints: Vec<PlatformEndpointStats> = per_route
        .into_iter()
        .map(|(route, totals)| PlatformEndpointStats {
            route: route.to_owned(),
            requests: totals.requests,
            client_errors: totals.client_errors,
            server_errors: totals.server_errors,
            rate_limited: totals.rate_limited,
            error_rate: rate(totals.client_errors + totals.server_errors, totals.requests),
            p95_ms: p95_ms(&totals.buckets),
            avg_ms: (totals.requests > 0).then(|| totals.latency_ms_sum / totals.requests),
        })
        .collect();
    top_endpoints.sort_by(|a, b| {
        b.requests
            .cmp(&a.requests)
            .then_with(|| a.route.cmp(&b.route))
    });
    top_endpoints.truncate(TOP);

    Ok(PlatformTraffic {
        range: range.as_str().to_owned(),
        granularity: granularity.as_str().to_owned(),
        from,
        to,
        page_views_total: page_views.iter().map(|p| p.count).sum(),
        page_views,
        visitors: visitor_points,
        top_pages,
        api,
        api_totals: PlatformApiTotals {
            requests: all.requests,
            client_errors: all.client_errors,
            server_errors: all.server_errors,
            rate_limited: all.rate_limited,
            error_rate_4xx: rate(all.client_errors, all.requests),
            error_rate_5xx: rate(all.server_errors, all.requests),
            p95_ms: p95_ms(&all.buckets),
        },
        top_endpoints,
        live,
        generated_at: now,
    })
}
