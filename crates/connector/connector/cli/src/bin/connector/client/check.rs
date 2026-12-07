//! `check`: the operator's live check, on the connector service. Successor of Macro
//! Connect's `connect_integration --live` (its `docs/testing.md`, "The
//! `--json` report"): the same lines and the same JSON shape, so the
//! scheduler that parses it needs only a new command.
//!
//! For each of the user's connections (or `--app`'s providers):
//!
//! - none: `skip` ("no connection"); `needs_reauth`: `fail`.
//! - an MCP provider (or an MCP server named by URL, which isn't in the
//!   catalog): `initialize`, `tools/list`, and one read-only tool from
//!   [`READ_TOOLS`] when the server lists it, marks it read-only and takes
//!   the table's arguments ([`choose_read`]); else `tools/list` is the read.
//!   A tool answering `isError` fails.
//! - an API provider: one read through the proxy from [`REST_READS`] (a
//!   unit test holds every API definition to an entry); a non-2xx fails
//!   with its status, as does Slack's `"ok": false`.
//!
//! The service refreshes a due token on the call itself and doesn't say
//! whether it did, so `refreshed` is always `null`. A reason never quotes a
//! vendor: it is fixed text, a status, a tool name or a JSON-RPC code, cut
//! to 200 characters. Exit status 1 on any `fail`.

use std::collections::BTreeMap;

use bytes::Bytes;
use clap::Args;
use connector_core::model::{Connection, ConnectionId, Error, ProviderId, ProviderKind, Status};
use connector_core::ports::inbound::{Connections, Proxy};
use http::Method;
use http_body_util::BodyExt;
use rmcp::service::ServiceError;
use rootcause::{Report, report};
use serde::Serialize;
use serde_json::Value;

use super::mcp;
use super::{Session, service};

/// Longest reason a report carries.
const REASON_CHARS: usize = 200;
/// A read's response body is read at most this far (Slack's `ok`).
const READ_BODY_LIMIT: usize = 64 * 1024;

/// `check`.
#[derive(Args, Debug)]
pub(crate) struct CheckArgs {
    /// Check only this provider (repeat); one without a connection is a
    /// `skip`.
    #[arg(long = "app")]
    apps: Vec<String>,
    /// Print the JSON report instead of lines.
    #[arg(long)]
    json: bool,
}

/// One read-only tool per MCP provider, called with these arguments (a JSON
/// object). Ported from Macro Connect's live check (Connect app IDs mapped
/// to provider IDs); see the notes there for why each looks as it does.
pub(crate) struct ReadTool {
    pub(crate) provider: &'static str,
    pub(crate) name: &'static str,
    pub(crate) arguments: &'static str,
}

const fn tool(provider: &'static str, name: &'static str, arguments: &'static str) -> ReadTool {
    ReadTool {
        provider,
        name,
        arguments,
    }
}

/// Datadog's tools require a `telemetry.intent`.
const DATADOG_SEARCH: &str = r#"{"query": "*", "limit": 5, "telemetry": {"intent": "The connector service's live check: one read-only search to confirm the connection works."}}"#;

/// The read each MCP provider's check makes. Only tools that read: a
/// get-me, a list or a search. Coda has none: its free plan allows 30 tool
/// calls a week.
pub(crate) const READ_TOOLS: &[ReadTool] = &[
    tool("airtable-mcp", "list_workspaces", "{}"),
    tool("calendly-mcp", "users-get_current_user", "{}"),
    tool("clickup-mcp", "clickup_get_workspace_hierarchy", "{}"),
    tool("datadog-mcp", "search_datadog_dashboards", DATADOG_SEARCH),
    tool(
        "datadog-us5-mcp",
        "search_datadog_dashboards",
        DATADOG_SEARCH,
    ),
    tool("dropbox-mcp", "get_usage_and_quota", "{}"),
    tool(
        "exa-mcp",
        "web_search_exa",
        r#"{"query": "Model Context Protocol", "objective": "What MCP is", "numResults": 1}"#,
    ),
    tool(
        "float-mcp",
        "get_people_list",
        r#"{"user_intent": "The connector service's live check: one read-only list to confirm the connection works.", "chat_note": "Live check."}"#,
    ),
    tool("github-mcp", "get_me", "{}"),
    tool("google-mail-mcp", "list_labels", "{}"),
    tool(
        "google-bigquery-mcp",
        "list_dataset_ids",
        r#"{"projectId": "bigquery-public-data", "pageSize": 1}"#,
    ),
    tool("google-calendar-mcp", "list_calendars", "{}"),
    tool("google-chat-mcp", "search_conversations", "{}"),
    tool("google-classroom-mcp", "list_courses", "{}"),
    tool("google-search-console-mcp", "sites_list", "{}"),
    tool("hubspot-mcp", "get_user_details", "{}"),
    tool("jira-mcp", "atlassianUserInfo", "{}"),
    tool(
        "klaviyo-mcp",
        "get_lists",
        r#"{"model": "connector-live-check"}"#,
    ),
    tool(
        "netlify-mcp",
        "netlify-project-services-reader",
        r#"{"selectSchema": {"operation": "get-projects"}}"#,
    ),
    tool("paypal-mcp", "list_invoices", "{}"),
    tool("pipedrive-mcp", "getStages", "{}"),
    tool("stripe-mcp", "list_available_accounts_or_orgs", "{}"),
    tool("todoist-mcp", "find-projects", "{}"),
    tool("vercel-mcp", "list_teams", "{}"),
    tool("wispr-flow-mcp", "search_meetings", "{}"),
    tool(
        "zendesk-mcp",
        "C_zendesk-public-api_list_search_results",
        r#"{"query": "type:ticket"}"#,
    ),
];

/// One small read-only request through an API provider's proxy: a path
/// under its base URL, or an absolute URL on one of its `allowed_hosts`.
pub(crate) struct RestRead {
    pub(crate) provider: &'static str,
    pub(crate) method: &'static str,
    pub(crate) path: &'static str,
    /// A JSON body (sent as `application/json`), for reads that POST.
    pub(crate) body: Option<&'static str>,
    /// Slack answers 200 with `"ok": false` on errors.
    pub(crate) slack_ok: bool,
}

const fn get(provider: &'static str, path: &'static str) -> RestRead {
    RestRead {
        provider,
        method: "GET",
        path,
        body: None,
        slack_ok: false,
    }
}

/// The read each API provider's check makes.
pub(crate) const REST_READS: &[RestRead] = &[
    get(
        "google-drive",
        "/drive/v3/files?pageSize=1&fields=files(id)",
    ),
    get(
        "google-forms",
        "/drive/v3/files?pageSize=1&fields=files(id)&q=mimeType%3D%27application%2Fvnd.google-apps.form%27",
    ),
    get(
        "google-meet",
        "https://meet.googleapis.com/v2/conferenceRecords?pageSize=1",
    ),
    get(
        "google-tasks",
        "https://tasks.googleapis.com/tasks/v1/users/@me/lists?maxResults=1",
    ),
    get("youtube", "/youtube/v3/channels?part=id&mine=true"),
    RestRead {
        slack_ok: true,
        ..get("slack", "/conversations.list?limit=1")
    },
    get("granola", "/v1/notes?page_size=1"),
    get("jira", "/oauth/token/accessible-resources"),
    get("notion", "/v1/users/me"),
    RestRead {
        method: "POST",
        body: Some(r#"{"query": "{ viewer { id } }"}"#),
        ..get("linear", "/graphql")
    },
];

pub(crate) fn read_tool(provider: &str) -> Option<&'static ReadTool> {
    READ_TOOLS.iter().find(|t| t.provider == provider)
}

pub(crate) fn rest_read(provider: &str) -> Option<&'static RestRead> {
    REST_READS.iter().find(|r| r.provider == provider)
}

/// Whether a tool's name says it only reads: no write verb as a word, nor
/// as a camelCase name's first word.
pub(crate) fn name_reads_only(name: &str) -> bool {
    const WRITES: &[&str] = &[
        "add", "append", "archive", "assign", "cancel", "close", "comment", "copy", "create",
        "delete", "edit", "import", "insert", "invite", "merge", "move", "post", "put", "remove",
        "rename", "reply", "restore", "send", "set", "share", "trash", "update", "upload", "write",
    ];
    let lower = name.to_ascii_lowercase();
    !lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| WRITES.contains(&word))
        && !WRITES.iter().any(|verb| lower.starts_with(verb))
}

/// What the check reads once `tools/list` has answered.
#[derive(Debug, PartialEq)]
pub(crate) enum Read {
    Tool {
        name: &'static str,
        arguments: serde_json::Map<String, Value>,
    },
    /// `tools/list` is the read; this says why no tool is called.
    ListOnly(String),
}

/// The table's tool for `provider` when the server's own `tools/list`
/// (`tools`, as JSON) agrees it is there, reads only and takes the table's
/// arguments; else `tools/list` alone: a stale table must not become a
/// write or a false failure.
pub(crate) fn choose_read(provider: &str, tools: &[Value]) -> Read {
    let Some(entry) = read_tool(provider) else {
        return Read::ListOnly("no read tool in the table".to_owned());
    };
    let name = entry.name;
    if !name_reads_only(name) {
        return Read::ListOnly(format!("the table's {name} is not a read by its name"));
    }
    let Some(tool) = tools.iter().find(|tool| tool["name"] == name) else {
        return Read::ListOnly(format!("the table's {name} is not in tools/list"));
    };
    let annotations = &tool["annotations"];
    if annotations["readOnlyHint"] == false || annotations["destructiveHint"] == true {
        return Read::ListOnly(format!("the server does not mark {name} read-only"));
    }
    let Ok(Value::Object(arguments)) = serde_json::from_str::<Value>(entry.arguments) else {
        return Read::ListOnly(format!(
            "the table's arguments for {name} are not an object"
        ));
    };
    let schema = &tool["inputSchema"];
    if let Some(missing) = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find(|key| !arguments.contains_key(*key))
    {
        return Read::ListOnly(format!("{name} now requires {missing}"));
    }
    if let Some(properties) = schema["properties"].as_object()
        && let Some(unknown) = arguments.keys().find(|key| !properties.contains_key(*key))
    {
        return Read::ListOnly(format!("{name} no longer takes {unknown}"));
    }
    Read::Tool { name, arguments }
}

/// An app's result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Outcome {
    Pass,
    Fail,
    Skip,
}

impl Outcome {
    fn label(self) -> &'static str {
        match self {
            Outcome::Pass => "PASS",
            Outcome::Fail => "FAIL",
            Outcome::Skip => "SKIP",
        }
    }
}

/// One app's row.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct AppReport {
    pub(crate) app: String,
    pub(crate) result: Outcome,
    pub(crate) reason: String,
    /// Always `null`: the service doesn't say whether a call refreshed.
    pub(crate) refreshed: Option<bool>,
    /// What was read: a tool name, `tools/list`, or the REST path.
    pub(crate) read: Option<String>,
    /// The connection checked; absent when there was none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) connection: Option<String>,
}

impl AppReport {
    fn new(app: &str, connection: Option<&ConnectionId>) -> Self {
        AppReport {
            app: app.to_owned(),
            result: Outcome::Skip,
            reason: String::new(),
            refreshed: None,
            read: None,
            connection: connection.map(|c| c.0.clone()),
        }
    }

    fn ends(mut self, result: Outcome, reason: impl Into<String>) -> Self {
        self.result = result;
        self.reason = cut(&reason.into());
        self
    }
}

/// The whole report, as Connect's `--json` printed it.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct CheckReport {
    pub(crate) base_url: String,
    pub(crate) user: String,
    /// RFC 3339, UTC.
    pub(crate) checked_at: String,
    pub(crate) apps: Vec<AppReport>,
    pub(crate) pass: usize,
    pub(crate) fail: usize,
    pub(crate) skip: usize,
}

impl CheckReport {
    pub(crate) fn new(
        base_url: String,
        user: String,
        checked_at: String,
        apps: Vec<AppReport>,
    ) -> Self {
        let count = |o: Outcome| apps.iter().filter(|a| a.result == o).count();
        CheckReport {
            pass: count(Outcome::Pass),
            fail: count(Outcome::Fail),
            skip: count(Outcome::Skip),
            base_url,
            user,
            checked_at,
            apps,
        }
    }

    /// The line output: `PASS|FAIL|SKIP <app>: <reason>` per app, then
    /// `SUMMARY pass=N fail=N skip=N`.
    pub(crate) fn lines(&self) -> String {
        let mut out = String::new();
        for app in &self.apps {
            out.push_str(&format!(
                "{} {}: {}\n",
                app.result.label(),
                app.app,
                app.reason
            ));
        }
        out.push_str(&format!(
            "SUMMARY pass={} fail={} skip={}\n",
            self.pass, self.fail, self.skip
        ));
        out
    }
}

/// `reason` cut to [`REASON_CHARS`] characters.
fn cut(reason: &str) -> String {
    reason.chars().take(REASON_CHARS).collect()
}

/// A JSON-RPC failure as fixed text: its code, never the server's message.
fn rpc_failure(step: &str, error: &ServiceError) -> String {
    match error {
        ServiceError::McpError(data) => format!("{step}: JSON-RPC error {}", data.code.0),
        ServiceError::Timeout { .. } => format!("{step}: timed out"),
        _ => format!("{step}: transport error"),
    }
}

pub(crate) async fn run(session: &Session, args: CheckArgs) -> Result<(), Report> {
    let checked_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let providers: BTreeMap<ProviderId, ProviderKind> = session
        .client
        .providers_as(&session.user)
        .await
        .map_err(service)?
        .into_iter()
        .map(|p| (p.id, p.kind))
        .collect();
    let connections = session.client.list(&session.user).await.map_err(service)?;

    let mut apps = Vec::new();
    for (provider, connection) in targets(&connections, &args.apps) {
        let row = match connection {
            None => AppReport::new(&provider.0, None)
                .ends(Outcome::Skip, "no connection: this user has not consented"),
            Some(connection) => {
                // Not in the catalog: an MCP server named by URL.
                let kind = providers
                    .get(&provider)
                    .copied()
                    .unwrap_or(ProviderKind::Mcp);
                check_one(session, connection, kind).await
            }
        };
        apps.push(row);
    }

    let report = CheckReport::new(
        session.client.base_url().to_string(),
        session.user_label.clone().unwrap_or_default(),
        checked_at,
        apps,
    );
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", report.lines());
    }
    if report.fail > 0 {
        return Err(report!(
            "{} of {} checks failed",
            report.fail,
            report.apps.len()
        ));
    }
    Ok(())
}

/// What to check: every connection, in provider order, or with `apps` each
/// named provider's connections (a provider without one checked as `None`).
pub(crate) fn targets<'a>(
    connections: &'a [Connection],
    apps: &[String],
) -> Vec<(ProviderId, Option<&'a Connection>)> {
    let mut sorted: Vec<&Connection> = connections.iter().collect();
    sorted.sort_by(|a, b| (&a.provider, &a.id).cmp(&(&b.provider, &b.id)));
    if apps.is_empty() {
        return sorted
            .into_iter()
            .map(|c| (c.provider.clone(), Some(c)))
            .collect();
    }
    let mut out = Vec::new();
    for app in apps {
        let mine: Vec<&Connection> = sorted
            .iter()
            .copied()
            .filter(|c| &c.provider.0 == app)
            .collect();
        if mine.is_empty() {
            out.push((ProviderId(app.clone()), None));
        }
        out.extend(mine.into_iter().map(|c| (c.provider.clone(), Some(c))));
    }
    out
}

async fn check_one(session: &Session, connection: &Connection, kind: ProviderKind) -> AppReport {
    let row = AppReport::new(&connection.provider.0, Some(&connection.id));
    if connection.status == Status::NeedsReauth {
        return row.ends(Outcome::Fail, "needs_reauth: the user must reconnect");
    }
    match kind {
        ProviderKind::Mcp => check_mcp(session, connection, row).await,
        ProviderKind::Api => check_rest(session, connection, row).await,
    }
}

async fn check_mcp(session: &Session, connection: &Connection, mut row: AppReport) -> AppReport {
    let client = match mcp::open(session, &connection.id).await {
        Ok(client) => client,
        Err(_) => return row.ends(Outcome::Fail, "initialize failed"),
    };
    let listed = mcp::tools(&client).await;
    let result = match listed {
        Err(e) => row.ends(Outcome::Fail, rpc_failure("tools/list", &e)),
        Ok(tools) => {
            let count = tools.len();
            let as_json: Vec<Value> = tools
                .iter()
                .filter_map(|t| serde_json::to_value(t).ok())
                .collect();
            match choose_read(&connection.provider.0, &as_json) {
                Read::ListOnly(why) => {
                    row.read = Some("tools/list".to_owned());
                    row.ends(
                        Outcome::Pass,
                        format!("{count} tools, tools/list is the read ({why})"),
                    )
                }
                Read::Tool { name, arguments } => match mcp::call(&client, name, arguments).await {
                    Err(e) => row.ends(Outcome::Fail, rpc_failure("tools/call", &e)),
                    Ok(result) if result.is_error == Some(true) => {
                        row.ends(Outcome::Fail, format!("{name} answered isError"))
                    }
                    Ok(_) => {
                        row.read = Some(name.to_owned());
                        row.ends(Outcome::Pass, format!("{count} tools, {name} ok"))
                    }
                },
            }
        }
    };
    let _ = client.cancel().await;
    result
}

async fn check_rest(session: &Session, connection: &Connection, mut row: AppReport) -> AppReport {
    let Some(read) = rest_read(&connection.provider.0) else {
        return row.ends(Outcome::Skip, "no REST read in the table");
    };
    let request = match rest_request(read) {
        Ok(request) => request,
        Err(_) => return row.ends(Outcome::Fail, "the table's read is not a request"),
    };
    let response = match session
        .client
        .call(&session.user, &connection.id, request)
        .await
    {
        Ok(response) => response,
        Err(error) => return row.ends(Outcome::Fail, service_failure(&error)),
    };
    let status = response.status();
    if !status.is_success() {
        return row.ends(
            Outcome::Fail,
            format!("{} {}: {status}", read.method, read.path),
        );
    }
    if read.slack_ok {
        let body = http_body_util::Limited::new(response.into_body(), READ_BODY_LIMIT)
            .collect()
            .await
            .map(|c| c.to_bytes())
            .unwrap_or_default();
        let ok = serde_json::from_slice::<Value>(&body)
            .map(|v| v["ok"] == true)
            .unwrap_or(false);
        if !ok {
            return row.ends(Outcome::Fail, format!("{}: \"ok\" is not true", read.path));
        }
    }
    row.read = Some(read.path.to_owned());
    row.ends(Outcome::Pass, format!("api {} ok", read.path))
}

/// The table's read as a proxy request.
pub(crate) fn rest_request(read: &RestRead) -> Result<http::Request<Bytes>, http::Error> {
    let method: Method = read.method.parse().map_err(http::Error::from)?;
    let mut builder = http::Request::builder().method(method).uri(read.path);
    if read.body.is_some() {
        builder = builder.header(http::header::CONTENT_TYPE, "application/json");
    }
    builder.body(
        read.body
            .map(|b| Bytes::from_static(b.as_bytes()))
            .unwrap_or_default(),
    )
}

/// The service's error as fixed text.
fn service_failure(error: &Error) -> String {
    match error {
        Error::RateLimited { retry_after_secs } => {
            format!("rate_limited: retry after {retry_after_secs} s")
        }
        other => format!("{} from the service", connector_client::kind(other)),
    }
}
