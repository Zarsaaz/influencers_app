//! Core business types and rules for the CollabSeal platform.
//!
//! This crate is deliberately free of I/O, HTTP and database concerns so the rules
//! can be unit-tested in isolation and reused by every delivery mechanism.

pub mod account;
pub mod billing;
pub mod brand;
pub mod calendar;
pub mod campaign;
pub mod catalog;
pub mod creator;
pub mod deal;
pub mod discovery;
pub mod email;
pub mod moderation;
pub mod money;
pub mod offer;
pub mod owner;
pub mod pagination;
pub mod password;
pub mod patch;
pub mod realness;
pub mod redirect;
pub mod review;
pub mod role;
pub mod text;
pub mod token;
pub mod validation;

pub use account::AccountStatus;
pub use email::{Email, EmailError};
pub use money::Paisa;
pub use password::{Password, PasswordError};
pub use role::{Role, UnknownRole};
pub use token::EmailTokenPurpose;
pub use validation::{FieldError, ValidationErrors};
