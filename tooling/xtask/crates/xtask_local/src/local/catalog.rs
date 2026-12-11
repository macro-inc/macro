//! The connector catalog of a local stack, after boot.
//!
//! The catalog tables decide which source serves each app; the migration
//! seeds them as production has them. A local stack changes what it runs
//! through the catalog's internal routes (`/internal/connectors/catalog`,
//! `docs/runbooks/connector-catalog.md`), as an operator would: the local
//! connector's fake app is served when the connector runs
//! ([`super::connector`]), and Nango and Composio are turned on when the
//! developer's env holds their keys. A change already made is not made
//! again, so a resumed stack makes none.

use std::collections::BTreeMap;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::identity;
use super::instance::Instance;
use super::proxy;
use super::stage::Stage;

#[cfg(test)]
mod test;

/// Who the changes are recorded as made by.
const SET_BY: &str = "cargo x local";
/// The local connector's fake app, and its id at the connector.
const FAKE_APP: &str = "fake-mcp";
/// The connector's source.
const CONNECTOR_SOURCE: &str = "macro_connect";
/// The sources a developer's key turns on, by the env key holding it.
const KEYED_SOURCES: [(&str, &str); 2] = [
    ("nango", "NANGO_SECRET_KEY"),
    ("composio", "COMPOSIO_API_KEY"),
];
/// How long the harness has to answer the catalog routes after the proxy
/// answers (it starts after the other services).
const READY_WAIT_SECS: u64 = 180;

/// One change to the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// Serve `integration` from `source` as `source_app`.
    Move {
        integration: String,
        source: String,
        source_app: String,
    },
    /// Make `source` healthy.
    SourceHealthy { source: String },
}

impl Change {
    /// The route and body that make it.
    fn request(&self) -> (&'static str, String, Value) {
        match self {
            Self::Move {
                integration,
                source,
                source_app,
            } => (
                "POST",
                format!("/internal/connectors/catalog/integrations/{integration}/move"),
                json!({
                    "source": source,
                    "sourceApp": source_app,
                    "setBy": SET_BY,
                    "reason": "local stack: the local connector serves its fake app",
                }),
            ),
            Self::SourceHealthy { source } => (
                "PUT",
                format!("/internal/connectors/catalog/sources/{source}"),
                json!({
                    "status": "healthy",
                    "setBy": SET_BY,
                    "reason": "local stack: the developer's env holds this source's key",
                }),
            ),
        }
    }
}

/// The changes `catalog` (the `GET /internal/connectors/catalog` answer)
/// still needs for a stack running the connector when `connector`, with
/// `env`'s keys.
pub fn changes(catalog: &Value, connector: bool, env: &BTreeMap<String, String>) -> Vec<Change> {
    let mut changes = Vec::new();
    let fake_served = catalog["integrations"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|row| {
            row["integration"] == FAKE_APP
                && row["source"] == CONNECTOR_SOURCE
                && row["status"] == "healthy"
        });
    if connector && !fake_served {
        changes.push(Change::Move {
            integration: FAKE_APP.to_owned(),
            source: CONNECTOR_SOURCE.to_owned(),
            source_app: FAKE_APP.to_owned(),
        });
    }
    for (source, key) in KEYED_SOURCES {
        let keyed = env.get(key).is_some_and(|value| !value.trim().is_empty());
        let healthy = catalog["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|row| row["source"] == source && row["status"] == "healthy");
        if keyed && !healthy {
            changes.push(Change::SourceHealthy {
                source: source.to_owned(),
            });
        }
    }
    changes
}

/// Make the catalog serve what this stack runs.
pub fn bootstrap(
    stage: &Stage,
    instance: &Instance,
    connector: bool,
    env: &BTreeMap<String, String>,
) -> Result<()> {
    stage.run_step("Setting up the connector catalog", || {
        let base = format!("{}/cognition", proxy::url(instance));
        let catalog = request(
            &base,
            "GET",
            "/internal/connectors/catalog",
            None,
            READY_WAIT_SECS,
        )
        .context("reading the connector catalog")?;
        let catalog: Value =
            serde_json::from_str(&catalog).context("parsing the connector catalog")?;
        for change in changes(&catalog, connector, env) {
            let (method, path, body) = change.request();
            request(&base, method, &path, Some(&body), 0)
                .with_context(|| format!("changing the connector catalog: {change:?}"))?;
            stage.note(&format!("  catalog: {change:?}"));
        }
        Ok(())
    })
}

/// `method path` on cognition as an internal caller, retried while it is
/// not up for `wait_secs`; the response body.
fn request(
    base: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
    wait_secs: u64,
) -> Result<String> {
    let mut curl = Command::new("curl");
    curl.args([
        "--fail-with-body",
        "--silent",
        "--show-error",
        "--max-time",
        "10",
    ])
    .arg("--cacert")
    .arg(proxy::ca_pem())
    .args(["--request", method])
    .args([
        "--header",
        &format!("x-internal-auth-key: {}", identity::INTERNAL_AUTH_KEY),
    ]);
    if wait_secs > 0 {
        let wait = wait_secs.to_string();
        curl.args([
            "--retry",
            &wait,
            "--retry-all-errors",
            "--retry-delay",
            "2",
            "--retry-max-time",
            &wait,
        ]);
    }
    if let Some(body) = body {
        curl.args(["--header", "content-type: application/json", "--data"])
            .arg(body.to_string());
    }
    let output = curl
        .arg(format!("{base}{path}"))
        .output()
        .context("running curl")?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        bail!(
            "{method} {path} failed: {}{text}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(text)
}
