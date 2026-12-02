//! Background jobs (SPEC §10): in-process tokio intervals started by [`spawn`] from
//! `run()` (never in tests). Every run takes a Postgres session advisory lock
//! (`pg_try_advisory_lock`), so with several API instances only one runs a job at a
//! time; the others skip that tick. Each job is also a plain async function, so tests
//! and the dev endpoint `POST /api/v1/dev/jobs/{job}/run` call [`run`] directly.
//!
//! Every run that takes the lock is recorded in `job_runs` (start, end, ok, report),
//! for the owner console's system page.

pub mod expire_offers;
pub mod instagram_sync;
pub mod pass_reminders;
pub mod payment_reconcile;
pub mod payment_reminders;
pub mod retention;
pub mod traffic_rollup;

use std::time::Duration;

use serde::Serialize;
use time::OffsetDateTime;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use utoipa::ToSchema;

use crate::repo;
use crate::state::AppState;

/// Wait after startup before the first run of each job.
const FIRST_RUN_DELAY: Duration = Duration::from_mins(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Job {
    /// Every minute: expire offers past `expires_at` (refund + notify).
    ExpireOffers,
    /// Every 6h: re-sync accounts not synced for 24h (tokens, snapshot, Real-ness).
    InstagramSync,
    /// Daily: remind owners of passes that end within 3 days (email + notification).
    PassReminders,
    /// Hourly: remind brands of approved deals past `payment_due` (once per deal per
    /// day).
    PaymentReminders,
    /// Every 15 min: move finished Redis traffic counters into `traffic_hourly` /
    /// `traffic_daily`.
    TrafficRollup,
    /// Daily: delete old `app_logs`, `traffic_hourly`, `job_runs` and unsigned
    /// `payment_events` rows.
    Retention,
    /// Every 10 min: ask the provider about orders pending for 5+ minutes; cancel those
    /// still unpaid after 24 hours.
    PaymentReconcile,
}

impl Job {
    pub const ALL: [Self; 7] = [
        Self::ExpireOffers,
        Self::InstagramSync,
        Self::PassReminders,
        Self::PaymentReminders,
        Self::TrafficRollup,
        Self::Retention,
        Self::PaymentReconcile,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::ExpireOffers => "expire_offers",
            Self::InstagramSync => "instagram_sync",
            Self::PassReminders => "pass_reminders",
            Self::PaymentReminders => "payment_reminders",
            Self::TrafficRollup => "traffic_rollup",
            Self::Retention => "retention",
            Self::PaymentReconcile => "payment_reconcile",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|job| job.name() == name)
    }

    /// Advisory lock key, unique per job (`0x6470` = "dp").
    pub const fn lock_key(self) -> i64 {
        match self {
            Self::ExpireOffers => 0x6470_0001,
            Self::PaymentReminders => 0x6470_0002,
            Self::InstagramSync => 0x6470_0003,
            Self::PassReminders => 0x6470_0004,
            Self::TrafficRollup => 0x6470_0005,
            Self::Retention => 0x6470_0006,
            Self::PaymentReconcile => 0x6470_0007,
        }
    }

    pub const fn interval(self) -> Duration {
        match self {
            Self::ExpireOffers => Duration::from_mins(1),
            Self::InstagramSync => Duration::from_hours(6),
            Self::PassReminders | Self::Retention => Duration::from_hours(24),
            Self::PaymentReminders => Duration::from_hours(1),
            Self::TrafficRollup => Duration::from_mins(15),
            Self::PaymentReconcile => Duration::from_mins(10),
        }
    }
}

/// What one run did.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct JobReport {
    #[schema(example = "instagram_sync")]
    pub job: String,
    /// `false` when another instance held the job's lock and this run was skipped.
    pub ran: bool,
    /// Items looked at (accounts, deals…).
    pub processed: u32,
    pub succeeded: u32,
    pub failed: u32,
    /// Extra context, e.g. why the run was skipped.
    #[schema(required = true)]
    pub note: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub finished_at: OffsetDateTime,
}

impl JobReport {
    fn new(job: Job) -> Self {
        let now = OffsetDateTime::now_utc();
        Self {
            job: job.name().to_owned(),
            ran: false,
            processed: 0,
            succeeded: 0,
            failed: 0,
            note: None,
            started_at: now,
            finished_at: now,
        }
    }
}

/// Runs `job` once if no other instance is running it.
pub async fn run(state: &AppState, job: Job) -> anyhow::Result<JobReport> {
    let mut report = JobReport::new(job);
    // Session-level lock: held on this dedicated connection for the whole run.
    let mut conn = state.db.acquire().await?;
    let locked = sqlx::query_scalar!(
        r#"SELECT pg_try_advisory_lock($1) AS "locked!""#,
        job.lock_key()
    )
    .fetch_one(&mut *conn)
    .await?;
    if !locked {
        tracing::info!(
            job = job.name(),
            "job skipped: another instance holds the lock"
        );
        report.note = Some("skipped: another instance is running this job".to_owned());
        report.finished_at = OffsetDateTime::now_utc();
        return Ok(report);
    }

    let started_at = report.started_at;
    let run_id = match repo::job_runs::start(&state.db, job.name(), started_at).await {
        Ok(id) => Some(id),
        Err(error) => {
            tracing::warn!(job = job.name(), %error, "could not record the job run");
            None
        }
    };
    let result = run_unlocked(state, job, report).await;
    if let Some(id) = run_id {
        let (ok, record) = match &result {
            Ok(report) => (true, serde_json::to_value(report).unwrap_or_default()),
            Err(error) => (false, serde_json::json!({"error": format!("{error:#}")})),
        };
        if let Err(error) = repo::job_runs::finish(&state.db, id, ok, &record).await {
            tracing::warn!(job = job.name(), %error, "could not record the job result");
        }
    }

    let unlocked = sqlx::query_scalar!(
        r#"SELECT pg_advisory_unlock($1) AS "unlocked!""#,
        job.lock_key()
    )
    .fetch_one(&mut *conn)
    .await;
    if !matches!(unlocked, Ok(true)) {
        // Never return a connection that may still hold the lock to the pool.
        tracing::error!(
            job = job.name(),
            "could not release the job lock; closing the connection"
        );
        conn.close().await.ok();
    }
    result
}

/// Runs `job` without the lock (callers must hold it).
async fn run_unlocked(
    state: &AppState,
    job: Job,
    mut report: JobReport,
) -> anyhow::Result<JobReport> {
    report.ran = true;
    match job {
        Job::ExpireOffers => expire_offers::run(state, &mut report).await?,
        Job::InstagramSync => instagram_sync::run(state, &mut report).await?,
        Job::PassReminders => pass_reminders::run(state, &mut report).await?,
        Job::PaymentReminders => payment_reminders::run(state, &mut report).await?,
        Job::TrafficRollup => traffic_rollup::run(state, &mut report).await?,
        Job::Retention => retention::run(state, &mut report).await?,
        Job::PaymentReconcile => payment_reconcile::run(state, &mut report).await?,
    }
    report.finished_at = OffsetDateTime::now_utc();
    Ok(report)
}

/// Starts every job on its interval. Cancel the returned token at shutdown; the loops
/// run on `state.background`, so draining it waits for a run in progress.
pub fn spawn(state: &AppState) -> CancellationToken {
    let shutdown = CancellationToken::new();
    for job in Job::ALL {
        let state_for_job = state.clone();
        let shutdown = shutdown.clone();
        let span = tracing::info_span!("job", job = job.name());
        state.background.spawn(
            async move {
                let first = tokio::time::Instant::now() + FIRST_RUN_DELAY;
                let mut ticks = tokio::time::interval_at(first, job.interval());
                ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
                loop {
                    tokio::select! {
                        () = shutdown.cancelled() => break,
                        _ = ticks.tick() => {}
                    }
                    match run(&state_for_job, job).await {
                        Ok(report) if report.ran => tracing::info!(
                            processed = report.processed,
                            succeeded = report.succeeded,
                            failed = report.failed,
                            "job finished"
                        ),
                        Ok(_) => {}
                        Err(error) => tracing::error!(error = format!("{error:#}"), "job failed"),
                    }
                }
            }
            .instrument(span),
        );
    }
    shutdown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_names_and_lock_keys_are_unique() {
        for job in Job::ALL {
            assert_eq!(Job::from_name(job.name()), Some(job));
        }
        assert_eq!(Job::from_name("nope"), None);
        let mut keys: Vec<_> = Job::ALL.iter().map(|j| j.lock_key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), Job::ALL.len());
        assert_eq!(Job::InstagramSync.interval(), Duration::from_hours(6));
        assert_eq!(Job::PassReminders.interval(), Duration::from_hours(24));
        assert_eq!(Job::from_name("pass_reminders"), Some(Job::PassReminders));
        assert_eq!(Job::from_name("expire_offers"), Some(Job::ExpireOffers));
        assert_eq!(Job::ExpireOffers.interval(), Duration::from_mins(1));
        assert_eq!(
            Job::from_name("payment_reminders"),
            Some(Job::PaymentReminders)
        );
        assert_eq!(Job::PaymentReminders.interval(), Duration::from_hours(1));
        assert_eq!(Job::from_name("traffic_rollup"), Some(Job::TrafficRollup));
        assert_eq!(Job::TrafficRollup.interval(), Duration::from_mins(15));
        assert_eq!(Job::from_name("retention"), Some(Job::Retention));
        assert_eq!(Job::Retention.interval(), Duration::from_hours(24));
        assert_eq!(
            Job::from_name("payment_reconcile"),
            Some(Job::PaymentReconcile)
        );
        assert_eq!(Job::PaymentReconcile.interval(), Duration::from_mins(10));
    }
}
