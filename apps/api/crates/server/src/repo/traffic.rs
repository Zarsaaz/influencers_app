//! `traffic_hourly` / `traffic_daily`: rolled-up traffic for the owner console (SPEC
//! §17). Written only by the `traffic_rollup` job; read by `GET /platform/traffic` and
//! the overview.
//!
//! Day buckets are Asia/Karachi days (UTC+5, no daylight saving), computed with a fixed
//! offset like `domain::calendar`.

use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};

use crate::analytics::counters::{Cell, LATENCY_BUCKETS};

fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn unsigned(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

/// Adds API counts into the row for (`hour`, `route`, `class`).
pub async fn add_api(
    conn: &mut PgConnection,
    hour: OffsetDateTime,
    route: &str,
    class: u8,
    cell: &Cell,
) -> Result<(), sqlx::Error> {
    let buckets: Vec<i64> = cell.buckets.iter().map(|b| signed(*b)).collect();
    sqlx::query!(
        r#"
        INSERT INTO traffic_hourly
            (hour, kind, key, status_class, count, latency_ms_sum, latency_buckets, rate_limited)
        VALUES ($1, 'api', $2, $3, $4, $5, $6, $7)
        ON CONFLICT (hour, kind, key, (COALESCE(status_class, 0))) DO UPDATE SET
            count = traffic_hourly.count + EXCLUDED.count,
            latency_ms_sum = traffic_hourly.latency_ms_sum + EXCLUDED.latency_ms_sum,
            latency_buckets = ARRAY(
                SELECT COALESCE(old, 0) + COALESCE(new, 0)
                FROM unnest(traffic_hourly.latency_buckets, EXCLUDED.latency_buckets)
                    WITH ORDINALITY AS t(old, new, position)
                ORDER BY position
            ),
            rate_limited = traffic_hourly.rate_limited + EXCLUDED.rate_limited
        "#,
        hour,
        route,
        i16::from(class),
        signed(cell.count),
        signed(cell.latency_ms_sum),
        &buckets,
        signed(cell.rate_limited),
    )
    .execute(conn)
    .await
    .map(drop)
}

/// Adds `views` page views of `path` in `hour`.
pub async fn add_page(
    conn: &mut PgConnection,
    hour: OffsetDateTime,
    path: &str,
    views: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO traffic_hourly (hour, kind, key, count)
        VALUES ($1, 'page', $2, $3)
        ON CONFLICT (hour, kind, key, (COALESCE(status_class, 0))) DO UPDATE SET
            count = traffic_hourly.count + EXCLUDED.count
        "#,
        hour,
        path,
        views,
    )
    .execute(conn)
    .await
    .map(drop)
}

/// Sets the unique visitors of `hour` (a HyperLogLog count only grows, so the larger
/// value wins and reruns are harmless).
pub async fn set_hour_visitors(
    conn: &mut PgConnection,
    hour: OffsetDateTime,
    visitors: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO traffic_hourly (hour, kind, key, count)
        VALUES ($1, 'visitors', '', $2)
        ON CONFLICT (hour, kind, key, (COALESCE(status_class, 0))) DO UPDATE SET
            count = GREATEST(traffic_hourly.count, EXCLUDED.count)
        "#,
        hour,
        visitors,
    )
    .execute(conn)
    .await
    .map(drop)
}

/// Sets a daily count (`visitors` or `dau`); the larger value wins.
pub async fn set_daily_max<'e>(
    db: impl PgExecutor<'e>,
    day: Date,
    kind: &str,
    count: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO traffic_daily (day, kind, count) VALUES ($1, $2, $3)
        ON CONFLICT (day, kind) DO UPDATE SET count = GREATEST(traffic_daily.count, EXCLUDED.count)
        "#,
        day,
        kind,
        count,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Recomputes `page_views` of `day` from the hourly page rows in [`from`, `to`).
pub async fn refresh_daily_page_views<'e>(
    db: impl PgExecutor<'e>,
    day: Date,
    from: OffsetDateTime,
    to: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO traffic_daily (day, kind, count)
        SELECT $1, 'page_views', COALESCE(sum(count), 0)::bigint
        FROM traffic_hourly
        WHERE kind = 'page' AND hour >= $2 AND hour < $3
        ON CONFLICT (day, kind) DO UPDATE SET count = EXCLUDED.count
        "#,
        day,
        from,
        to,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Summed API counts of one bucket (or route) and status class.
#[derive(Debug, Clone)]
pub struct ApiSum {
    /// Bucket start (series) or route template (endpoints).
    pub bucket: Option<OffsetDateTime>,
    pub key: Option<String>,
    pub status_class: i16,
    pub count: i64,
    pub latency_ms_sum: i64,
    pub rate_limited: i64,
    pub b0: i64,
    pub b1: i64,
    pub b2: i64,
    pub b3: i64,
    pub b4: i64,
    pub b5: i64,
    pub b6: i64,
}

impl ApiSum {
    pub fn class(&self) -> u8 {
        u8::try_from(self.status_class).unwrap_or(5)
    }

    pub fn cell(&self) -> Cell {
        let buckets: [i64; LATENCY_BUCKETS] = [
            self.b0, self.b1, self.b2, self.b3, self.b4, self.b5, self.b6,
        ];
        Cell {
            count: unsigned(self.count),
            latency_ms_sum: unsigned(self.latency_ms_sum),
            buckets: buckets.map(unsigned),
            rate_limited: unsigned(self.rate_limited),
        }
    }
}

/// API counts in [`from`, `to`) per bucket (hours, or Asia/Karachi days when `by_day`)
/// and status class.
pub async fn api_by_bucket<'e>(
    db: impl PgExecutor<'e>,
    from: OffsetDateTime,
    to: OffsetDateTime,
    by_day: bool,
) -> Result<Vec<ApiSum>, sqlx::Error> {
    sqlx::query_as!(
        ApiSum,
        r#"
        SELECT CASE WHEN $3 THEN (date_trunc('day', (hour AT TIME ZONE 'UTC') + interval '5 hours')
                          - interval '5 hours') AT TIME ZONE 'UTC'
                    ELSE hour END AS "bucket?",
               NULL::text AS "key?",
               status_class AS "status_class!",
               sum(count)::bigint AS "count!",
               sum(latency_ms_sum)::bigint AS "latency_ms_sum!",
               sum(rate_limited)::bigint AS "rate_limited!",
               COALESCE(sum(latency_buckets[1]), 0)::bigint AS "b0!",
               COALESCE(sum(latency_buckets[2]), 0)::bigint AS "b1!",
               COALESCE(sum(latency_buckets[3]), 0)::bigint AS "b2!",
               COALESCE(sum(latency_buckets[4]), 0)::bigint AS "b3!",
               COALESCE(sum(latency_buckets[5]), 0)::bigint AS "b4!",
               COALESCE(sum(latency_buckets[6]), 0)::bigint AS "b5!",
               COALESCE(sum(latency_buckets[7]), 0)::bigint AS "b6!"
        FROM traffic_hourly
        WHERE kind = 'api' AND hour >= $1 AND hour < $2
        GROUP BY 1, 3
        "#,
        from,
        to,
        by_day,
    )
    .fetch_all(db)
    .await
}

/// API counts in [`from`, `to`) per route template and status class.
pub async fn api_by_route<'e>(
    db: impl PgExecutor<'e>,
    from: OffsetDateTime,
    to: OffsetDateTime,
) -> Result<Vec<ApiSum>, sqlx::Error> {
    sqlx::query_as!(
        ApiSum,
        r#"
        SELECT NULL::timestamptz AS "bucket?",
               key AS "key?",
               status_class AS "status_class!",
               sum(count)::bigint AS "count!",
               sum(latency_ms_sum)::bigint AS "latency_ms_sum!",
               sum(rate_limited)::bigint AS "rate_limited!",
               COALESCE(sum(latency_buckets[1]), 0)::bigint AS "b0!",
               COALESCE(sum(latency_buckets[2]), 0)::bigint AS "b1!",
               COALESCE(sum(latency_buckets[3]), 0)::bigint AS "b2!",
               COALESCE(sum(latency_buckets[4]), 0)::bigint AS "b3!",
               COALESCE(sum(latency_buckets[5]), 0)::bigint AS "b4!",
               COALESCE(sum(latency_buckets[6]), 0)::bigint AS "b5!",
               COALESCE(sum(latency_buckets[7]), 0)::bigint AS "b6!"
        FROM traffic_hourly
        WHERE kind = 'api' AND hour >= $1 AND hour < $2
        GROUP BY key, status_class
        "#,
        from,
        to,
    )
    .fetch_all(db)
    .await
}

/// Page views (`kind = 'page'`) or hourly unique visitors (`kind = 'visitors'`) in
/// [`from`, `to`) per bucket (hours, or Asia/Karachi days when `by_day`).
pub async fn counts_by_bucket<'e>(
    db: impl PgExecutor<'e>,
    kind: &str,
    from: OffsetDateTime,
    to: OffsetDateTime,
    by_day: bool,
) -> Result<Vec<(OffsetDateTime, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT CASE WHEN $4 THEN (date_trunc('day', (hour AT TIME ZONE 'UTC') + interval '5 hours')
                          - interval '5 hours') AT TIME ZONE 'UTC'
                    ELSE hour END AS "bucket!",
               sum(count)::bigint AS "count!"
        FROM traffic_hourly
        WHERE kind = $1 AND hour >= $2 AND hour < $3
        GROUP BY 1
        "#,
        kind,
        from,
        to,
        by_day,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.bucket, row.count))
        .collect())
}

/// The most viewed pages in [`from`, `to`).
pub async fn top_pages<'e>(
    db: impl PgExecutor<'e>,
    from: OffsetDateTime,
    to: OffsetDateTime,
    limit: i64,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT key, sum(count)::bigint AS "views!"
        FROM traffic_hourly
        WHERE kind = 'page' AND hour >= $1 AND hour < $2
        GROUP BY key
        ORDER BY 2 DESC, key
        LIMIT $3
        "#,
        from,
        to,
        limit,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|row| (row.key, row.views)).collect())
}

/// Daily counts of `kind` for days in [`from`, `to`].
pub async fn daily<'e>(
    db: impl PgExecutor<'e>,
    kind: &str,
    from: Date,
    to: Date,
) -> Result<Vec<(Date, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT day, count FROM traffic_daily WHERE kind = $1 AND day BETWEEN $2 AND $3",
        kind,
        from,
        to,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|row| (row.day, row.count)).collect())
}

/// Deletes hourly rows older than `months` calendar months; returns how many.
pub async fn delete_hourly_older_than_months<'e>(
    db: impl PgExecutor<'e>,
    months: i32,
) -> Result<u64, sqlx::Error> {
    sqlx::query!(
        "DELETE FROM traffic_hourly WHERE hour < now() - make_interval(months => $1)",
        months
    )
    .execute(db)
    .await
    .map(|done| done.rows_affected())
}
