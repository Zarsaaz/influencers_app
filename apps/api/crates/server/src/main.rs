use std::io::Write as _;
use std::process::ExitCode;

use secrecy::ExposeSecret as _;
use server::admin::{CreateAdminArgs, CreateAdminOutcome};
use server::config::Config;
use server::crypto::TokenCipher;
use server::platform::cli::PlatformAdminHashArgs;
use server::seed::SeedOptions;

/// `server` serves the API; `server create-admin --email <e> --password <p>` creates
/// (or resets) an admin account and exits; `server seed-demo` adds the demo data
/// (development only); `server platform-admin-hash --email <e> --password <p>` prints
/// the owner console's env lines (no config, database or Redis needed).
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
        Some(other) => {
            eprintln!(
                "error: unknown command `{other}`; expected no command, `create-admin`, `seed-demo` or `platform-admin-hash`"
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
    server::seed::ensure_allowed(&config)?;
    let db = server::connect_and_migrate(&config).await?;
    let cipher = TokenCipher::new(config.token_encryption_key.expose_secret());
    let report = server::seed::run(&db, &cipher, &SeedOptions::from_env()).await;
    db.close().await;
    let mut out = std::io::stdout().lock();
    report?.write_table(&mut out, &config.app_url("/signin"))?;
    Ok(())
}
