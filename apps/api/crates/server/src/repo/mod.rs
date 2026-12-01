//! Database access. All SQL is compile-time checked with `sqlx::query!` macros
//! (offline metadata lives in `backend/.sqlx`, refreshed with `cargo sqlx prepare --workspace`).

pub mod waitlist;
