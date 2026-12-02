//! WARN/ERROR capture for the owner console (SPEC §17).
//!
//! [`CaptureLayer`] is a `tracing_subscriber` layer installed by `telemetry::init`. For
//! every WARN or ERROR event it copies the level, target, message, the request id (and
//! route/method) of the enclosing `http_request` span (or the `job` of a job span) and
//! the event's fields, with the values of secret-looking fields redacted, into a
//! bounded queue ([`QUEUE_CAPACITY`]). It uses `try_send`: when the queue is full the
//! entry is dropped and counted, never blocking the code that logged.
//!
//! [`spawn_writer`] batch-inserts the queue into `app_logs` every
//! [`WRITE_INTERVAL`]. Events emitted inside the writer (for example its own insert
//! failing) are not captured, so it can't feed itself: the layer skips events in the
//! writer's span, and a thread-local guard stops re-entry while an event is captured.

use std::cell::Cell;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use serde_json::{Map, Value};
use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{Event, Instrument as _, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;
use uuid::Uuid;

use crate::repo;
use crate::state::AppState;

/// Entries waiting for the writer at most.
pub const QUEUE_CAPACITY: usize = 10_000;
/// How often the writer inserts what is queued.
pub const WRITE_INTERVAL: Duration = Duration::from_secs(2);
/// Rows per insert.
pub const BATCH_SIZE: usize = 500;
/// Name of the writer's span; events inside it are never captured.
pub const WRITER_SPAN: &str = "app_log_writer";

/// Field names containing any of these (case-insensitively) have their value redacted.
pub const SENSITIVE_FIELD_PARTS: [&str; 8] = [
    "token",
    "password",
    "secret",
    "cookie",
    "authorization",
    "key",
    "email",
    "phone",
];
pub const REDACTED: &str = "[redacted]";

const MAX_MESSAGE_CHARS: usize = 4000;
const MAX_FIELD_CHARS: usize = 1000;
const MAX_TARGET_CHARS: usize = 200;
const MAX_REQUEST_ID_CHARS: usize = 128;
const MAX_FIELDS: usize = 32;

/// One captured event, as stored in `app_logs`.
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    pub id: Uuid,
    pub at: OffsetDateTime,
    /// `warn` or `error`.
    pub level: &'static str,
    pub target: String,
    pub message: String,
    pub request_id: Option<String>,
    pub fields: Map<String, Value>,
}

/// Counters for the system page.
#[derive(Debug, Default)]
pub struct CaptureStats {
    pub captured: AtomicU64,
    /// Entries dropped because the queue was full.
    pub dropped: AtomicU64,
    pub written: AtomicU64,
    /// Entries lost because an insert failed.
    pub write_failed: AtomicU64,
}

/// The capture layer (see the module docs).
pub struct CaptureLayer {
    sender: mpsc::Sender<LogEntry>,
    stats: Arc<CaptureStats>,
}

impl fmt::Debug for CaptureLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CaptureLayer").finish_non_exhaustive()
    }
}

impl CaptureLayer {
    /// A layer with its own queue of `capacity` entries.
    pub fn new(capacity: usize) -> (Self, mpsc::Receiver<LogEntry>, Arc<CaptureStats>) {
        let (sender, receiver) = mpsc::channel(capacity.max(1));
        let stats = Arc::new(CaptureStats::default());
        (
            Self {
                sender,
                stats: stats.clone(),
            },
            receiver,
            stats,
        )
    }
}

struct Global {
    sender: mpsc::Sender<LogEntry>,
    receiver: Mutex<Option<mpsc::Receiver<LogEntry>>>,
    stats: Arc<CaptureStats>,
}

static GLOBAL: OnceLock<Global> = OnceLock::new();

fn global() -> &'static Global {
    GLOBAL.get_or_init(|| {
        let (layer, receiver, stats) = CaptureLayer::new(QUEUE_CAPACITY);
        Global {
            sender: layer.sender,
            receiver: Mutex::new(Some(receiver)),
            stats,
        }
    })
}

/// The layer feeding the process-wide queue (for `telemetry::init`).
pub fn global_layer() -> CaptureLayer {
    let global = global();
    CaptureLayer {
        sender: global.sender.clone(),
        stats: global.stats.clone(),
    }
}

/// Counters of the process-wide queue.
pub fn global_stats() -> Arc<CaptureStats> {
    global().stats.clone()
}

/// Takes the process-wide queue's receiver (once; the writer owns it).
pub fn take_global_receiver() -> Option<mpsc::Receiver<LogEntry>> {
    global()
        .receiver
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

thread_local! {
    static CAPTURING: Cell<bool> = const { Cell::new(false) };
}

/// Request/job context remembered on spans.
#[derive(Debug, Clone, Default)]
struct SpanContext {
    request_id: Option<String>,
    route: Option<String>,
    method: Option<String>,
    job: Option<String>,
}

impl Visit for SpanContext {
    fn record_str(&mut self, field: &Field, value: &str) {
        let slot = match field.name() {
            "request_id" => &mut self.request_id,
            "route" => &mut self.route,
            "method" => &mut self.method,
            "job" => &mut self.job,
            _ => return,
        };
        *slot = Some(truncate(value, MAX_REQUEST_ID_CHARS));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.record_str(field, &format!("{value:?}"));
    }
}

/// Collects an event's message and fields.
#[derive(Default)]
struct EventFields {
    message: Option<String>,
    fields: Map<String, Value>,
}

impl EventFields {
    fn insert(&mut self, field: &Field, value: Value) {
        let name = field.name();
        if self.fields.len() >= MAX_FIELDS || name.starts_with("log.") {
            return;
        }
        let value = if is_sensitive(name) {
            Value::String(REDACTED.to_owned())
        } else {
            value
        };
        self.fields.insert(name.to_owned(), value);
    }
}

impl Visit for EventFields {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let text = format!("{value:?}");
        if field.name() == "message" {
            self.message = Some(truncate(&text, MAX_MESSAGE_CHARS));
        } else {
            self.insert(field, Value::String(truncate(&text, MAX_FIELD_CHARS)));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = Some(truncate(value, MAX_MESSAGE_CHARS));
        } else {
            self.insert(field, Value::String(truncate(value, MAX_FIELD_CHARS)));
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.insert(field, Value::from(value));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.insert(field, Value::from(value));
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.insert(field, Value::from(value));
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.insert(
            field,
            serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number),
        );
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        self.insert(
            field,
            Value::String(truncate(&value.to_string(), MAX_FIELD_CHARS)),
        );
    }
}

/// Whether a field with this name may hold a secret or personal data.
pub fn is_sensitive(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    SENSITIVE_FIELD_PARTS.iter().any(|part| name.contains(part))
}

/// `value`, cut to at most `max_chars` characters (ending in `…` when cut).
fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_owned();
    }
    let end = value
        .char_indices()
        .nth(max_chars.saturating_sub(1))
        .map_or(value.len(), |(end, _)| end);
    format!("{}…", &value[..end])
}

/// Resets the re-entrancy flag even if capturing panics.
struct CaptureGuard;

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        CAPTURING.with(|flag| flag.set(false));
    }
}

impl<S> Layer<S> for CaptureLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        if !matches!(attrs.metadata().name(), "http_request" | "job") {
            return;
        }
        let mut context = SpanContext::default();
        attrs.record(&mut context);
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().insert(context);
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let level = *event.metadata().level();
        // `Level` orders by verbosity: everything above WARN is INFO, DEBUG or TRACE.
        if level > Level::WARN || CAPTURING.with(Cell::get) {
            return;
        }
        let mut context = SpanContext::default();
        if let Some(scope) = ctx.event_scope(event) {
            for span in scope {
                if span.name() == WRITER_SPAN {
                    return;
                }
                if let Some(found) = span.extensions().get::<SpanContext>() {
                    context.request_id = context.request_id.or_else(|| found.request_id.clone());
                    context.route = context.route.or_else(|| found.route.clone());
                    context.method = context.method.or_else(|| found.method.clone());
                    context.job = context.job.or_else(|| found.job.clone());
                }
            }
        }
        CAPTURING.with(|flag| flag.set(true));
        let _guard = CaptureGuard;

        let mut visitor = EventFields::default();
        event.record(&mut visitor);
        for (name, value) in [
            ("route", context.route),
            ("method", context.method),
            ("job", context.job),
        ] {
            if let Some(value) = value {
                visitor
                    .fields
                    .entry(name.to_owned())
                    .or_insert(Value::String(value));
            }
        }
        let entry = LogEntry {
            id: Uuid::now_v7(),
            at: OffsetDateTime::now_utc(),
            level: if level == Level::ERROR {
                "error"
            } else {
                "warn"
            },
            target: truncate(event.metadata().target(), MAX_TARGET_CHARS),
            message: visitor.message.unwrap_or_default(),
            request_id: context.request_id.filter(|id| id != "-"),
            fields: visitor.fields,
        };
        self.stats.captured.fetch_add(1, Ordering::Relaxed);
        if self.sender.try_send(entry).is_err() {
            self.stats.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Inserts everything queued in `receiver` (batches of [`BATCH_SIZE`]). Returns rows
/// written.
pub async fn drain_and_write(
    db: &PgPool,
    receiver: &mut mpsc::Receiver<LogEntry>,
    stats: &CaptureStats,
) -> usize {
    let mut written = 0;
    loop {
        let mut batch = Vec::with_capacity(BATCH_SIZE);
        while batch.len() < BATCH_SIZE {
            match receiver.try_recv() {
                Ok(entry) => batch.push(entry),
                Err(_) => break,
            }
        }
        if batch.is_empty() {
            return written;
        }
        let full = batch.len() == BATCH_SIZE;
        let count = u64::try_from(batch.len()).unwrap_or(u64::MAX);
        match repo::app_logs::insert_batch(db, &batch).await {
            Ok(()) => {
                written += batch.len();
                stats.written.fetch_add(count, Ordering::Relaxed);
            }
            Err(error) => {
                stats.write_failed.fetch_add(count, Ordering::Relaxed);
                // Inside the writer span: printed, never captured again.
                tracing::warn!(%error, lost = count, "could not store application logs");
            }
        }
        if !full {
            return written;
        }
    }
}

/// Writes the process-wide queue to `app_logs` every [`WRITE_INTERVAL`] until
/// `shutdown`, then once more.
pub fn spawn_writer(state: &AppState, shutdown: CancellationToken) {
    let Some(mut receiver) = take_global_receiver() else {
        return;
    };
    let db = state.db.clone();
    let counters = global_stats();
    state.background.spawn(
        async move {
            let mut ticks = tokio::time::interval(WRITE_INTERVAL);
            ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                let stop = tokio::select! {
                    () = shutdown.cancelled() => true,
                    _ = ticks.tick() => false,
                };
                drain_and_write(&db, &mut receiver, &counters).await;
                if stop {
                    break;
                }
            }
        }
        .instrument(tracing::info_span!("app_log_writer")),
    );
}

#[cfg(test)]
mod tests {
    use tracing_subscriber::layer::SubscriberExt as _;

    use super::*;

    fn with_layer(capacity: usize, f: impl FnOnce()) -> (Vec<LogEntry>, Arc<CaptureStats>) {
        let (layer, mut receiver, stats) = CaptureLayer::new(capacity);
        let subscriber = tracing_subscriber::registry().with(layer);
        tracing::subscriber::with_default(subscriber, f);
        let mut entries = Vec::new();
        while let Ok(entry) = receiver.try_recv() {
            entries.push(entry);
        }
        (entries, stats)
    }

    #[test]
    fn captures_warn_and_error_with_the_request_id() {
        let (entries, stats) = with_layer(16, || {
            let span = tracing::info_span!(
                "http_request",
                method = %"POST",
                route = "/api/v1/deals",
                request_id = "0193-abc",
            );
            let _entered = span.enter();
            tracing::info!("not captured");
            tracing::debug!("not captured");
            tracing::warn!(deal_id = 7, ok = false, "offer looked odd");
            let inner = tracing::info_span!("inner");
            let _inner = inner.enter();
            tracing::error!(error = "boom", "request failed");
        });
        assert_eq!(entries.len(), 2);
        assert_eq!(stats.captured.load(Ordering::Relaxed), 2);
        let warn = &entries[0];
        assert_eq!(warn.level, "warn");
        assert_eq!(warn.message, "offer looked odd");
        assert_eq!(warn.request_id.as_deref(), Some("0193-abc"));
        assert_eq!(warn.target, module_path!());
        assert_eq!(warn.fields["deal_id"], 7);
        assert_eq!(warn.fields["ok"], false);
        assert_eq!(warn.fields["route"], "/api/v1/deals");
        assert_eq!(warn.fields["method"], "POST");
        let error = &entries[1];
        assert_eq!(error.level, "error");
        assert_eq!(
            error.request_id.as_deref(),
            Some("0193-abc"),
            "from an outer span"
        );
        assert_eq!(error.fields["error"], "boom");
    }

    #[test]
    fn redacts_secret_looking_fields() {
        let (entries, _) = with_layer(16, || {
            tracing::warn!(
                session_token = "abc",
                password = "hunter2",
                client_secret = "s",
                cookie = "dp_session=x",
                authorization = "Bearer y",
                api_key = "k",
                email = "a@b.pk",
                phone_number = "0300",
                user_id = "u1",
                "something"
            );
        });
        let fields = &entries[0].fields;
        for name in [
            "session_token",
            "password",
            "client_secret",
            "cookie",
            "authorization",
            "api_key",
            "email",
            "phone_number",
        ] {
            assert_eq!(fields[name], REDACTED, "{name}");
        }
        assert_eq!(fields["user_id"], "u1");
        let text = serde_json::to_string(fields).unwrap();
        assert!(!text.contains("hunter2") && !text.contains("a@b.pk"));
    }

    #[test]
    fn drops_when_full_without_blocking() {
        let started = std::time::Instant::now();
        let (entries, stats) = with_layer(2, || {
            for i in 0..50 {
                tracing::warn!(i, "flood");
            }
        });
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(entries.len(), 2);
        assert_eq!(stats.dropped.load(Ordering::Relaxed), 48);
        assert_eq!(stats.captured.load(Ordering::Relaxed), 50);
    }

    #[test]
    fn events_inside_the_writer_are_not_captured() {
        let (entries, _) = with_layer(16, || {
            let writer = tracing::info_span!("app_log_writer");
            let _entered = writer.enter();
            tracing::warn!("could not store application logs");
        });
        assert!(entries.is_empty());
        assert_eq!(WRITER_SPAN, "app_log_writer");
    }

    #[test]
    fn long_values_are_truncated() {
        let long = "x".repeat(5000);
        let (entries, _) = with_layer(4, || {
            tracing::warn!(detail = %long, "{}", long);
        });
        assert_eq!(entries[0].message.chars().count(), MAX_MESSAGE_CHARS);
        assert!(entries[0].message.ends_with('…'));
        assert_eq!(
            entries[0].fields["detail"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            MAX_FIELD_CHARS
        );
    }
}
