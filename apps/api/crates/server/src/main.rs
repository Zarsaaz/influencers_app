use std::io::{Read as _, Write as _};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::Context as _;
use secrecy::ExposeSecret as _;
use server::admin::{CreateAdminArgs, CreateAdminOutcome};
use server::config::Config;
use server::crypto::TokenCipher;
use server::emails::preview::{self, PreviewArgs};
use server::platform::cli::PlatformAdminHashArgs;
use server::seed::SeedOptions;

/// `server` serves the API; `server create-admin --email <e> --password <p>` creates
/// (or resets) an admin account and exits; `server seed-demo` adds the demo data
/// (development, or a demo deployment with `ALLOW_MOCK_PROVIDERS=true`); `server platform-admin-hash --email <e> --password <p>` prints
/// the owner console's env lines (no config, database or Redis needed);
/// `server migrate` applies pending database migrations and exits (production runs it
/// once before the API starts); `server email-preview [--to <address>]` sends one of
/// every email with sample data through SMTP, for review in Mailpit (development only).
/// The hidden `server healthcheck` is the container
/// HEALTHCHECK: exit 0 when the local API answers `/health/live`, 1 otherwise.
#[tokio::main]
async fn main() -> ExitCode {
    // Must happen before anything reads the environment (including RUST_LOG).
    let dotenv = match server::load_dotenv() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };

    let mut args = std::env::args().skip(1);
    let command = match args.next().as_deref() {
        None => Command::Serve,
        Some("create-admin") => match CreateAdminArgs::parse(args) {
            Ok(args) => Command::CreateAdmin(args),
            Err(usage) => {
                eprintln!("error: {usage}");
                return ExitCode::from(2);
            }
        },
        Some("platform-admin-hash") => {
            return match PlatformAdminHashArgs::parse(args) {
                Ok(args) => platform_admin_hash(&args),
                Err(usage) => {
                    eprintln!("error: {usage}");
                    ExitCode::from(2)
                }
            };
        }
        Some("seed-demo") => {
            if let Some(extra) = args.next() {
                eprintln!("error: unknown argument `{extra}`\nusage: server seed-demo");
                return ExitCode::from(2);
            }
            Command::SeedDemo
        }
        Some("email-preview") => match PreviewArgs::parse(args) {
            Ok(args) => Command::EmailPreview(args),
            Err(usage) => {
                eprintln!("error: {usage}");
                return ExitCode::from(2);
            }
        },
        Some("migrate") => {
            if let Some(extra) = args.next() {
                eprintln!("error: unknown argument `{extra}`\nusage: server migrate");
                return ExitCode::from(2);
            }
            Command::Migrate
        }
        Some("healthcheck") => {
            let bind = std::env::var("API_BIND_ADDR").ok();
            return match probe_live(healthcheck_addr(bind.as_deref())) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("unhealthy: {error:#}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(other) => {
            eprintln!(
                "error: unknown command `{other}`; expected no command, `create-admin`, `seed-demo`, `migrate`, `email-preview` or `platform-admin-hash`"
            );
            return ExitCode::from(2);
        }
    };

    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };

    server::telemetry::init(config.app_env);
    if let Some(path) = dotenv {
        tracing::debug!(path = %path.display(), "loaded environment from file");
    }

    let result = match command {
        Command::Serve => server::run(config).await,
        Command::CreateAdmin(args) => create_admin(config, args).await,
        Command::SeedDemo => seed_demo(config).await,
        Command::Migrate => migrate(&config).await,
        Command::EmailPreview(args) => email_preview(&config, &args).await,
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = format!("{error:#}"), "fatal error");
            ExitCode::FAILURE
        }
    }
}

enum Command {
    Serve,
    CreateAdmin(CreateAdminArgs),
    SeedDemo,
    Migrate,
    EmailPreview(PreviewArgs),
}

/// Applies every pending migration on one dedicated connection, whatever
/// `RUN_MIGRATIONS` says.
async fn migrate(config: &Config) -> anyhow::Result<()> {
    use sqlx::Connection as _;

    let options = config
        .database
        .connect_options()
        .context("DATABASE_URL is not a valid Postgres URL")?;
    let mut conn = sqlx::PgConnection::connect_with(&options)
        .await
        .context("could not connect to Postgres")?;
    // The API's 10 s statement timeout is for requests: a migration that builds an
    // index on a big table (or waits for the migration lock) may take longer.
    sqlx::query("SET statement_timeout = 0")
        .execute(&mut conn)
        .await
        .context("could not lift the statement timeout")?;
    let result = server::MIGRATOR
        .run(&mut conn)
        .await
        .context("failed to apply database migrations");
    if let Err(error) = conn.close().await {
        tracing::warn!(%error, "could not close the migration connection cleanly");
    }
    result?;
    tracing::info!("database migrations applied");
    writeln!(
        std::io::stdout(),
        "Database is up to date ({} migrations known).",
        server::MIGRATOR.iter().count()
    )?;
    Ok(())
}

/// Default port of `API_BIND_ADDR` (see `Config`).
const DEFAULT_API_PORT: u16 = 8080;
/// The whole probe (connect + request + response) must fit in this.
const HEALTHCHECK_TIMEOUT: Duration = Duration::from_secs(3);

/// Where the local API listens: `API_BIND_ADDR` with an unspecified IP (`0.0.0.0`,
/// `[::]`) replaced by loopback. Unset or unparsable means the default `0.0.0.0:8080`
/// (the API itself would refuse to start with a bad value anyway).
fn healthcheck_addr(bind: Option<&str>) -> SocketAddr {
    let bind = bind
        .and_then(|raw| raw.trim().parse::<SocketAddr>().ok())
        .unwrap_or_else(|| SocketAddr::from((Ipv4Addr::UNSPECIFIED, DEFAULT_API_PORT)));
    let ip = match bind.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, bind.port())
}

/// `GET /health/live` over plain HTTP/1.1 (no curl in the slim runtime image);
/// `Ok` only for a 200. Blocking I/O with timeouts: the process exits right after.
fn probe_live(addr: SocketAddr) -> anyhow::Result<()> {
    let mut stream = TcpStream::connect_timeout(&addr, HEALTHCHECK_TIMEOUT)
        .with_context(|| format!("could not connect to {addr}"))?;
    stream.set_read_timeout(Some(HEALTHCHECK_TIMEOUT))?;
    stream.set_write_timeout(Some(HEALTHCHECK_TIMEOUT))?;
    stream
        .write_all(b"GET /health/live HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .context("could not send the request")?;
    // The status line is all we need; `/health/live` answers a tiny JSON body.
    let mut response = Vec::new();
    stream
        .take(1024)
        .read_to_end(&mut response)
        .context("could not read the response")?;
    let status_line = response
        .split(|&byte| byte == b'\n')
        .next()
        .map(|line| String::from_utf8_lossy(line).trim().to_owned())
        .unwrap_or_default();
    let status = status_line.split_whitespace().nth(1);
    anyhow::ensure!(
        status_line.starts_with("HTTP/1.") && status == Some("200"),
        "GET http://{addr}/health/live answered `{status_line}`"
    );
    Ok(())
}

async fn create_admin(config: Config, args: CreateAdminArgs) -> anyhow::Result<()> {
    let redis = server::state::connect_redis(&config.redis_url)?;
    let sessions = server::auth::SessionStore::new(redis);
    let db = server::connect_and_migrate(&config).await?;
    let outcome =
        server::admin::create_admin_and_revoke(&db, &sessions, &args.email, &args.password).await;
    db.close().await;
    let message = match outcome? {
        (CreateAdminOutcome::Created(id), _) => format!("Admin created (id {id})."),
        (CreateAdminOutcome::Updated(id), revoked) => {
            format!(
                "Admin already existed (id {id}): password reset, email verified, account active; \
                 {revoked} old session(s) signed out."
            )
        }
    };
    writeln!(std::io::stdout(), "{message}")?;
    Ok(())
}

/// Prints `PLATFORM_ADMIN_EMAIL_HASH=…` and `PLATFORM_ADMIN_PASSWORD_HASH='…'`.
fn platform_admin_hash(args: &PlatformAdminHashArgs) -> ExitCode {
    match server::platform::cli::hash(&args.email, &args.password) {
        Ok(hashes) => {
            let printed = write!(std::io::stdout(), "{}", hashes.env_lines());
            eprintln!(
                "Put both lines in the API's environment (production: the secret manager). \
                 Keep the single quotes in .env files: the hash contains `$`."
            );
            if printed.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(2)
        }
    }
}

async fn seed_demo(config: Config) -> anyhow::Result<()> {
    let options = SeedOptions::from_env();
    server::seed::ensure_allowed(&config, &options)?;
    let db = server::connect_and_migrate(&config).await?;
    let cipher = TokenCipher::new(config.token_encryption_key.expose_secret());
    let report = server::seed::run(&db, &cipher, &options).await;
    db.close().await;
    let mut out = std::io::stdout().lock();
    report?.write_table(&mut out, &config.app_url("/signin"))?;
    Ok(())
}

/// Pause between preview emails, so the catcher keeps their order.
const PREVIEW_PAUSE: Duration = Duration::from_millis(300);

/// Sends one of every email, with sample data, through the configured SMTP server
/// (Mailpit in development) so the designs can be reviewed in a real inbox.
async fn email_preview(config: &Config, args: &PreviewArgs) -> anyhow::Result<()> {
    anyhow::ensure!(
        config.app_env.is_development(),
        "email-preview only runs with APP_ENV=development (APP_ENV is {})",
        config.app_env
    );
    let mailer = server::state::smtp_mailer(config)?;
    let product = server::emails::product_name(config);
    let site = config.app_url("");
    let today = domain::calendar::karachi_date(time::OffsetDateTime::now_utc());
    let samples = preview::samples(&args.to, &product, site.trim_end_matches('/'), today);
    let results = preview::send_all(mailer.as_ref(), &samples, PREVIEW_PAUSE).await;
    let via = format!("{}:{}", config.smtp.host, config.smtp.port);
    preview::write_table(
        &mut std::io::stdout().lock(),
        &samples,
        &results,
        &args.to,
        &via,
    )?;
    let failed = results.iter().filter(|result| result.is_err()).count();
    anyhow::ensure!(
        failed == 0,
        "{failed} of {} preview emails could not be sent",
        samples.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    #[test]
    fn healthcheck_targets_the_local_bind_port() {
        let addr = |bind| healthcheck_addr(bind).to_string();
        assert_eq!(addr(None), "127.0.0.1:8080");
        assert_eq!(addr(Some("not an address")), "127.0.0.1:8080");
        assert_eq!(addr(Some(" 0.0.0.0:9000 ")), "127.0.0.1:9000");
        assert_eq!(addr(Some("[::]:8081")), "[::1]:8081");
        assert_eq!(addr(Some("10.1.2.3:8080")), "10.1.2.3:8080");
    }

    /// A one-shot HTTP server answering `response`; returns its address.
    fn serve_once(response: &'static str) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 512];
            let n = stream.read(&mut request).unwrap();
            assert!(request[..n].starts_with(b"GET /health/live HTTP/1.1\r\n"));
            stream.write_all(response.as_bytes()).unwrap();
        });
        addr
    }

    #[test]
    fn healthcheck_needs_a_200() {
        let ok = serve_once(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 15\r\n\r\n{\"status\":\"ok\"}",
        );
        probe_live(ok).unwrap();

        let unavailable =
            serve_once("HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\n\r\n");
        let err = probe_live(unavailable).unwrap_err().to_string();
        assert!(err.contains("503 Service Unavailable"), "{err}");

        let garbage = serve_once("SSH-2.0-OpenSSH_9.6 200\r\n");
        assert!(probe_live(garbage).is_err());
    }

    #[test]
    fn healthcheck_fails_when_nothing_listens() {
        let closed = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let err = probe_live(closed).unwrap_err().to_string();
        assert!(err.contains("could not connect"), "{err}");
    }
}
