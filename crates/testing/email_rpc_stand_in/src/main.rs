//! Serves the email service's internal gRPC API on a local stack's network
//! for the suggestions bench: recent mail from persona files, everything
//! else forwarded to the real email service. See the crate's `AGENTS.md`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use clap::Parser;
use email_rpc_stand_in::{PersonaMail, ServedReads, Upstream};
use email_service_rpc::client::EmailRpcClient;
use macro_rpc::server::{ServerBuilder, ServerSettings};
use macro_rpc::tls::InternalRpcCredentials;
use rootcause::Report;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

/// The leaf the stand-in serves with: callers expect the email service.
const SERVED_AS: &str = "email-service";

#[derive(Parser)]
#[command(about = "The email service's internal gRPC API, with recent mail from persona files.")]
struct Arguments {
    /// Address to listen on.
    #[arg(long, default_value = "0.0.0.0:8448")]
    listen: String,
    /// Holds `reads.json` and the persona files under `inbox/`, `window/`
    /// and `sent/`.
    #[arg(long)]
    mailboxes: PathBuf,
    /// A stack's internal-RPC leaves, one directory per service
    /// (`infra/local/generated/<instance>/internal-rpc`).
    #[arg(long)]
    certificates: PathBuf,
    /// The CA the leaves chain to.
    #[arg(long)]
    ca_bundle: PathBuf,
    /// The real email service's internal gRPC URL.
    #[arg(long, default_value = "https://email-service:8448")]
    upstream_url: String,
    /// The identity the real email service's certificate names.
    #[arg(long, default_value = "spiffe://macro.com/local/email-service")]
    upstream_identity: String,
}

fn credentials(arguments: &Arguments, service: &str) -> Result<InternalRpcCredentials, Report> {
    let directory = arguments.certificates.join(service);
    Ok(InternalRpcCredentials {
        certificate_pem: read(&directory.join("certificate.pem"))?,
        private_key_pem: read(&directory.join("private-key.pem"))?.into(),
        ca_bundle_pem: read(&arguments.ca_bundle)?,
    })
}

fn read(path: &Path) -> Result<String, Report> {
    std::fs::read_to_string(path)
        .map_err(|error| rootcause::report!("reading {}: {error}", path.display()))
}

fn upstream_as(arguments: &Arguments, service: &str) -> Result<EmailRpcClient, Report> {
    let credentials = credentials(arguments, service)?;
    Ok(EmailRpcClient::new(&macro_rpc::client::Endpoint {
        url: arguments.upstream_url.clone(),
        credentials: macro_rpc::client::Credentials::CaSigned {
            ca_bundle_pem: credentials.ca_bundle_pem,
            certificate_pem: credentials.certificate_pem,
            key_pem: credentials.private_key_pem,
            server_identity: arguments.upstream_identity.clone(),
        },
        connect_timeout: std::time::Duration::from_secs(5),
    })?)
}

#[tokio::main]
async fn main() -> Result<(), Report> {
    let arguments = Arguments::parse();
    let reads: ServedReads = serde_json::from_str(&read(&arguments.mailboxes.join("reads.json"))?)?;
    let upstream = || -> Result<Upstream, Report> {
        Ok(Upstream {
            as_harness: upstream_as(&arguments, "agent-harness-service")?,
            as_authentication: upstream_as(&arguments, "authentication-service")?,
            as_email: upstream_as(&arguments, SERVED_AS)?,
        })
    };
    let recent = Arc::new(PersonaMail {
        directory: arguments.mailboxes.clone(),
        reads,
        upstream: upstream()?,
    });
    let forwarded = Arc::new(upstream()?);

    let served_as = credentials(&arguments, SERVED_AS)?;
    let tls = macro_rpc::tls::server_config(
        &served_as.ca_bundle_pem,
        &served_as.certificate_pem,
        &served_as.private_key_pem,
    )?;
    let server = email_service_rpc::server::add_services(
        ServerBuilder::new(ServerSettings::default()),
        recent,
        Arc::clone(&forwarded),
        Arc::clone(&forwarded),
        forwarded,
    )
    .build()
    .await?;
    let listener = tokio::net::TcpListener::bind(&arguments.listen).await?;
    println!(
        "email RPC stand-in: listening on {}, forwarding to {}",
        listener.local_addr()?,
        arguments.upstream_url
    );

    // Runs until the container is removed.
    let tasks = TaskTracker::new();
    server
        .serve_tls(listener, Arc::new(tls), tasks, CancellationToken::new())
        .await;
    Ok(())
}
