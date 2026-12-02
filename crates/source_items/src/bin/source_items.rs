use clap::{Parser, Subcommand, ValueEnum};
use macro_env_var::env_vars;
use source_items::status::Status;
use sqlx::postgres::PgConnectOptions;
use std::str::FromStr;
use std::time::Instant;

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

#[derive(Subcommand)]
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

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let args = Args::parse();
    macro_entrypoint::MacroEntrypoint::default().init();
    if args.on == Server::Replica && matches!(args.command, Command::Backfill) {
        return Err(rootcause::report!(
            "the backfill writes, so it runs only on the primary"
        ));
    }
    let url = DatabaseUrl::new()?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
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
        .connect_with(PgConnectOptions::from_str(url.as_ref())?.application_name(APPLICATION_NAME))
        .await?;

    let in_recovery = source_items::status::in_recovery(&pool).await?;
    let reached = if in_recovery { "replica" } else { "primary" };
    let expected = match args.on {
        Server::Primary => "primary",
        Server::Replica => "replica",
    };
    if reached != expected {
        return Err(rootcause::report!(
            "DATABASE_URL reaches a {reached}, not the {expected} --on names"
        ));
    }
    println!("Connected to the {reached}.");

    let started = Instant::now();
    match args.command {
        Command::Status => {
            let status = source_items::status::read(&pool).await?;
            print_status(&status);
        }
        Command::Backfill => {
            let backfill = source_items::backfill::run(&pool).await?;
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
            println!("Reads may now trust the table. Run the audit before enabling them.");
        }
        Command::Audit => {
            let mismatches = source_items::audit::run(&pool).await?;
            println!(
                "missing_or_wrong={} extra_or_wrong={} ({reached}, {:.0?})",
                mismatches.missing_or_wrong,
                mismatches.extra_or_wrong,
                started.elapsed()
            );
            if !mismatches.is_empty() {
                return Err(rootcause::report!("source_items differs from its inputs"));
            }
            println!("source_items matches its inputs on the {reached}.");
        }
    }
    Ok(())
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
    if status.in_recovery {
        println!(
            "replica: replay lag {}, hot_standby_feedback {}, max_standby_streaming_delay {}",
            status
                .replay_lag
                .clone()
                .unwrap_or_else(|| "unknown".into()),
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
