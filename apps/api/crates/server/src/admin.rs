//! `server create-admin --email <e> --password <p>`: creates an admin account, or resets
//! an existing admin's password (SPEC §1, §13). There is no public admin signup.
//!
//! A reset signs the admin out everywhere: it sets `users.sessions_valid_after`, and
//! [`create_admin_and_revoke`] checks that the session store answers first, then
//! revokes every session of the reset account in Redis too.

use std::fmt;

use domain::account::{parse_email, parse_new_password};
use domain::{Email, Password, Role, ValidationErrors};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::session::revocation_instant;
use crate::auth::{SessionStore, password};
use crate::moderation::Actor;
use crate::repo;

/// What `create_admin` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateAdminOutcome {
    Created(Uuid),
    /// The admin existed: password replaced, email verified, account active again.
    Updated(Uuid),
}

impl CreateAdminOutcome {
    pub const fn user_id(self) -> Uuid {
        match self {
            Self::Created(id) | Self::Updated(id) => id,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CreateAdminError {
    #[error("invalid input: {}", describe(.0))]
    Invalid(#[from] ValidationErrors),
    #[error("that email already belongs to a {0} account; admins need their own email")]
    EmailInUse(Role),
    /// The email already belongs to this admin (only with [`IfAdminExists::Refuse`]).
    #[error("that email already belongs to an admin")]
    AlreadyAdmin(Uuid),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    /// Redis is needed to sign a reset admin out everywhere.
    #[error(
        "the session store (Redis at REDIS_URL) is not reachable: {0}. It is needed to sign \
         the admin out everywhere after a password reset; start Redis and run the command again"
    )]
    SessionStoreUnavailable(String),
    /// The password was reset, but the old sessions could not be revoked.
    #[error(
        "the password was reset, but the old sessions could not be revoked ({0}); run the \
         command again once Redis is reachable"
    )]
    RevokeFailed(String),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

fn describe(errors: &ValidationErrors) -> String {
    errors
        .iter()
        .map(|e| format!("{}: {}", e.field, e.message))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The email and password of a new admin, checked together (every problem at once).
pub fn parse_credentials(
    email: &str,
    password: &str,
) -> Result<(Email, Password), ValidationErrors> {
    let mut errors = ValidationErrors::new();
    let email = parse_email("email", email)
        .map_err(|e| errors.merge(e))
        .ok();
    let password = parse_new_password("password", password)
        .map_err(|e| errors.merge(e))
        .ok();
    match (email, password) {
        (Some(email), Some(password)) => Ok((email, password)),
        _ => Err(errors),
    }
}

/// What [`store_admin`] does when the email already belongs to an admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfAdminExists {
    /// Replace the password (the CLI's reset).
    ResetPassword,
    /// Refuse with [`CreateAdminError::AlreadyAdmin`] (the owner console).
    Refuse,
}

/// Who creates the admin, for the audit entry (`meta.source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminSource {
    Cli,
    /// The owner console (`meta.by = "owner"` too).
    Owner,
}

/// Creates (or resets) an admin with a verified email. Validates the email and the
/// password rules first. Writes an `audit_log` entry either way.
pub async fn create_admin(
    db: &PgPool,
    email: &str,
    password: &str,
) -> Result<CreateAdminOutcome, CreateAdminError> {
    let (email, password) = parse_credentials(email, password)?;
    let password_hash = password::hash(password).await?;
    store_admin(
        db,
        &email,
        &password_hash,
        IfAdminExists::ResetPassword,
        AdminSource::Cli,
    )
    .await
}

/// Stores a new admin (verified email, `password_hash` already made), or deals with an
/// existing admin as `if_exists` says, and writes the audit entry, in one transaction.
/// An email that belongs to a brand or creator is refused.
pub async fn store_admin(
    db: &PgPool,
    email: &Email,
    password_hash: &str,
    if_exists: IfAdminExists,
    source: AdminSource,
) -> Result<CreateAdminOutcome, CreateAdminError> {
    let mut tx = db.begin().await?;
    let outcome = match repo::users::find_by_email_for_update(&mut *tx, email.as_str()).await? {
        Some((id, role)) if role == Role::Admin.as_str() => match if_exists {
            IfAdminExists::Refuse => return Err(CreateAdminError::AlreadyAdmin(id)),
            IfAdminExists::ResetPassword => {
                repo::users::reset_admin(&mut *tx, id, password_hash).await?;
                // A reset replaces a possibly leaked password: every older session is
                // refused, also if Redis lost the session set.
                repo::users::revoke_sessions(&mut *tx, id, revocation_instant()).await?;
                CreateAdminOutcome::Updated(id)
            }
        },
        Some((_, role)) => {
            let role = role.parse().map_err(anyhow::Error::new)?;
            return Err(CreateAdminError::EmailInUse(role));
        }
        None => {
            let id = Uuid::now_v7();
            repo::users::insert_admin(&mut *tx, id, email.as_str(), password_hash).await?;
            CreateAdminOutcome::Created(id)
        }
    };
    let action = match outcome {
        CreateAdminOutcome::Created(_) => "admin.create",
        CreateAdminOutcome::Updated(_) => "admin.reset_password",
    };
    let meta = match source {
        AdminSource::Cli => json!({"source": "cli"}),
        AdminSource::Owner => Actor::Owner.meta(json!({"source": "owner"})),
    };
    repo::audit::record(
        &mut *tx,
        None,
        action,
        Some(("user", outcome.user_id())),
        &meta,
    )
    .await?;
    tx.commit().await?;
    Ok(outcome)
}

/// What the CLI runs: [`create_admin`], and on a reset, revoking every session of that
/// admin (a reset is how a leaked password is replaced). The session store is checked
/// before anything changes, so an unreachable Redis changes nothing.
pub async fn create_admin_and_revoke(
    db: &PgPool,
    sessions: &SessionStore,
    email: &str,
    password: &str,
) -> Result<(CreateAdminOutcome, u64), CreateAdminError> {
    sessions
        .ping()
        .await
        .map_err(|error| CreateAdminError::SessionStoreUnavailable(error.to_string()))?;
    let outcome = create_admin(db, email, password).await?;
    let revoked = match outcome {
        CreateAdminOutcome::Created(_) => 0,
        CreateAdminOutcome::Updated(id) => sessions
            .revoke_all(id)
            .await
            .map_err(|error| CreateAdminError::RevokeFailed(error.to_string()))?,
    };
    Ok((outcome, revoked))
}

/// Parsed `create-admin` arguments.
#[derive(Clone, PartialEq, Eq)]
pub struct CreateAdminArgs {
    pub email: String,
    pub password: String,
}

impl fmt::Debug for CreateAdminArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreateAdminArgs").finish_non_exhaustive()
    }
}

pub const CREATE_ADMIN_USAGE: &str =
    "usage: server create-admin --email <email> --password <password>";

impl CreateAdminArgs {
    /// Parses `--email <e> --password <p>` (also `--email=<e>`), in any order.
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Self, String> {
        let (email, password) = parse_email_password(args, CREATE_ADMIN_USAGE)?;
        Ok(Self { email, password })
    }
}

/// Parses `--email <e> --password <p>` (also `--email=<e>`), in any order; errors end
/// with `usage`.
pub fn parse_email_password<I: IntoIterator<Item = String>>(
    args: I,
    usage: &str,
) -> Result<(String, String), String> {
    let mut email = None;
    let mut password = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) => (flag.to_owned(), Some(value.to_owned())),
            None => (arg, None),
        };
        let slot = match flag.as_str() {
            "--email" => &mut email,
            "--password" => &mut password,
            other => return Err(format!("unknown argument `{other}`\n{usage}")),
        };
        let value = inline
            .or_else(|| args.next())
            .ok_or_else(|| format!("{flag} needs a value\n{usage}"))?;
        *slot = Some(value);
    }
    match (email, password) {
        (Some(email), Some(password)) => Ok((email, password)),
        _ => Err(usage.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(raw: &[&str]) -> Result<CreateAdminArgs, String> {
        CreateAdminArgs::parse(raw.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn parses_flags_in_any_order() {
        let parsed = args(&["--password", "p w", "--email", "a@b.pk"]).unwrap();
        assert_eq!(parsed.email, "a@b.pk");
        assert_eq!(parsed.password, "p w");
        let parsed = args(&["--email=a@b.pk", "--password=x=y"]).unwrap();
        assert_eq!(parsed.password, "x=y");
    }

    #[test]
    fn reports_missing_or_unknown_flags() {
        assert!(args(&[]).unwrap_err().contains("usage"));
        assert!(args(&["--email", "a@b.pk"]).unwrap_err().contains("usage"));
        assert!(args(&["--email"]).unwrap_err().contains("needs a value"));
        assert!(
            args(&["--role", "admin"])
                .unwrap_err()
                .contains("unknown argument")
        );
    }

    #[test]
    fn debug_output_hides_the_password() {
        let parsed = args(&["--email", "a@b.pk", "--password", "hunter2-secret"]).unwrap();
        assert!(!format!("{parsed:?}").contains("hunter2"));
    }
}
