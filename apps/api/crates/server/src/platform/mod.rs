//! The platform owner console (SPEC §17): a private, read-only dashboard for the owner,
//! separate from the moderation admins.
//!
//! - Identity: `PLATFORM_ADMIN_EMAIL_HASH` + `PLATFORM_ADMIN_PASSWORD_HASH` (env only,
//!   made by `server platform-admin-hash`, see [`cli`]). Without them every
//!   `/api/v1/platform/*` route is 404.
//! - Session: the `dp_owner` cookie ([`session`]), never interchangeable with
//!   `dp_session`.
//! - Data: aggregate queries (`repo::platform`), traffic rollups plus live Redis
//!   counters ([`traffic`]), captured logs and job runs; every response is cached in
//!   Redis for a short while ([`cache`]).

pub mod cache;
pub mod cli;
pub mod messages;
pub mod people;
pub mod session;
pub mod traffic;
pub mod view;
