use std::io::Write as _;
use std::process::ExitCode;

use server::admin::{CreateAdminArgs, CreateAdminOutcome};
use server::config::Config;

/// `server` serves the API; `server create-admin --email <e> --password <p>` creates
/// (or resets) an admin account and exits.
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
        Some(other) => {
            eprintln!("error: unknown command `{other}`; expected no command or `create-admin`");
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
}

async fn create_admin(config: Config, args: CreateAdminArgs) -> anyhow::Result<()> {
    let db = server::connect_and_migrate(&config).await?;
    let outcome = server::admin::create_admin(&db, &args.email, &args.password).await;
    db.close().await;
    let message = match outcome? {
        CreateAdminOutcome::Created(id) => format!("Admin created (id {id})."),
        CreateAdminOutcome::Updated(id) => {
            format!(
                "Admin already existed (id {id}): password reset, email verified, account active."
            )
        }
    };
    writeln!(std::io::stdout(), "{message}")?;
    Ok(())
}
