//! Database access. All SQL is compile-time checked with `sqlx::query!` macros
//! (offline metadata lives in `apps/api/.sqlx`, refreshed with `cargo sqlx prepare --workspace`).
//!
//! Functions take `impl PgExecutor<'e>` so they work with a pool or inside a transaction.

pub mod accounts;
pub mod admin;
pub mod app_logs;
pub mod applications;
pub mod audit;
pub mod brands;
pub mod campaigns;
pub mod creators;
pub mod deals;
pub mod email_tokens;
pub mod instagram;
pub mod job_runs;
pub mod messages;
pub mod notifications;
pub mod orders;
pub mod owner_messages;
pub mod passes;
pub mod people;
pub mod platform;
pub mod profiles;
pub mod reports;
pub mod reviews;
pub mod seed;
pub mod sparks;
pub mod traffic;
pub mod users;
