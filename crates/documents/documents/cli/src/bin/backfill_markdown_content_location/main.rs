//! CLI for markdown document content lifecycle backfill.

use std::io::{self, IsTerminal as _};
use std::process::ExitCode;

use anyhow::Context as _;
use clap::Parser;
use documents_core::markdown_backfill::{
    MarkdownBackfillCandidate, MarkdownBackfillService, MarkdownObjectReadError,
    MarkdownObjectReader,
};
use documents_core::models::DocumentError;
use documents_core::notion_markdown::NotionMarkdown;
use documents_core::ports::markdown::{
    MarkdownInitializationOptions, MarkdownInitializationPort, MarkdownSnapshot,
};
use documents_outbound::clients::{LexicalDocuments, SyncServiceDocuments};
use documents_outbound::markdown_init::LexicalSyncMarkdownInitializer;
use documents_outbound::pg_document_repo::PgMarkdownBackfillRepo;
use documents_outbound::s3_markdown_source::S3MarkdownObjectReader;
use lexical_client::LexicalClient;
use sqlx::postgres::PgPoolOptions;
use sync_service_client::SyncServiceClient;
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _, filter::filter_fn, layer::SubscriberExt as _,
    util::SubscriberInitExt as _,
};

mod inbound;
mod target;

use inbound::{Cli, Outcome};
use target::Target;

fn subscriber(operator_filter: EnvFilter) -> impl Subscriber + Send + Sync {
    // The SDK may record response bodies. Apply this independent filter
    // even when RUST_LOG names SDK crates or individual call sites.
    let allow_target = filter_fn(|metadata| !metadata.target().starts_with("aws_"));
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(io::stderr)
            .with_filter(operator_filter)
            .with_filter(allow_target),
    )
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let operator_filter = EnvFilter::builder()
        .with_default_directive(tracing::Level::INFO.into())
        .from_env_lossy();
    subscriber(operator_filter).init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            eprintln!("Backfill failed: {error:#}");
            Outcome::Failed.into()
        }
    }
}

async fn run(cli: Cli) -> anyhow::Result<Outcome> {
    let options = cli.options();
    let target = Target::new(cli.env);
    let stdin = io::stdin();
    let stderr = io::stderr();
    let interactive = stdin.is_terminal() && stderr.is_terminal();
    if let Err(error) = cli.preflight(interactive, std::env::vars_os().map(|(key, _)| key)) {
        eprintln!("Backfill refused: {error}");
        return Ok(Outcome::Refused);
    }

    let aws = match target::aws_config().await? {
        Some(aws) => aws,
        None => {
            eprintln!("Backfill refused: AWS endpoint overrides are unsupported");
            return Ok(Outcome::Refused);
        }
    };
    let secrets = aws_sdk_secretsmanager::Client::new(&aws);
    let database_url = target::secret(&secrets, target.database_secret).await?;
    let db_options = match target.database_options(&database_url) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("Backfill refused: {error}");
            return Ok(Outcome::Refused);
        }
    };

    if cli.needs_confirmation() {
        let confirmed = inbound::confirm(
            stdin.lock(),
            stderr.lock(),
            &target,
            db_options.get_host(),
            options.initialize_missing,
        );
        if !confirmed {
            eprintln!("Backfill refused: confirmation was not received");
            return Ok(Outcome::Refused);
        }
    }

    if !options.apply {
        tracing::info!("dry run: pass --apply to write changes");
    }
    tracing::info!(
        env = %target.environment,
        database = db_options.get_host(),
        sync = %target.sync,
        apply = options.apply,
        initialize_missing = options.initialize_missing,
        "starting markdown content-location backfill"
    );
    let sync_key = target::secret(&secrets, target.sync_secret).await?;
    let sync = SyncServiceDocuments::new(SyncServiceClient::new_without_redirects(
        sync_key,
        target.sync.to_string(),
    ));

    let object_reader = if options.initialize_missing {
        OptionalMarkdownObjectReader::Enabled(S3MarkdownObjectReader::new(
            target.bucket.to_owned(),
            aws_sdk_s3::Client::new(&aws),
        ))
    } else {
        OptionalMarkdownObjectReader::Disabled
    };

    let initializer = if options.apply && options.initialize_missing {
        let lexical_key = target::secret(&secrets, target.lexical_secret).await?;
        OptionalMarkdownInitializer::Enabled(LexicalSyncMarkdownInitializer::new(
            LexicalDocuments::new(LexicalClient::new_without_redirects(
                lexical_key,
                target.lexical.to_string(),
            )),
            sync.clone(),
        ))
    } else {
        OptionalMarkdownInitializer::Disabled
    };

    let db = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(db_options)
        .await
        .context("failed to connect to postgres")?;

    let apply = options.apply;
    let service = MarkdownBackfillService::new(
        PgMarkdownBackfillRepo::new(db),
        sync,
        object_reader,
        initializer,
    );
    let report = service.run(options).await?;
    inbound::write_summary(io::stdout().lock(), &report, apply)?;
    Ok(Outcome::Success)
}

#[derive(Clone)]
enum OptionalMarkdownObjectReader {
    Disabled,
    Enabled(S3MarkdownObjectReader),
}

impl MarkdownObjectReader for OptionalMarkdownObjectReader {
    async fn read_markdown(
        &self,
        candidate: &MarkdownBackfillCandidate,
    ) -> Result<String, MarkdownObjectReadError> {
        match self {
            Self::Disabled => Err(MarkdownObjectReadError::Read {
                key: "<disabled>".to_string(),
                error: "markdown object reader disabled".to_string(),
            }),
            Self::Enabled(reader) => reader.read_markdown(candidate).await,
        }
    }
}

#[derive(Clone)]
enum OptionalMarkdownInitializer {
    Disabled,
    Enabled(LexicalSyncMarkdownInitializer),
}

impl MarkdownInitializationPort for OptionalMarkdownInitializer {
    async fn initialize_existing_markdown(
        &self,
        document_id: &str,
        markdown: &str,
        options: MarkdownInitializationOptions,
    ) -> Result<Vec<u8>, DocumentError> {
        match self {
            Self::Disabled => Err(DocumentError::Internal(anyhow::anyhow!(
                "markdown initializer disabled"
            ))),
            Self::Enabled(initializer) => {
                initializer
                    .initialize_existing_markdown(document_id, markdown, options)
                    .await
            }
        }
    }

    async fn initialize_existing_notion(
        &self,
        _document_id: &str,
        _notion: &NotionMarkdown,
    ) -> Result<MarkdownSnapshot, DocumentError> {
        Err(DocumentError::Internal(anyhow::anyhow!(
            "the markdown backfill does not import Notion pages"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operator_directives_cannot_enable_aws_credential_tracing() {
        let operator_filter = EnvFilter::new(
            "trace,aws_smithy_runtime::client::orchestrator::http=trace,aws_sdk_secretsmanager=trace",
        );
        tracing::subscriber::with_default(subscriber(operator_filter), || {
            assert!(!tracing::enabled!(
                target: "aws_smithy_runtime::client::orchestrator::http", tracing::Level::TRACE
            ));
            assert!(!tracing::enabled!(
                target: "aws_sdk_secretsmanager::operation::get_secret_value", tracing::Level::TRACE
            ));
            assert!(tracing::enabled!(tracing::Level::INFO));
        });
    }
}
