use clap::{Parser, Subcommand, ValueEnum};
use macro_entrypoint::MacroEntrypoint;
use macro_env::Environment;
use macro_env_var::env_vars;
use source_items::status::Status;
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions, Connection};
use std::str::FromStr;
use std::time::{Duration, Instant};
use tracing::Instrument;

env_vars! {
    struct DatabaseUrl;
}

/// Backfill or audit the source_items projection (docs/runbooks/source-items.md).
#[derive(Parser)]
struct Args {
    /// The server `DATABASE_URL` must reach. Checked before anything else runs, so a URL that
    /// points elsewhere fails instead of running there.
    #[arg(long, value_enum, default_value_t = Server::Primary)]
    on: Server,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Server {
    Primary,
    Replica,
}

impl Server {
    fn name(self) -> &'static str {
        match self {
            Server::Primary => "primary",
            Server::Replica => "replica",
        }
    }
}

#[derive(Clone, Copy, Subcommand)]
enum Command {
    /// Print the projection's state and the runbook's preconditions. Reads only the catalog and
    /// the control row.
    Status,
    /// Fill rows for items that predate the triggers. Safe to stop and rerun. Primary only.
    Backfill,
    /// Count rows that differ from what the inputs imply, in one read-only snapshot.
    Audit,
}

/// Names the session in `pg_stat_activity`, so an operator can find and cancel it.
const APPLICATION_NAME: &str = "source_items";

/// As long as the pool waits to connect: a server that does not answer fails the run instead of
/// holding a runner until the job times out.
const FIRST_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let args = Args::parse();
    // An operator's tool, read by a person in a terminal or a job log: readable lines, and no
    // export unless OTEL_EXPORTER_OTLP_ENDPOINT asks for it, whichever database it targets.
    MacroEntrypoint::new(Environment::Local).init();
    if args.on == Server::Replica && matches!(args.command, Command::Backfill) {
        return Err(rootcause::report!(
            "the backfill writes, so it runs only on the primary"
        ));
    }
    let url = DatabaseUrl::new()?;
    let pool = connect(url.as_ref(), args.on).await?;
    println!("Connected to the {}.", args.on.name());

    let command = match args.command {
        Command::Status => "status",
        Command::Backfill => "backfill",
        Command::Audit => "audit",
    };
    let span = tracing::info_span!("source_items.run", command, server = args.on.name());
    run(&pool, args.command, args.on).instrument(span).await
}

/// One connection, checked to be on the server `--on` names: first once, to fail with a clear
/// error, then whenever the pool opens it, so a connection that drops and reopens elsewhere
/// fails instead of running there.
async fn connect(url: &str, on: Server) -> Result<PgPool, rootcause::Report> {
    let options = PgConnectOptions::from_str(url)?
        .application_name(APPLICATION_NAME)
        // sqlx would log the audit's whole statement as slow; the run prints its timing.
        .disable_statement_logging();
    // Dropping the future on timeout drops the connection with it.
    let check = async {
        let mut first = options.connect().await?;
        let in_recovery = source_items::status::in_recovery(&mut first).await?;
        first.close().await?;
        Ok::<_, sqlx::Error>(in_recovery)
    };
    let reached = server(
        tokio::time::timeout(FIRST_CONNECT_TIMEOUT, check)
            .await
            .map_err(|_| {
                rootcause::report!("DATABASE_URL did not answer within {FIRST_CONNECT_TIMEOUT:?}")
            })??,
    );
    if reached != on {
        return Err(rootcause::report!(
            "DATABASE_URL reaches a {}, not the {} --on names",
            reached.name(),
            on.name()
        ));
    }
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .after_connect(move |conn, _| {
            Box::pin(async move {
                let reached = server(source_items::status::in_recovery(&mut *conn).await?);
                if reached != on {
                    return Err(sqlx::Error::Configuration(
                        format!(
                            "DATABASE_URL reaches a {}, not the {} --on names",
                            reached.name(),
                            on.name()
                        )
                        .into(),
                    ));
                }
                // The audit is one statement that runs for minutes; bound it explicitly rather
                // than by whatever the role's default is.
                sqlx::query!("SET statement_timeout = '1h'")
                    .execute(&mut *conn)
                    .await?;
                // A killed run (a cancelled job) ends its query within seconds: the server
                // checks the client is still there instead of finishing the statement first.
                sqlx::query!("SET client_connection_check_interval = '10s'")
                    .execute(&mut *conn)
                    .await?;
                Ok(())
            })
        })
        .connect_with(options)
        .await?;
    Ok(pool)
}

async fn run(pool: &PgPool, command: Command, on: Server) -> Result<(), rootcause::Report> {
    let started = Instant::now();
    match command {
        Command::Status => {
            let status = source_items::status::read(pool).await?;
            print_status(&status);
        }
        Command::Backfill => {
            let backfill = source_items::backfill::run(pool).await?;
            println!(
                "Backfilled {} item keys in {:.0?}.",
                backfill.items,
                started.elapsed()
            );
            if !backfill.readable {
                return Err(rootcause::report!(
                    "maintenance was off or turned on again during the backfill, so reads will \
                     not trust the table: install the triggers and run the backfill again"
                ));
            }
            println!(
                "WAL position at the end: {}. Audit a replica once its status shows it replayed \
                 past this.",
                or_unknown(source_items::status::wal_position(pool).await?)
            );
            println!("Reads may now trust the table. Run the audit before enabling them.");
        }
        Command::Audit => {
            if on == Server::Replica {
                // The audit's snapshot, taken after this, holds at least what was replayed now.
                println!(
                    "Replayed WAL up to {} before the audit began.",
                    or_unknown(source_items::status::wal_position(pool).await?)
                );
            }
            let mismatches = source_items::audit::run(pool).await?;
            println!(
                "missing_or_wrong={} extra_or_wrong={} ({}, {:.0?})",
                mismatches.missing_or_wrong,
                mismatches.extra_or_wrong,
                on.name(),
                started.elapsed()
            );
            if !mismatches.is_empty() {
                return Err(rootcause::report!("source_items differs from its inputs"));
            }
            println!("source_items matches its inputs on the {}.", on.name());
        }
    }
    Ok(())
}

fn server(in_recovery: bool) -> Server {
    if in_recovery {
        Server::Replica
    } else {
        Server::Primary
    }
}

fn or_unknown(value: Option<String>) -> String {
    value.unwrap_or_else(|| "unknown".into())
}

fn print_status(status: &Status) {
    let or_none = |value: &Option<String>| value.clone().unwrap_or_else(|| "never".into());
    let list = |names: &[String]| {
        if names.is_empty() {
            "none".to_owned()
        } else {
            names.join(", ")
        }
    };
    println!("server_version: {}", status.server_version);
    println!(
        "maintenance: {}/20 triggers enabled, on since {}",
        status.enabled_triggers,
        or_none(&status.maintained_since)
    );
    println!("backfilled_at: {}", or_none(&status.backfilled_at));
    println!(
        "reads may trust the table (source_items_exact): {}",
        status.exact
    );
    println!(
        "missing or invalid read indexes: {}",
        list(&status.unusable_indexes)
    );
    println!("logical replication slots: {}", list(&status.logical_slots));
    println!(
        "estimated items to backfill: {}; source_items: about {} rows, {}",
        status.items_estimate, status.rows_estimate, status.table_size
    );
    println!(
        "statement_timeout (this session): {}",
        status.statement_timeout
    );
    if !status.in_recovery {
        println!("WAL position: {}", or_unknown(status.wal_lsn.clone()));
    }
    if status.in_recovery {
        println!(
            "replica: replayed WAL up to {}; the last transaction it replayed committed {} ago \
             (this grows while the primary is idle too); hot_standby_feedback {}, \
             max_standby_streaming_delay {}",
            or_unknown(status.wal_lsn.clone()),
            or_unknown(status.last_replayed_commit_age.clone()),
            status.hot_standby_feedback,
            status.max_standby_streaming_delay
        );
        // A replica's slots and triggers are not the ones the backfill depends on.
        return;
    }

    let mut blockers = Vec::new();
    if status.enabled_triggers != 20 || status.maintained_since.is_none() {
        blockers.push("maintenance is not fully on (runbook step 2)");
    }
    if !status.unusable_indexes.is_empty() {
        blockers.push("a read index is missing or invalid (runbook step 1)");
    }
    if !status.logical_slots.is_empty() {
        blockers.push("a logical replication slot exists (runbook: Before you start)");
    }
    if blockers.is_empty() {
        println!("Backfill preconditions: met.");
    } else {
        println!("Backfill preconditions: not met:");
        for blocker in blockers {
            println!("- {blocker}");
        }
    }
}
