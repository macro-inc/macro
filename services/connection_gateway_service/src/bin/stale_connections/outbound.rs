#[cfg(test)]
mod test;

use std::collections::HashMap;
use std::ffi::OsString;

use anyhow::{Context as _, bail, ensure};
use aws_sdk_dynamodb::types::AttributeValue;
use macro_aws_config::LocalAwsUrl;
use macro_env::Environment;
use macro_env_var::maybe_env_vars;
use tracing::Subscriber;
use tracing_subscriber::{
    EnvFilter, Layer as _,
    filter::filter_fn,
    fmt::{MakeWriter, format::FmtSpan},
    layer::SubscriberExt as _,
};
use url::{Host, Url};

use crate::core::{ConnectionKey, ConnectionRecord, ConnectionStore, ScanPage};

pub(crate) const LOCAL_DEFAULT_TABLE: &str = "connection-gateway-table";
const LOCAL_ALT_TABLE: &str = "connection-gateway-table-local";
const DEV_TABLE_PREFIX: &str = "connection-gateway-table-dev-";
const PROD_TABLE_PREFIX: &str = "connection-gateway-table-prod-";
const PULUMI_SUFFIX_LEN: usize = 7;

maybe_env_vars! {
    struct ConnectionGatewayTable;
    struct AwsEndpointUrl;
    struct AwsEndpointUrlDynamodb;
}

#[derive(Clone, Debug)]
pub(crate) struct ResolvedTarget {
    pub(crate) environment: Environment,
    pub(crate) table: String,
    pub(crate) local_endpoint: Option<String>,
}

impl ResolvedTarget {
    pub(crate) fn from_env(
        environment: Environment,
        cli_table: Option<&str>,
    ) -> anyhow::Result<Self> {
        let env_table = ConnectionGatewayTable::new().map(|value| value.to_string());
        let local_aws_url = LocalAwsUrl::new().map(|value| value.to_string());
        let aws_endpoint_url = AwsEndpointUrl::new().map(|value| value.to_string());
        let aws_endpoint_url_dynamodb =
            AwsEndpointUrlDynamodb::new().map(|value| value.to_string());

        Self::resolve(
            environment,
            cli_table,
            env_table.as_deref(),
            local_aws_url.as_deref(),
            aws_endpoint_url.as_deref(),
            aws_endpoint_url_dynamodb.as_deref(),
        )
    }

    pub(crate) fn resolve(
        environment: Environment,
        cli_table: Option<&str>,
        env_table: Option<&str>,
        local_aws_url: Option<&str>,
        aws_endpoint_url: Option<&str>,
        aws_endpoint_url_dynamodb: Option<&str>,
    ) -> anyhow::Result<Self> {
        let table = resolve_table_name(environment, cli_table, env_table)?;
        let local_endpoint = match environment {
            Environment::Local => Some(resolve_local_endpoint(
                local_aws_url,
                aws_endpoint_url,
                aws_endpoint_url_dynamodb,
            )?),
            Environment::Develop | Environment::Production => None,
        };

        Ok(Self {
            environment,
            table,
            local_endpoint,
        })
    }

    pub(crate) async fn connect_store(&self) -> anyhow::Result<DynamoDbConnectionStore> {
        let sdk_config = match self.environment {
            Environment::Local => {
                let endpoint = self
                    .local_endpoint
                    .as_deref()
                    .context("missing resolved local DynamoDB endpoint")?;
                macro_aws_config::local_aws_config(endpoint).await
            }
            Environment::Develop | Environment::Production => {
                let aws = macro_aws_config::get_macro_aws_config().await;
                ensure!(
                    aws.endpoint_url().is_none(),
                    "AWS endpoint overrides are unsupported for --env {}",
                    self.environment
                );

                // Keep operator credentials, region, and retry policy while
                // dropping any service profile provider that could override the
                // DynamoDB endpoint.
                let mut builder = macro_aws_config::SdkConfig::builder()
                    .region(aws.region().cloned())
                    .behavior_version(
                        aws.behavior_version()
                            .ok_or_else(|| anyhow::anyhow!("missing AWS behavior version"))?,
                    )
                    .credentials_provider(
                        aws.credentials_provider()
                            .ok_or_else(|| anyhow::anyhow!("missing AWS credentials provider"))?,
                    );
                builder.set_retry_config(aws.retry_config().cloned());
                builder.build()
            }
        };

        Ok(DynamoDbConnectionStore {
            client: aws_sdk_dynamodb::Client::new(&sdk_config),
            table_name: self.table.clone(),
        })
    }
}

pub(crate) fn check_process_overrides(
    environment: Environment,
    keys: impl IntoIterator<Item = OsString>,
) -> anyhow::Result<()> {
    for key in keys {
        let key = key.to_string_lossy();
        if key == "LOG_SENSITIVE_BODIES" {
            bail!("unset {key:?} before running this CLI");
        }

        if matches!(environment, Environment::Develop | Environment::Production)
            && (key.starts_with("AWS_ENDPOINT_URL") || key == "LOCAL_AWS_URL")
        {
            bail!("unset {key:?} to use --env {environment} without local endpoint overrides");
        }
    }

    Ok(())
}

pub(crate) fn resolve_table_name(
    environment: Environment,
    cli_table: Option<&str>,
    env_table: Option<&str>,
) -> anyhow::Result<String> {
    let candidate = cli_table.or(env_table);
    match candidate {
        Some(table) => {
            validate_table_for_env(environment, table)?;
            Ok(table.to_owned())
        }
        None => match environment {
            Environment::Local => Ok(LOCAL_DEFAULT_TABLE.to_owned()),
            Environment::Develop => bail!(
                "--env dev requires --table or CONNECTION_GATEWAY_TABLE matching \"{DEV_TABLE_PREFIX}<7-hex>\""
            ),
            Environment::Production => bail!(
                "--env prod requires --table or CONNECTION_GATEWAY_TABLE matching \"{PROD_TABLE_PREFIX}<7-hex>\""
            ),
        },
    }
}

pub(crate) fn validate_table_for_env(environment: Environment, table: &str) -> anyhow::Result<()> {
    ensure!(!table.is_empty(), "DynamoDB table name must not be empty");
    ensure!(
        table.trim() == table,
        "DynamoDB table name {table:?} must not have leading or trailing whitespace"
    );

    match environment {
        Environment::Local => {
            ensure!(
                table == LOCAL_DEFAULT_TABLE || table == LOCAL_ALT_TABLE,
                "table {table:?} does not match --env local (expected {LOCAL_DEFAULT_TABLE:?} or {LOCAL_ALT_TABLE:?})"
            );
        }
        Environment::Develop => {
            ensure!(
                has_pulumi_hex_suffix(table, DEV_TABLE_PREFIX),
                "table {table:?} does not match --env dev (expected \"{DEV_TABLE_PREFIX}<7-hex>\")"
            );
        }
        Environment::Production => {
            ensure!(
                has_pulumi_hex_suffix(table, PROD_TABLE_PREFIX),
                "table {table:?} does not match --env prod (expected \"{PROD_TABLE_PREFIX}<7-hex>\")"
            );
        }
    }

    Ok(())
}

fn has_pulumi_hex_suffix(table: &str, prefix: &str) -> bool {
    table.strip_prefix(prefix).is_some_and(|suffix| {
        suffix.len() == PULUMI_SUFFIX_LEN
            && suffix
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

pub(crate) fn resolve_local_endpoint(
    local_aws_url: Option<&str>,
    aws_endpoint_url: Option<&str>,
    aws_endpoint_url_dynamodb: Option<&str>,
) -> anyhow::Result<String> {
    let mut resolved: Option<String> = None;

    for raw in [local_aws_url, aws_endpoint_url, aws_endpoint_url_dynamodb]
        .into_iter()
        .flatten()
    {
        let normalized = validate_local_endpoint(raw)?;
        if let Some(existing) = &resolved {
            ensure!(
                existing == &normalized,
                "conflicting local AWS endpoint variables: {existing:?} vs {normalized:?}"
            );
        } else {
            resolved = Some(normalized);
        }
    }

    resolved.ok_or_else(|| {
        anyhow::anyhow!(
            "--env local requires LOCAL_AWS_URL, AWS_ENDPOINT_URL, or AWS_ENDPOINT_URL_DYNAMODB pointing to a local DynamoDB endpoint"
        )
    })
}

fn validate_local_endpoint(raw: &str) -> anyhow::Result<String> {
    let parsed = Url::parse(raw)
        .map_err(|_| anyhow::anyhow!("invalid local DynamoDB endpoint URL {raw:?}"))?;
    ensure!(
        matches!(parsed.scheme(), "http" | "https")
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && parsed.query().is_none()
            && parsed.fragment().is_none(),
        "local DynamoDB endpoint URL {raw:?} has unsupported URL fields"
    );

    let is_local_host = match parsed.host() {
        Some(Host::Domain(domain)) => {
            matches!(domain, "localhost" | "localstack" | "dynamodb")
        }
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };
    ensure!(
        is_local_host,
        "local DynamoDB endpoint URL {raw:?} must target localhost, loopback, localstack, or dynamodb"
    );

    Ok(parsed.as_str().trim_end_matches('/').to_owned())
}

pub(crate) struct DynamoDbConnectionStore {
    client: aws_sdk_dynamodb::Client,
    table_name: String,
}

impl ConnectionStore for DynamoDbConnectionStore {
    type Cursor = HashMap<String, AttributeValue>;

    async fn scan_page(
        &self,
        cursor: Option<Self::Cursor>,
    ) -> anyhow::Result<ScanPage<Self::Cursor>> {
        let mut scan = self.client.scan().table_name(&self.table_name);
        if let Some(key) = cursor {
            scan = scan.set_exclusive_start_key(Some(key));
        }

        let output = scan
            .send()
            .await
            .with_context(|| format!("failed to scan DynamoDB table {}", self.table_name))?;

        let mut records = Vec::new();
        let mut skipped_items = 0usize;
        for item in output.items.unwrap_or_default() {
            match decode_item(&item) {
                Some(record) => records.push(record),
                None => skipped_items += 1,
            }
        }

        Ok(ScanPage {
            records,
            skipped_items,
            next_cursor: output.last_evaluated_key,
        })
    }

    async fn delete_connection(&self, key: &ConnectionKey) -> anyhow::Result<()> {
        self.client
            .delete_item()
            .table_name(&self.table_name)
            .key("PK", AttributeValue::S(key.pk.clone()))
            .key("SK", AttributeValue::S(key.sk.clone()))
            .send()
            .await
            .with_context(|| format!("DynamoDB delete_item failed on {}", self.table_name))?;
        Ok(())
    }
}

pub(crate) fn decode_item(item: &HashMap<String, AttributeValue>) -> Option<ConnectionRecord> {
    let pk = item.get("PK")?.as_s().ok()?.clone();
    let sk = item.get("SK")?.as_s().ok()?.clone();

    let entity_type = item
        .get("entity_type")
        .and_then(|value| value.as_s().ok())
        .cloned()
        .unwrap_or_else(|| "unknown".to_owned());

    let created_at = item
        .get("created_at")
        .and_then(|value| value.as_n().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(0);

    let last_ping = item
        .get("last_ping")
        .and_then(|value| value.as_n().ok())
        .and_then(|value| value.parse::<u64>().ok());

    Some(ConnectionRecord {
        key: ConnectionKey { pk, sk },
        entity_type,
        created_at,
        last_ping,
    })
}

pub(crate) fn subscriber(
    operator_filter: EnvFilter,
    diagnostics: impl for<'a> MakeWriter<'a> + Send + Sync + 'static,
) -> impl Subscriber + Send + Sync {
    // Keep AWS SDK wire tracing disabled regardless of RUST_LOG so operator
    // credentials and signed headers are never printed.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "stale_connections" || target.starts_with("stale_connections::")
    });

    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(diagnostics)
            .with_span_events(FmtSpan::CLOSE)
            .with_filter(operator_filter)
            .with_filter(cli_target),
    )
}
