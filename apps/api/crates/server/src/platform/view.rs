//! Response bodies of the owner console API (`/api/v1/platform/*`). Money is paisa
//! (`i64`); rates are fractions between 0 and 1 (rounded to 4 decimals), `null` when
//! there is nothing to divide by. Days are Asia/Karachi dates (`YYYY-MM-DD`); instants
//! are RFC 3339 UTC.

use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::moderation::view::DealStatusCounts;

/// `a / b` rounded to 4 decimals, or `None` when `b` is 0.
pub fn rate(a: i64, b: i64) -> Option<f64> {
    if b <= 0 {
        return None;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "counts stay far below 2^52; this is a display ratio"
    )]
    let ratio = a as f64 / b as f64;
    Some((ratio * 10_000.0).round() / 10_000.0)
}

// ---------------------------------------------------------------- session

/// The owner is signed in.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformSignedIn {
    pub signed_in: bool,
    /// The session ends at the latest at this time (12 hours after sign-in); it also
    /// ends after 30 minutes without requests.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub expires_at: OffsetDateTime,
    /// Idle timeout in seconds (1800).
    #[schema(example = 1800)]
    pub idle_timeout_secs: u64,
}

// ---------------------------------------------------------------- shared

/// A count on one Asia/Karachi day.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformDayCount {
    #[schema(example = "2026-12-02")]
    pub day: String,
    pub count: i64,
}

/// A count in one series bucket (an hour, or an Asia/Karachi day starting at `at`).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformTrafficPoint {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    pub count: i64,
}

/// Revenue and paid orders of one product or payment method.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformRevenueSlice {
    /// Product (`spark_5`, `spark_15`, `brand_pass`, `creator_pass`) or method
    /// (`jazzcash`, `easypaisa`, `card`).
    #[schema(example = "spark_5")]
    pub key: String,
    pub revenue_paisa: i64,
    pub orders: i64,
}

// ---------------------------------------------------------------- overview

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformUserTotals {
    /// Live accounts (anonymized ones excluded).
    pub total: i64,
    pub creators: i64,
    pub brands: i64,
    pub admins: i64,
    /// Sign-ups since Asia/Karachi midnight.
    pub new_today: i64,
    pub new_7d: i64,
    pub new_30d: i64,
    pub verified_brands: i64,
    pub suspended: i64,
    /// Anonymized (deleted) accounts.
    pub deleted: i64,
    /// Sign-ups (all roles) per day over the last 7 days, oldest first (zero-filled).
    pub series: Vec<PlatformDayCount>,
}

/// Signed-in users seen per day (HyperLogLog estimate).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformActiveUsers {
    pub today: i64,
    /// The last 7 days, oldest first (zero-filled).
    pub series: Vec<PlatformDayCount>,
}

/// Revenue from paid orders.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformRevenueTotals {
    pub today_paisa: i64,
    pub last_7d_paisa: i64,
    pub last_30d_paisa: i64,
    pub all_time_paisa: i64,
    /// Paid orders, all time.
    pub paid_orders: i64,
    /// Revenue per day over the last 7 days, oldest first (zero-filled).
    pub series: Vec<PlatformDayRevenue>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformOfferTotals {
    pub sent_today: i64,
    pub sent_7d: i64,
    pub sent_30d: i64,
    /// Offers of the last 30 days that were accepted.
    pub accepted_30d: i64,
    /// Offers of the last 30 days that are no longer open.
    pub decided_30d: i64,
    /// `accepted_30d / decided_30d`.
    #[schema(required = true)]
    pub accept_rate_30d: Option<f64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformDealTotals {
    pub total: i64,
    pub by_status: DealStatusCounts,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformSparksFlow {
    /// Purchased, granted with passes or added by admins in the last 30 days.
    pub issued_30d: i64,
    /// Held by offers minus refunds in the last 30 days.
    pub spent_30d: i64,
}

/// API health over the last hour (flushed minutes; the current minute is not in yet).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformApiHealth {
    #[schema(example = 60)]
    pub window_minutes: i64,
    pub requests: i64,
    pub client_errors: i64,
    pub server_errors: i64,
    pub rate_limited: i64,
    #[schema(required = true)]
    pub error_rate_5xx: Option<f64>,
    /// Upper bound of the latency bucket holding the 95th percentile (50, 100, 250,
    /// 500, 1000, 2500; 2501 = slower than 2.5 s).
    #[schema(required = true)]
    pub p95_ms: Option<u32>,
    /// `false` when Redis could not be read (the numbers are then zero).
    pub live: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformOverview {
    pub users: PlatformUserTotals,
    pub active_users: PlatformActiveUsers,
    pub revenue: PlatformRevenueTotals,
    pub offers: PlatformOfferTotals,
    pub deals: PlatformDealTotals,
    pub sparks: PlatformSparksFlow,
    pub api_health: PlatformApiHealth,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub generated_at: OffsetDateTime,
}

// ---------------------------------------------------------------- money

/// Revenue on one Asia/Karachi day.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformDayRevenue {
    #[schema(example = "2026-12-02")]
    pub day: String,
    pub revenue_paisa: i64,
    pub orders: i64,
}

/// Orders created in the range, by outcome.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformOrderOutcomes {
    pub paid: i64,
    pub failed: i64,
    pub pending: i64,
    pub cancelled: i64,
    /// `failed / (paid + failed)`.
    #[schema(required = true)]
    pub failed_rate: Option<f64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPaidOrder {
    pub id: Uuid,
    pub buyer_id: Uuid,
    /// Brand name, Instagram username or email.
    #[schema(required = true)]
    pub buyer: Option<String>,
    pub buyer_role: String,
    pub product: String,
    pub amount_paisa: i64,
    pub method: String,
    /// `mock` or the real gateway.
    pub provider: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub paid_at: OffsetDateTime,
}

/// Accounts with an active pass right now.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformActivePasses {
    pub brand_pass: i64,
    pub creator_pass: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformMoney {
    #[schema(example = "30d")]
    pub range: String,
    /// First day of the range.
    pub from: String,
    /// Last day of the range (today).
    pub to: String,
    /// Every day of the range, oldest first (zero-filled).
    pub daily: Vec<PlatformDayRevenue>,
    pub revenue_paisa: i64,
    pub paid_orders: i64,
    pub by_product: Vec<PlatformRevenueSlice>,
    pub by_method: Vec<PlatformRevenueSlice>,
    pub orders: PlatformOrderOutcomes,
    /// The 20 latest paid orders (any time).
    pub latest_paid: Vec<PlatformPaidOrder>,
    pub active_passes: PlatformActivePasses,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub generated_at: OffsetDateTime,
}

// ---------------------------------------------------------------- users

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformDaySignups {
    #[schema(example = "2026-12-02")]
    pub day: String,
    pub creators: i64,
    pub brands: i64,
    pub admins: i64,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformSignupTotals {
    /// Sign-ups in the range, per role.
    pub creators: i64,
    pub brands: i64,
    pub admins: i64,
    pub total: i64,
    /// Live accounts now (all time).
    pub live_accounts: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformSignup {
    pub id: Uuid,
    pub role: String,
    /// Brand name, Instagram username, creator name or email.
    #[schema(required = true)]
    pub display: Option<String>,
    #[schema(required = true)]
    pub username: Option<String>,
    pub status: String,
    pub email_verified: bool,
    pub deleted: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformUsers {
    #[schema(example = "30d")]
    pub range: String,
    pub from: String,
    pub to: String,
    /// Every day of the range, oldest first (zero-filled).
    pub daily: Vec<PlatformDaySignups>,
    pub totals: PlatformSignupTotals,
    /// The 20 latest sign-ups.
    pub latest: Vec<PlatformSignup>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub generated_at: OffsetDateTime,
}

// ---------------------------------------------------------------- traffic

/// API requests in one series bucket.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformApiPoint {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    pub requests: i64,
    pub client_errors: i64,
    pub server_errors: i64,
    pub rate_limited: i64,
    #[schema(required = true)]
    pub p95_ms: Option<u32>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformApiTotals {
    pub requests: i64,
    pub client_errors: i64,
    pub server_errors: i64,
    pub rate_limited: i64,
    #[schema(required = true)]
    pub error_rate_4xx: Option<f64>,
    #[schema(required = true)]
    pub error_rate_5xx: Option<f64>,
    #[schema(required = true)]
    pub p95_ms: Option<u32>,
}

/// One route template's traffic.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformEndpointStats {
    /// Route template, e.g. `/api/v1/deals/{id}` (`unmatched` for unknown paths).
    pub route: String,
    pub requests: i64,
    pub client_errors: i64,
    pub server_errors: i64,
    pub rate_limited: i64,
    /// `(4xx + 5xx) / requests`.
    #[schema(required = true)]
    pub error_rate: Option<f64>,
    #[schema(required = true)]
    pub p95_ms: Option<u32>,
    #[schema(required = true)]
    pub avg_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPageViews {
    pub path: String,
    pub views: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformTraffic {
    #[schema(example = "24h")]
    pub range: String,
    /// `hour` or `day` (Asia/Karachi days).
    #[schema(example = "hour")]
    pub granularity: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub from: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub to: OffsetDateTime,
    /// Page views per bucket, oldest first (zero-filled).
    pub page_views: Vec<PlatformTrafficPoint>,
    pub page_views_total: i64,
    /// Unique visitors per bucket (HyperLogLog estimates; not additive across buckets).
    pub visitors: Vec<PlatformTrafficPoint>,
    /// The 20 most viewed pages.
    pub top_pages: Vec<PlatformPageViews>,
    /// API requests per bucket, oldest first (zero-filled).
    pub api: Vec<PlatformApiPoint>,
    pub api_totals: PlatformApiTotals,
    /// The 20 busiest route templates.
    pub top_endpoints: Vec<PlatformEndpointStats>,
    /// `false` when Redis could not be read: only rolled-up data is shown.
    pub live: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub generated_at: OffsetDateTime,
}

// ---------------------------------------------------------------- activity

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformActivityItem {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    /// `audit`, `signup`, `offer`, `deal` or `payment`.
    #[schema(example = "offer")]
    pub kind: String,
    /// One line in English, e.g. `Noor Threads sent an offer to @sana.styles: Winter
    /// lawn launch (Rs 25,000)`.
    pub summary: String,
    /// Who did it (display name or email), when known.
    #[schema(required = true)]
    pub actor: Option<String>,
    /// What it was done to (display name or `type:id`), when there is one.
    #[schema(required = true)]
    pub target: Option<String>,
    /// A website path with more, when there is a public one.
    #[schema(required = true)]
    pub link: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformActivity {
    pub items: Vec<PlatformActivityItem>,
    /// Pass as `before` for the next (older) page; `null` on the last page.
    #[schema(required = true)]
    pub next_before: Option<String>,
}

// ---------------------------------------------------------------- logs

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformLogItem {
    pub id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    /// `warn` or `error`.
    pub level: String,
    pub target: String,
    pub message: String,
    #[schema(required = true)]
    pub request_id: Option<String>,
    /// Event fields (secret-looking values are `[redacted]`).
    #[schema(value_type = HashMap<String, serde_json::Value>)]
    pub fields: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformLogs {
    pub items: Vec<PlatformLogItem>,
    /// Pass as `before` for the next (older) page; `null` on the last page.
    #[schema(required = true)]
    pub next_before: Option<String>,
}

// ---------------------------------------------------------------- system

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformDependencyHealth {
    pub ok: bool,
    /// Round trip of a ping, when it answered.
    #[schema(required = true)]
    pub latency_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformJobStatus {
    #[schema(example = "traffic_rollup")]
    pub job: String,
    pub interval_secs: u64,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub last_started_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub last_finished_at: Option<OffsetDateTime>,
    /// `null` while running (or if the process died mid-run).
    #[schema(required = true)]
    pub last_ok: Option<bool>,
    #[schema(required = true)]
    pub last_duration_ms: Option<i64>,
    /// The run's note or error.
    #[schema(required = true)]
    pub last_note: Option<String>,
    pub runs_24h: i64,
    pub failed_24h: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformProviderModes {
    /// `mock` or `live`.
    pub instagram: String,
    /// `mock`, `live` or `off`.
    pub payments: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformBeaconCounts {
    pub accepted: u64,
    pub dropped: u64,
    pub invalid: u64,
    pub bot: u64,
    pub prefetch: u64,
    pub rate_limited: u64,
    pub unavailable: u64,
}

/// In-memory analytics of this API instance since it started.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformAnalyticsStatus {
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub last_flush_at: Option<OffsetDateTime>,
    /// Seconds since the last successful flush (flushes run every 60 s).
    pub flush_lag_secs: u64,
    pub flush_failures: u64,
    /// Counts dropped because too much was waiting after failed flushes.
    pub flush_dropped: u64,
    pub beacons: PlatformBeaconCounts,
}

/// Captured WARN/ERROR logs.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformLogCapture {
    /// Since this instance started.
    pub captured: u64,
    /// Dropped because the queue was full.
    pub dropped: u64,
    pub written: u64,
    pub write_failed: u64,
    /// Stored in the last 24 hours (all instances).
    pub warn_24h: i64,
    pub error_24h: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformSystem {
    #[schema(example = "0.1.0")]
    pub version: String,
    #[schema(example = "production")]
    pub app_env: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub started_at: OffsetDateTime,
    pub uptime_secs: u64,
    pub database: PlatformDependencyHealth,
    pub redis: PlatformDependencyHealth,
    pub jobs: Vec<PlatformJobStatus>,
    pub providers: PlatformProviderModes,
    pub analytics: PlatformAnalyticsStatus,
    pub logs: PlatformLogCapture,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub generated_at: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates() {
        assert_eq!(rate(1, 0), None);
        assert_eq!(rate(1, 3), Some(0.3333));
        assert_eq!(rate(2, 2), Some(1.0));
        assert_eq!(rate(0, 5), Some(0.0));
    }
}
