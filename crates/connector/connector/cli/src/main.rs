//! `connector-migrate`: re-seals Macro Connect's grants into the connector
//! service's store. Dry run by default (reads and decrypts, writes nothing,
//! prints counts per app and outcome); `--apply` writes. See `README.md`.
//!
//! The job is `migrate::migrate` over the store's ports and a reader of
//! Connect's rows (`old::OldStore`); `main` only wires production adapters.

mod clients;
mod migrate;
mod old;
mod old_seal;
mod pg_source;

#[cfg(test)]
mod fixtures;

use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::Arc;

use crate::migrate::{Options, Ports, Report, migrate};
use crate::old_seal::OldSeal;
use crate::pg_source::PgOldStore;
use clap::Parser;
use connector_outbound::postgres::{MIGRATOR, PgClientRegistry, PgConnectionRepo};
use connector_outbound::seal::AesSealer;
use connector_outbound::secrets::{AwsSecrets, DEFAULT_TTL};
use connector_outbound::vault::KmsVault;
use macro_entrypoint::MacroEntrypoint;
use macro_env_var::env_vars;
use macro_kms::{AwsKms, KmsKeyId};
use service_urls::{ConnectorLegacyPublicUrl, ConnectorPublicUrl};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

env_vars! {
    /// Macro Connect's database (a snapshot copy), opened read-only.
    struct ConnectDatabaseUrl;
    /// The connector service's database.
    struct ConnectorDatabaseUrl;
    /// The KMS key the connector service's vault seals under.
    struct ConnectorKmsKeyId;
    /// The connector service's Secrets Manager secret IDs, a JSON array (as
    /// the service reads them).
    struct ConnectorSecretIds;
}

/// Connections per pool: the job is sequential.
const POOL_SIZE: u32 = 2;

#[derive(Parser, Debug)]
#[command(about = "Re-seal Macro Connect's grants into the connector service's store")]
struct Args {
    /// The Connect customer whose grants move (Macro's customer ID).
    #[arg(long)]
    customer: Uuid,
    /// An issuer whose DCR clients authenticate with client_secret_post
    /// (repeat); every other confidential DCR client uses Basic.
    #[arg(long = "client-secret-post-issuer")]
    client_secret_post_issuers: Vec<String>,
    /// Write. Without it nothing is sealed or stored.
    #[arg(long)]
    apply: bool,
}

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let entrypoint = MacroEntrypoint::default().init();
    let result = run(Args::parse()).await;
    entrypoint.shutdown();
    result
}

async fn run(args: Args) -> Result<(), rootcause::Report> {
    let aws = macro_aws_config::get_macro_aws_config().await;
    let kms = AwsKms::new(&aws);

    let old = PgConnectOptions::from_str(ConnectDatabaseUrl::new()?.as_ref())?
        .options([("default_transaction_read_only", "on")]);
    let old = PgPoolOptions::new()
        .max_connections(POOL_SIZE)
        .connect_with(old)
        .await?;
    let new = PgPoolOptions::new()
        .max_connections(POOL_SIZE)
        .connect(ConnectorDatabaseUrl::new()?.as_ref())
        .await?;
    if args.apply {
        MIGRATOR.run(&new).await?;
    }

    let secret_ids: Vec<String> = serde_json::from_str(ConnectorSecretIds::new()?.as_ref())?;
    let secrets = Arc::new(AwsSecrets::new(&aws, secret_ids, DEFAULT_TTL));
    secrets.load().await?;
    let sealer = Arc::new(AesSealer::new(&secrets.service().await?.sealer)?);
    let registry = Arc::new(PgClientRegistry::new(new.clone(), sealer));
    let key = KmsKeyId::new(ConnectorKmsKeyId::new()?.as_ref().to_owned())?;
    let ports = Ports {
        vault: Arc::new(KmsVault::new(kms.clone(), key)),
        connections: Arc::new(PgConnectionRepo::new(new)),
        secrets,
        clients: registry.clone(),
        client_import: registry,
    };

    let labels = connector_defs::definitions()?
        .into_iter()
        .map(|d| (d.id, d.name))
        .collect();
    let opts = Options {
        customer: args.customer,
        apps: connector_defs::connect_apps()?,
        labels,
        // The origins the service serves Connect's metadata documents on.
        cimd_origins: vec![
            ConnectorPublicUrl::new()?.parse_url()?,
            ConnectorLegacyPublicUrl::new()?.parse_url()?,
        ],
        client_secret_post_issuers: args.client_secret_post_issuers.into_iter().collect(),
        apply: args.apply,
    };
    let report = migrate(&PgOldStore::new(old), &OldSeal::new(kms), &ports, &opts).await?;
    print_report(&report, args.apply);
    Ok(())
}

/// Counts and connection IDs only: never a user ID or a token.
fn print_report(report: &Report, apply: bool) {
    println!(
        "{} ({} rows)",
        if apply {
            "APPLIED"
        } else {
            "DRY RUN: nothing written"
        },
        report.rows.len()
    );
    println!("\nby app and outcome:");
    for ((app, outcome), n) in report.counts() {
        println!("  {app:<28} {outcome:<28} {n}");
    }
    println!("\ntotals:");
    for (outcome, n) in report.totals() {
        println!("  {outcome:<28} {n}");
    }
    println!(
        "\nDCR clients: {} {}, {} already present",
        report.clients_carried,
        if apply { "carried" } else { "to carry" },
        report.clients_present
    );
    if let Some(partition) = &report.cimd_partition {
        println!(
            "\nCIMD partition the service must serve (CONNECTOR_CIMD_PARTITIONS): {partition}"
        );
    }
    let refused: BTreeMap<_, _> = report
        .rows
        .iter()
        .filter(|r| r.outcome.is_refusal())
        .map(|r| (r.old_connection, (r.app_id.as_str(), r.outcome)))
        .collect();
    if !refused.is_empty() {
        println!("\nrefused (Connect connection ID, app, reason):");
        for (id, (app, outcome)) in refused {
            println!("  {id} {app} {outcome}");
        }
    }
}
