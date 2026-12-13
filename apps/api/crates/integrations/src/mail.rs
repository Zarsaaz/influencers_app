//! Outgoing email: the [`Mailer`] trait, an SMTP implementation backed by `lettre`,
//! and an in-memory test double that records what was sent.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use domain::Email;
use lettre::message::{Mailbox, MultiPart, SinglePart, header::ContentType};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use secrecy::{ExposeSecret, SecretString};

pub use lettre::message::Mailbox as Sender;

/// A rendered email ready to be delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingEmail {
    pub to: Email,
    pub subject: String,
    pub text_body: String,
    pub html_body: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum MailError {
    #[error("invalid email address `{address}`: {reason}")]
    InvalidAddress { address: String, reason: String },
    #[error("failed to build email: {0}")]
    Build(#[from] lettre::error::Error),
    #[error("SMTP delivery failed: {0}")]
    Transport(#[from] lettre::transport::smtp::Error),
    #[error("SMTP delivery timed out after {0:?}")]
    Timeout(Duration),
    #[error("mail delivery disabled for testing")]
    Disabled,
}

#[async_trait]
pub trait Mailer: Send + Sync + 'static {
    async fn send(&self, email: OutgoingEmail) -> Result<(), MailError>;
}

/// How to secure the SMTP connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpSecurity {
    /// Plain text. Only for local catchers such as Mailpit.
    None,
    /// Upgrade with STARTTLS (usually port 587). Fails if the server doesn't offer it.
    StartTls,
    /// Implicit TLS from the first byte (usually port 465).
    Tls,
}

impl std::str::FromStr for SmtpSecurity {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "none" => Ok(Self::None),
            "starttls" => Ok(Self::StartTls),
            "tls" => Ok(Self::Tls),
            other => Err(format!(
                "unknown SMTP security `{other}`; expected none, starttls or tls"
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SmtpSettings {
    pub host: String,
    pub port: u16,
    pub security: SmtpSecurity,
    pub username: Option<String>,
    pub password: Option<SecretString>,
    pub from: Mailbox,
    /// Per-command SMTP timeout.
    pub timeout: Duration,
}

/// Delivers mail over SMTP with a pooled, async `lettre` transport.
#[derive(Clone)]
pub struct SmtpMailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    /// Upper bound on a whole delivery (connect + handshake + DATA).
    deadline: Duration,
}

impl std::fmt::Debug for SmtpMailer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SmtpMailer")
            .field("from", &self.from.to_string())
            .finish_non_exhaustive()
    }
}

impl SmtpMailer {
    /// Builds the pooled transport. Must be called from within a Tokio runtime.
    pub fn new(settings: SmtpSettings) -> Result<Self, MailError> {
        let builder = match settings.security {
            SmtpSecurity::None => {
                AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(settings.host.as_str())
            }
            SmtpSecurity::StartTls => {
                AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&settings.host)?
            }
            SmtpSecurity::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(&settings.host)?,
        };
        let mut builder = builder.port(settings.port).timeout(Some(settings.timeout));
        if let (Some(username), Some(password)) = (settings.username, settings.password) {
            builder = builder.credentials(Credentials::new(
                username,
                password.expose_secret().to_owned(),
            ));
        }
        Ok(Self {
            transport: builder.build(),
            from: settings.from,
            deadline: settings.timeout.saturating_mul(3),
        })
    }

    fn build_message(&self, email: OutgoingEmail) -> Result<Message, MailError> {
        let to: Mailbox =
            email
                .to
                .as_str()
                .parse()
                .map_err(
                    |e: lettre::address::AddressError| MailError::InvalidAddress {
                        address: email.to.to_string(),
                        reason: e.to_string(),
                    },
                )?;
        let builder = Message::builder()
            .from(self.from.clone())
            .to(to)
            .subject(email.subject);
        let message = match email.html_body {
            Some(html) => {
                builder.multipart(MultiPart::alternative_plain_html(email.text_body, html))?
            }
            None => builder.singlepart(
                SinglePart::builder()
                    .header(ContentType::TEXT_PLAIN)
                    .body(email.text_body),
            )?,
        };
        Ok(message)
    }
}

#[async_trait]
impl Mailer for SmtpMailer {
    async fn send(&self, email: OutgoingEmail) -> Result<(), MailError> {
        let message = self.build_message(email)?;
        tokio::time::timeout(self.deadline, self.transport.send(message))
            .await
            .map_err(|_| MailError::Timeout(self.deadline))??;
        Ok(())
    }
}

/// Test double that records every email instead of sending it.
#[derive(Debug, Clone, Default)]
pub struct InMemoryMailer {
    sent: Arc<Mutex<Vec<OutgoingEmail>>>,
    fail: bool,
}

impl InMemoryMailer {
    pub fn new() -> Self {
        Self::default()
    }

    /// A mailer whose every delivery fails, for exercising error paths.
    pub fn failing() -> Self {
        Self {
            fail: true,
            ..Self::default()
        }
    }

    /// Snapshot of all emails "sent" so far, oldest first.
    pub fn sent(&self) -> Vec<OutgoingEmail> {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl Mailer for InMemoryMailer {
    async fn send(&self, email: OutgoingEmail) -> Result<(), MailError> {
        if self.fail {
            return Err(MailError::Disabled);
        }
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(email);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn email() -> OutgoingEmail {
        OutgoingEmail {
            to: Email::parse("someone@example.com").unwrap(),
            subject: "Hi".into(),
            text_body: "Hello".into(),
            html_body: Some("<p>Hello</p>".into()),
        }
    }

    #[tokio::test]
    async fn in_memory_mailer_records_messages() {
        let mailer = InMemoryMailer::new();
        mailer.send(email()).await.unwrap();
        assert_eq!(mailer.sent(), vec![email()]);
    }

    #[tokio::test]
    async fn failing_mailer_records_nothing() {
        let mailer = InMemoryMailer::failing();
        assert!(mailer.send(email()).await.is_err());
        assert_eq!(mailer.sent(), Vec::<OutgoingEmail>::new());
    }

    // The pooled transport spawns a cleanup task, so it needs a runtime.
    #[tokio::test]
    async fn smtp_mailer_builds_multipart_message() {
        let mailer = SmtpMailer::new(SmtpSettings {
            host: "localhost".into(),
            port: 1025,
            security: SmtpSecurity::None,
            username: None,
            password: None,
            from: "CollabSeal <no-reply@example.com>".parse().unwrap(),
            timeout: Duration::from_secs(5),
        })
        .unwrap();
        let raw = String::from_utf8(mailer.build_message(email()).unwrap().formatted()).unwrap();
        assert!(raw.contains("To: someone@example.com"));
        assert!(raw.contains("multipart/alternative"));
    }

    #[test]
    fn parses_smtp_security() {
        assert_eq!("STARTTLS".parse(), Ok(SmtpSecurity::StartTls));
        assert!("ssl".parse::<SmtpSecurity>().is_err());
    }
}
