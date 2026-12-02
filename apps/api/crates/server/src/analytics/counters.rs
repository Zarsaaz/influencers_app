//! In-memory API request counters (SPEC §17): per minute × route template × status
//! class, a request count, a latency sum and a latency histogram, plus how many answers
//! were 429. Recording takes one short, sharded mutex section and never does I/O; the
//! flusher drains everything once a minute.

use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Upper bounds (inclusive, ms) of the latency buckets; one more bucket holds the rest.
pub const LATENCY_BOUNDS_MS: [u64; 6] = [50, 100, 250, 500, 1000, 2500];
/// Number of latency buckets (the bounds plus the overflow bucket).
pub const LATENCY_BUCKETS: usize = LATENCY_BOUNDS_MS.len() + 1;
/// What [`p95_ms`] reports when the 95th percentile is in the overflow bucket.
pub const OVERFLOW_P95_MS: u32 = 2501;
/// Route label for requests that matched no route.
pub const UNMATCHED_ROUTE: &str = "unmatched";

const SHARDS: usize = 16;

/// Counts for one (minute, route, status class).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub count: u64,
    pub latency_ms_sum: u64,
    pub buckets: [u64; LATENCY_BUCKETS],
    /// Responses with status 429.
    pub rate_limited: u64,
}

impl Cell {
    pub fn record(&mut self, latency_ms: u64, rate_limited: bool) {
        self.count += 1;
        self.latency_ms_sum = self.latency_ms_sum.saturating_add(latency_ms);
        self.buckets[latency_bucket(latency_ms)] += 1;
        self.rate_limited += u64::from(rate_limited);
    }

    pub fn add(&mut self, other: &Self) {
        self.count = self.count.saturating_add(other.count);
        self.latency_ms_sum = self.latency_ms_sum.saturating_add(other.latency_ms_sum);
        for (mine, theirs) in self.buckets.iter_mut().zip(other.buckets) {
            *mine = mine.saturating_add(theirs);
        }
        self.rate_limited = self.rate_limited.saturating_add(other.rate_limited);
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
            && self.latency_ms_sum == 0
            && self.rate_limited == 0
            && self.buckets.iter().all(|b| *b == 0)
    }
}

/// `2`, `3`, `4` or `5` (1xx counts as 2xx).
pub fn status_class(status: u16) -> u8 {
    match status / 100 {
        0..=2 => 2,
        3 => 3,
        4 => 4,
        _ => 5,
    }
}

/// Index of the latency bucket holding `ms`.
pub fn latency_bucket(ms: u64) -> usize {
    LATENCY_BOUNDS_MS
        .iter()
        .position(|bound| ms <= *bound)
        .unwrap_or(LATENCY_BOUNDS_MS.len())
}

/// The 95th percentile from a latency histogram: the upper bound of the bucket that
/// holds it (50, 100, 250, 500, 1000 or 2500 ms; [`OVERFLOW_P95_MS`] means slower than
/// 2.5 s). `None` without requests.
pub fn p95_ms(buckets: &[u64]) -> Option<u32> {
    let total: u64 = buckets.iter().sum();
    if total == 0 {
        return None;
    }
    // Smallest rank r with r >= 95 % of total.
    let rank = (total * 95).div_ceil(100);
    let mut seen = 0;
    for (index, count) in buckets.iter().enumerate() {
        seen += count;
        if seen >= rank {
            return Some(
                LATENCY_BOUNDS_MS
                    .get(index)
                    .and_then(|bound| u32::try_from(*bound).ok())
                    .unwrap_or(OVERFLOW_P95_MS),
            );
        }
    }
    Some(OVERFLOW_P95_MS)
}

/// Identifies a [`Cell`]: unix minute, route template, status class.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellKey {
    /// Unix time / 60.
    pub minute: i64,
    pub route: String,
    pub class: u8,
}

type Shard = HashMap<(i64, u8), HashMap<Box<str>, Cell>>;

/// The live counters. Cheap to record into from any thread.
pub struct ApiCounters {
    shards: Vec<Mutex<Shard>>,
}

impl Default for ApiCounters {
    fn default() -> Self {
        Self::new()
    }
}

impl ApiCounters {
    pub fn new() -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Mutex::new(Shard::new())).collect(),
        }
    }

    /// Counts one response for `route` (a route template or [`UNMATCHED_ROUTE`]).
    pub fn record(&self, route: &str, status: u16, latency: Duration, unix_secs: i64) {
        let minute = unix_secs.div_euclid(60);
        let class = status_class(status);
        let latency_ms = u64::try_from(latency.as_millis()).unwrap_or(u64::MAX);
        let mut shard = self.shards[shard_of(route)]
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let routes = shard.entry((minute, class)).or_default();
        let cell = if let Some(cell) = routes.get_mut(route) {
            cell
        } else {
            routes.entry(route.into()).or_default()
        };
        cell.record(latency_ms, status == 429);
    }

    /// Takes everything counted so far.
    pub fn drain(&self) -> HashMap<CellKey, Cell> {
        let mut out = HashMap::new();
        for shard in &self.shards {
            let taken = std::mem::take(&mut *shard.lock().unwrap_or_else(PoisonError::into_inner));
            for ((minute, class), routes) in taken {
                for (route, cell) in routes {
                    out.entry(CellKey {
                        minute,
                        route: route.into_string(),
                        class,
                    })
                    .or_insert_with(Cell::default)
                    .add(&cell);
                }
            }
        }
        out
    }
}

/// FNV-1a over the route, for picking a shard.
fn shard_of(route: &str) -> usize {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in route.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    usize::try_from(hash).unwrap_or(0) % SHARDS
}

/// Adds every cell of `from` into `into`.
pub fn merge<S: BuildHasher, T: BuildHasher>(
    into: &mut HashMap<CellKey, Cell, S>,
    from: HashMap<CellKey, Cell, T>,
) {
    for (key, cell) in from {
        into.entry(key).or_default().add(&cell);
    }
}

/// One metric of a cell as stored in a Redis minute hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    Count,
    LatencySum,
    Bucket(usize),
    RateLimited,
}

/// The Redis hash fields (`{route}|{class}|{metric}`) and values for a cell; zero
/// values are left out.
pub fn encode_fields(route: &str, class: u8, cell: &Cell) -> Vec<(String, u64)> {
    let mut fields = Vec::with_capacity(4 + LATENCY_BUCKETS);
    let mut push = |metric: &str, value: u64| {
        if value > 0 {
            fields.push((format!("{route}|{class}|{metric}"), value));
        }
    };
    push("n", cell.count);
    push("ms", cell.latency_ms_sum);
    push("rl", cell.rate_limited);
    for (index, value) in cell.buckets.iter().enumerate() {
        push(&format!("b{index}"), *value);
    }
    fields
}

/// Reverses [`encode_fields`] for one field: `(route, class, metric)`.
pub fn decode_field(field: &str) -> Option<(&str, u8, Metric)> {
    let mut parts = field.rsplitn(3, '|');
    let metric = parts.next()?;
    let class: u8 = parts.next()?.parse().ok()?;
    let route = parts.next()?;
    if !(2..=5).contains(&class) || route.is_empty() {
        return None;
    }
    let metric = match metric {
        "n" => Metric::Count,
        "ms" => Metric::LatencySum,
        "rl" => Metric::RateLimited,
        bucket => {
            let index: usize = bucket.strip_prefix('b')?.parse().ok()?;
            if index >= LATENCY_BUCKETS {
                return None;
            }
            Metric::Bucket(index)
        }
    };
    Some((route, class, metric))
}

/// The cells of one Redis minute hash, by `(route, class)`. Unknown fields are skipped.
pub fn decode_hash<S: BuildHasher>(hash: &HashMap<String, i64, S>) -> HashMap<(String, u8), Cell> {
    let mut cells: HashMap<(String, u8), Cell> = HashMap::new();
    for (field, value) in hash {
        let Some((route, class, metric)) = decode_field(field) else {
            continue;
        };
        let value = u64::try_from(*value).unwrap_or(0);
        let cell = cells.entry((route.to_owned(), class)).or_default();
        match metric {
            Metric::Count => cell.count += value,
            Metric::LatencySum => cell.latency_ms_sum += value,
            Metric::RateLimited => cell.rate_limited += value,
            Metric::Bucket(index) => cell.buckets[index] += value,
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_796_000_000; // some instant; minute = T0 / 60

    #[test]
    fn classes_and_buckets() {
        assert_eq!(status_class(101), 2);
        assert_eq!(status_class(204), 2);
        assert_eq!(status_class(302), 3);
        assert_eq!(status_class(429), 4);
        assert_eq!(status_class(503), 5);
        assert_eq!(status_class(999), 5);
        assert_eq!(latency_bucket(0), 0);
        assert_eq!(latency_bucket(50), 0);
        assert_eq!(latency_bucket(51), 1);
        assert_eq!(latency_bucket(250), 2);
        assert_eq!(latency_bucket(2500), 5);
        assert_eq!(latency_bucket(2501), 6);
    }

    #[test]
    fn records_per_minute_route_and_class() {
        let counters = ApiCounters::new();
        counters.record("/api/v1/me", 200, Duration::from_millis(12), T0);
        counters.record("/api/v1/me", 200, Duration::from_millis(80), T0 + 1);
        counters.record("/api/v1/me", 401, Duration::from_millis(3), T0);
        counters.record("/api/v1/me", 429, Duration::from_millis(1), T0);
        counters.record("/api/v1/deals", 500, Duration::from_secs(3), T0);
        counters.record("/api/v1/me", 200, Duration::from_millis(5), T0 + 60);

        let cells = counters.drain();
        let key = |route: &str, class, minute| CellKey {
            minute,
            route: route.to_owned(),
            class,
        };
        let minute = T0.div_euclid(60);
        assert_eq!(cells.len(), 4);
        let ok = cells[&key("/api/v1/me", 2, minute)];
        assert_eq!(ok.count, 2);
        assert_eq!(ok.latency_ms_sum, 92);
        assert_eq!(ok.buckets[0], 1);
        assert_eq!(ok.buckets[1], 1);
        assert_eq!(ok.rate_limited, 0);
        let client = cells[&key("/api/v1/me", 4, minute)];
        assert_eq!(client.count, 2);
        assert_eq!(client.rate_limited, 1);
        let failed = cells[&key("/api/v1/deals", 5, minute)];
        assert_eq!(failed.buckets[6], 1);
        assert_eq!(failed.latency_ms_sum, 3000);
        assert_eq!(cells[&key("/api/v1/me", 2, minute + 1)].count, 1);

        assert!(counters.drain().is_empty(), "drained");
    }

    #[test]
    fn records_from_many_threads() {
        let counters = std::sync::Arc::new(ApiCounters::new());
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let counters = counters.clone();
                std::thread::spawn(move || {
                    for _ in 0..1000 {
                        counters.record(
                            &format!("/api/v1/r{}", i % 3),
                            200,
                            Duration::from_millis(1),
                            T0,
                        );
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        let total: u64 = counters.drain().values().map(|c| c.count).sum();
        assert_eq!(total, 8000);
    }

    #[test]
    fn fields_round_trip() {
        let mut cell = Cell::default();
        cell.record(10, false);
        cell.record(700, true);
        let fields = encode_fields("/api/v1/deals/{id}", 4, &cell);
        assert!(fields.iter().all(|(_, v)| *v > 0), "zeros left out");
        assert!(
            fields
                .iter()
                .any(|(f, v)| f == "/api/v1/deals/{id}|4|n" && *v == 2)
        );
        let hash: HashMap<String, i64> = fields
            .into_iter()
            .map(|(f, v)| (f, i64::try_from(v).unwrap()))
            .chain([("garbage".to_owned(), 5), ("/x|9|n".to_owned(), 1)])
            .collect();
        let cells = decode_hash(&hash);
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[&("/api/v1/deals/{id}".to_owned(), 4)], cell);
        assert_eq!(
            decode_field("a|b|2|b3"),
            Some(("a|b", 2, Metric::Bucket(3)))
        );
        assert_eq!(decode_field("/x|2|b7"), None);
    }

    #[test]
    fn p95_from_buckets() {
        assert_eq!(p95_ms(&[0; LATENCY_BUCKETS]), None);
        assert_eq!(p95_ms(&[100, 0, 0, 0, 0, 0, 0]), Some(50));
        // 94 fast, 6 slow: the 95th request is slow.
        assert_eq!(p95_ms(&[94, 0, 0, 6, 0, 0, 0]), Some(500));
        assert_eq!(p95_ms(&[95, 0, 0, 5, 0, 0, 0]), Some(50));
        assert_eq!(p95_ms(&[1, 0, 0, 0, 0, 0, 99]), Some(OVERFLOW_P95_MS));
    }

    #[test]
    fn merge_adds_cells() {
        let key = CellKey {
            minute: 1,
            route: "/a".into(),
            class: 2,
        };
        let mut cell = Cell::default();
        cell.record(5, false);
        let mut into = HashMap::from([(key.clone(), cell)]);
        merge(&mut into, HashMap::from([(key.clone(), cell)]));
        assert_eq!(into[&key].count, 2);
        assert!(!into[&key].is_empty());
        assert!(Cell::default().is_empty());
    }
}
