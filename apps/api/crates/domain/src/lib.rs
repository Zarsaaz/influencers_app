//! Core business types and rules for the DealPakki platform.
//!
//! This crate is deliberately free of I/O, HTTP and database concerns so the rules
//! can be unit-tested in isolation and reused by every delivery mechanism.

pub mod email;
pub mod money;
pub mod role;
pub mod validation;
pub mod waitlist;

pub use email::{Email, EmailError};
pub use money::Paisa;
pub use role::{Role, UnknownRole};
pub use validation::{FieldError, ValidationErrors};
