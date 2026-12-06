//! `--live`: a real read through Connect for one user's real connections.
//!
//! For each app: the user's connection, the token export (where Connect
//! refreshes a due token), a direct vendor API read for API connectors,
//! then MCP `initialize`, `tools/list`, and one read-only tool call through
//! the gateway. See connect/docs/testing.md.

use std::{
    collections::BTreeMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use connect_client::{
    ConnectClient,
    wire::{ConnectionStatus, ConnectionsQuery, McpErrorResponse},
};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use url::Url;

const PROTOCOL_VERSION: &str = "2025-06-18";
const REDACTED: &str = "[REDACTED]";
/// Longest reason or excerpt a report carries.
const EXCERPT_CHARS: usize = 200;
const TOOLS_LIST_PAGES: usize = 20;

/// One read-only tool per app, called with these arguments (a JSON object).
pub(crate) struct ReadTool {
    pub(crate) app: &'static str,
    pub(crate) name: &'static str,
    pub(crate) arguments: &'static str,
}

const fn read(app: &'static str, name: &'static str, arguments: &'static str) -> ReadTool {
    ReadTool {
        app,
        name,
        arguments,
    }
}

/// The read each app's live check makes. Names are the vendor's own, from a
/// real `tools/list`; an app with no entry, or whose entry the server no
/// longer lists as callable, is checked with `tools/list` alone. Only tools
/// that read: a get-me, a list, or a search. Coda has none: its free plan
/// allows 30 tool calls a week and the six-hourly check alone makes 28, so a
/// `whoami` here ran it out on 2026-11-15, failing every call until the week
/// turned. `tools/list` isn't counted.
pub(crate) const READ_TOOLS: &[ReadTool] = &[
    read("airtable", "list_workspaces", "{}"),
    read("calendly", "users-get_current_user", "{}"),
    read("clickup", "clickup_get_workspace_hierarchy", "{}"),
    // Datadog's tools require a `telemetry.intent` (seen on US1 and US5
    // 2026-11-16); without it the check fell back to `tools/list`.
    read(
        "datadog",
        "search_datadog_dashboards",
        r#"{"query": "*", "limit": 5, "telemetry": {"intent": "Connect's scheduled live check: one read-only search to confirm the connection works."}}"#,
    ),
    read(
        "datadog_us5",
        "search_datadog_dashboards",
        r#"{"query": "*", "limit": 5, "telemetry": {"intent": "Connect's scheduled live check: one read-only search to confirm the connection works."}}"#,
    ),
    read("dropbox", "get_usage_and_quota", "{}"),
    read(
        "exa",
        "web_search_exa",
        r#"{"query": "Model Context Protocol", "objective": "What MCP is", "numResults": 1}"#,
    ),
    // Float's tools require `user_intent` and `chat_note` (seen 2026-12-02).
    read(
        "float",
        "get_people_list",
        r#"{"user_intent": "Connect's scheduled live check: one read-only list to confirm the connection works.", "chat_note": "Live check."}"#,
    ),
    read("github", "get_me", "{}"),
    read("gmail", "list_labels", "{}"),
    read(
        "google_bigquery",
        "list_dataset_ids",
        r#"{"projectId": "bigquery-public-data", "pageSize": 1}"#,
    ),
    read("google_calendar", "list_calendars", "{}"),
    read("google_chat", "search_conversations", "{}"),
    read("google_classroom", "list_courses", "{}"),
    read("google_drive", "list_recent_files", r#"{"pageSize": 1}"#),
    read("google_forms", "list_forms", r#"{"pageSize": 1}"#),
    read("google_meet", "list_conference_records", "{}"),
    read("google_search_console", "sites_list", "{}"),
    read("google_tasks", "list_task_lists", "{}"),
    read("highlevel", "list_locations", "{}"),
    read("hubspot", "get_user_details", "{}"),
    read("jira", "atlassianUserInfo", "{}"),
    read(
        "klaviyo",
        "get_lists",
        r#"{"model": "macro-connect-live-check"}"#,
    ),
    read("linear", "list_teams", "{}"),
    read("netlify", "get-user", "{}"),
    read("paypal", "list_invoices", "{}"),
    read("pipedrive", "getStages", "{}"),
    read("slack", "list_channels", r#"{"limit": 1}"#),
    read("stripe", "list_available_accounts_or_orgs", "{}"),
    read("todoist", "find-projects", "{}"),
    read("vercel", "list_teams", "{}"),
    read("wispr_flow", "search_meetings", "{}"),
    read("youtube", "list_my_channels", "{}"),
    read(
        "zendesk",
        "C_zendesk-public-api_list_search_results",
        r#"{"query": "type:ticket"}"#,
    ),
];

/// Pending apps whose live check is ready: `READ_TOOLS` and `API_READS` may
/// hold their entries before the registry makes them live (the run checks
/// live apps only). An app leaves this list when its status becomes live.
#[cfg(test)]
pub(crate) const GOING_LIVE: &[&str] = &["highlevel"];

/// One small, read-only request made directly to the vendor's API with the
/// exported token: an API connector's OAuth token, or the user's own key for
/// an app whose API takes only that (`[api_key]`, Granola).
pub(crate) struct ApiRead {
    pub(crate) app: &'static str,
    pub(crate) url: ApiUrl,
    /// Headers the vendor's API requires on every request.
    pub(crate) headers: &'static [(&'static str, &'static str)],
    pub(crate) slack_ok: bool,
    /// The exported token is the user's own key (`[api_key]`), given at
    /// connect time, not an OAuth grant: a connection made without one is
    /// MCP-only, and never had an API leg to fail.
    pub(crate) user_key: bool,
}

/// Where an API read goes.
pub(crate) enum ApiUrl {
    Fixed(&'static str),
    /// HighLevel lists nothing without an account id, which its token
    /// carries: [`highlevel_read_url`].
    HighLevelToken,
}

pub(crate) const API_READS: &[ApiRead] = &[
    ApiRead {
        app: "google_drive",
        url: ApiUrl::Fixed("https://www.googleapis.com/drive/v3/files?pageSize=1&fields=files(id)"),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "google_meet",
        url: ApiUrl::Fixed("https://meet.googleapis.com/v2/conferenceRecords?pageSize=1"),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "google_forms",
        url: ApiUrl::Fixed(
            "https://www.googleapis.com/drive/v3/files?pageSize=1&fields=files(id)&q=mimeType%3D%27application%2Fvnd.google-apps.form%27",
        ),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "google_tasks",
        url: ApiUrl::Fixed("https://tasks.googleapis.com/tasks/v1/users/@me/lists?maxResults=1"),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "youtube",
        url: ApiUrl::Fixed("https://www.googleapis.com/youtube/v3/channels?part=id&mine=true"),
        headers: &[],
        slack_ok: false,
        user_key: false,
    },
    ApiRead {
        app: "slack",
        url: ApiUrl::Fixed("https://slack.com/api/conversations.list?limit=1"),
        headers: &[],
        slack_ok: true,
        user_key: false,
    },
    ApiRead {
        app: "granola",
        url: ApiUrl::Fixed("https://public-api.granola.ai/v1/notes?page_size=1"),
        headers: &[],
        slack_ok: false,
        user_key: true,
    },
    ApiRead {
        app: "highlevel",
        url: ApiUrl::HighLevelToken,
        headers: &[("Version", "2021-07-28")],
        slack_ok: false,
        user_key: false,
    },
];

/// The URL `entry` reads with `token`. Errors never carry the token.
pub(crate) fn api_read_url(entry: &ApiRead, token: &str) -> Result<Url, String> {
    match entry.url {
        ApiUrl::Fixed(url) => Url::parse(url).map_err(|_| "api read: invalid URL".to_owned()),
        ApiUrl::HighLevelToken => highlevel_read_url(token),
    }
}

/// HighLevel's read for `token`, from its JWT payload, unverified (HighLevel
/// checks the signature): a Company token (an agency user's consent) lists
/// the sub-accounts Connect's app is installed on, a Location token (a
/// sub-account user's) reads its own sub-account.
pub(crate) fn highlevel_read_url(token: &str) -> Result<Url, String> {
    const UNREADABLE: &str = "api read: HighLevel's token is not a JWT naming its account";
    let segments: Vec<&str> = token.split('.').collect();
    let [_, payload, _] = segments.as_slice() else {
        return Err(UNREADABLE.to_owned());
    };
    let payload: Value = base64url_decode(payload)
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or_else(|| UNREADABLE.to_owned())?;
    // Ids go into the path and query, so only id characters pass.
    fn id(value: &Value) -> Option<&str> {
        value.as_str().filter(|id| {
            !id.is_empty()
                && id.len() <= 64
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
    }
    let mut url = Url::parse("https://services.leadconnectorhq.com").expect("a valid URL");
    match (payload["authClass"].as_str(), id(&payload["authClassId"])) {
        (Some("Location"), Some(location)) => url.set_path(&format!("/locations/{location}")),
        (Some("Company"), Some(company)) => {
            let app = id(&payload["oauthMeta"]["client"]).ok_or_else(|| UNREADABLE.to_owned())?;
            url.set_path("/oauth/installedLocations");
            url.query_pairs_mut()
                .append_pair("companyId", company)
                .append_pair("appId", app)
                .append_pair("isInstalled", "true");
        }
        _ => return Err(UNREADABLE.to_owned()),
    }
    Ok(url)
}

/// Unpadded or padded base64url (RFC 4648 section 5); `None` on any other
/// character.
fn base64url_decode(text: &str) -> Option<Vec<u8>> {
    let mut decoded = Vec::with_capacity(text.len() * 3 / 4);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in text.trim_end_matches('=').bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            decoded.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(decoded)
}

fn api_read(app: &str) -> Option<&'static ApiRead> {
    API_READS.iter().find(|entry| entry.app == app)
}

pub(crate) fn read_tool(app: &str) -> Option<&'static ReadTool> {
    READ_TOOLS.iter().find(|tool| tool.app == app)
}

/// Whether a tool's name says it only reads. The table is held to this, in
/// tests and again before a call; the server's annotations are checked too
/// (see [`choose_read`]).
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
        // camelCase names (`createJiraIssue`) have no separators to split on.
        && !WRITES.iter().any(|verb| lower.starts_with(verb))
}

/// What the check reads once `tools/list` has answered.
#[derive(Debug, PartialEq)]
pub(crate) enum Read {
    Tool {
        name: &'static str,
        arguments: Value,
    },
    /// No tool is called; `tools/list` is the read, and this says why.
    ListOnly(String),
}

/// Picks the table's tool for `app` when the server's own `tools/list` agrees
/// it is there, reads only, and takes the table's arguments. Anything else
/// falls back to `tools/list`: a stale table must not turn into a write or a
/// false failure.
pub(crate) fn choose_read(app: &str, tools: &[Value]) -> Read {
    let Some(entry) = read_tool(app) else {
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
    let arguments = match serde_json::from_str::<Value>(entry.arguments) {
        Ok(arguments @ Value::Object(_)) => arguments,
        _ => {
            return Read::ListOnly(format!(
                "the table's arguments for {name} are not an object"
            ));
        }
    };
    let schema = &tool["inputSchema"];
    let given = |key: &str| arguments.get(key).is_some();
    if let Some(missing) = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find(|key| !given(key))
    {
        return Read::ListOnly(format!("{name} now requires {missing}"));
    }
    if let (Some(properties), Some(arguments)) =
        (schema["properties"].as_object(), arguments.as_object())
        && let Some(unknown) = arguments.keys().find(|key| !properties.contains_key(*key))
    {
        return Read::ListOnly(format!("{name} no longer takes {unknown}"));
    }
    Read::Tool { name, arguments }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Pass,
    Fail,
    Skip,
}

impl Outcome {
    fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Skip => "SKIP",
        }
    }
}

/// One app's line in the report.
#[derive(Debug, PartialEq)]
pub(crate) struct AppReport {
    pub(crate) app: String,
    pub(crate) outcome: Outcome,
    pub(crate) reason: String,
    /// Whether the token export moved `expires_at`; `None` when unknown.
    pub(crate) refreshed: Option<bool>,
    /// What was read: a tool name or `tools/list`.
    pub(crate) read: Option<String>,
    /// The vendor API host read directly with the exported token, when checked.
    pub(crate) api_read: Option<String>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Report {
    pub(crate) base_url: String,
    pub(crate) user: String,
    /// RFC 3339, UTC.
    pub(crate) checked_at: String,
    pub(crate) apps: Vec<AppReport>,
}

impl Report {
    fn count(&self, outcome: Outcome) -> usize {
        self.apps
            .iter()
            .filter(|app| app.outcome == outcome)
            .count()
    }

    /// The process exit status: 1 on any FAIL. A SKIP is a gap, not a failure.
    pub(crate) fn exit_status(&self) -> u8 {
        u8::from(self.count(Outcome::Fail) > 0)
    }

    /// `PASS|FAIL|SKIP <app>: <reason>` per app, then a summary line. Skipped
    /// apps are named again at the end so a missing consent is not overlooked.
    pub(crate) fn text(&self) -> String {
        let mut out = String::new();
        for app in &self.apps {
            out.push_str(&format!(
                "{} {}: {}\n",
                app.outcome.label(),
                app.app,
                app.reason
            ));
        }
        out.push_str(&format!(
            "SUMMARY pass={} fail={} skip={}\n",
            self.count(Outcome::Pass),
            self.count(Outcome::Fail),
            self.count(Outcome::Skip)
        ));
        let skipped: Vec<_> = self
            .apps
            .iter()
            .filter(|app| app.outcome == Outcome::Skip)
            .map(|app| app.app.as_str())
            .collect();
        if !skipped.is_empty() {
            out.push_str(&format!(
                "WARNING: {} app(s) NOT FULLY CHECKED, consent missing: {}\n",
                skipped.len(),
                skipped.join(", ")
            ));
        }
        out
    }

    /// The `--json` report. Its shape is a contract with the scheduler that
    /// parses it; it is written out in connect/docs/testing.md.
    pub(crate) fn json(&self) -> Value {
        json!({
            "base_url": self.base_url,
            "user": self.user,
            "checked_at": self.checked_at,
            "apps": self.apps.iter().map(|app| {
                let mut row = json!({
                    "app": app.app,
                    "result": app.outcome.label().to_ascii_lowercase(),
                    "reason": app.reason,
                    "refreshed": app.refreshed,
                    "read": app.read,
                });
                if let Some(api_read) = &app.api_read {
                    row["api_read"] = json!(api_read);
                }
                row
            }).collect::<Vec<_>>(),
            "pass": self.count(Outcome::Pass),
            "fail": self.count(Outcome::Fail),
            "skip": self.count(Outcome::Skip),
        })
    }
}

/// Seconds since the epoch as an RFC 3339 UTC timestamp.
pub(crate) fn rfc3339(epoch_seconds: u64) -> String {
    // Days to a civil date, after Howard Hinnant's `civil_from_days`.
    let days = epoch_seconds / 86_400 + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    let second_of_day = epoch_seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        second_of_day / 3_600,
        second_of_day % 3_600 / 60,
        second_of_day % 60
    )
}

fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '~' | '+' | '/')
}

/// Whether a run of token characters is, or may be, a credential. `previous`
/// is the run before it and `gap` the separators between the two.
fn looks_secret(run: &str, previous: Option<&str>, gap: &str) -> bool {
    /// How vendors' and Connect's own tokens start.
    const PREFIXES: &[&str] = &[
        "ck_",
        "eyJ",
        "gho_",
        "ghp_",
        "ghr_",
        "ghs_",
        "ghu_",
        "github_pat_",
        "lin_",
        "mock-at-",
        "mock-rt-",
        "ntn_",
        "rk_",
        "secret_",
        "sk_",
        "xoxb-",
        "xoxe-",
        "xoxe.",
        "xoxp-",
        "ya29.",
    ];
    /// Fields whose value is a credential: `"access_token": "<token>"`,
    /// `refresh_token=<token>`.
    const NAMES: &[&str] = &[
        "access_token",
        "accesstoken",
        "api_key",
        "client_secret",
        "code",
        "code_verifier",
        "id_token",
        "password",
        "refresh_token",
        "refreshtoken",
        "token",
    ];
    if let Some(previous) = previous.map(str::to_ascii_lowercase)
        && run.len() >= 8
        && (previous == "bearer"
            || (NAMES.contains(&previous.as_str()) && gap.contains([':', '='])))
    {
        return true;
    }
    if run.len() >= 12 && PREFIXES.iter().any(|prefix| run.starts_with(prefix)) {
        return true;
    }
    // Long and mixed: opaque tokens, JWTs, base64. Over-redacting a long
    // identifier costs a little detail; printing a token costs the token.
    run.len() >= 32
        && run.bytes().any(|byte| byte.is_ascii_digit())
        && run.bytes().any(|byte| byte.is_ascii_alphabetic())
}

/// `text` with every known secret, and anything that looks like a bearer
/// token, replaced by `[REDACTED]`.
pub(crate) fn redact(text: &str, secrets: &[&str]) -> String {
    let mut known = String::from(text);
    for secret in secrets.iter().filter(|secret| !secret.is_empty()) {
        known = known.replace(secret, REDACTED);
    }
    let mut out = String::with_capacity(known.len());
    let mut previous: Option<&str> = None;
    let mut gap = String::new();
    let mut rest = known.as_str();
    while !rest.is_empty() {
        let end = rest.find(|c| !token_char(c)).unwrap_or(rest.len());
        if end == 0 {
            // A separator: copy it through.
            let width = rest.chars().next().map_or(1, char::len_utf8);
            out.push_str(&rest[..width]);
            gap.push_str(&rest[..width]);
            rest = &rest[width..];
            continue;
        }
        let run = &rest[..end];
        if looks_secret(run, previous, &gap) {
            out.push_str(REDACTED);
        } else {
            out.push_str(run);
        }
        previous = Some(run);
        gap.clear();
        rest = &rest[end..];
    }
    out
}

/// A reason fit to print: redacted, on one line, at most 200 characters.
pub(crate) fn clean(text: &str, secrets: &[&str]) -> String {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    redact(&one_line, secrets)
        .chars()
        .take(EXCERPT_CHARS)
        .collect()
}

/// Whether the token export moved the expiry the listing showed before it.
/// `before` is `None` when the listing had no row to compare with.
pub(crate) fn refreshed(before: Option<Option<i64>>, after: Option<i64>) -> Option<bool> {
    before.map(|before| before != after)
}

/// The JSON-RPC response to request `id` in a gateway answer, which is plain
/// JSON or a server-sent event stream carrying it.
pub(crate) fn rpc_message(content_type: &str, body: &str, id: u64) -> Result<Value, String> {
    let answers = |message: &Value| {
        message["id"] == id && (message.get("result").is_some() || message.get("error").is_some())
    };
    if !content_type.starts_with("text/event-stream") {
        let message: Value =
            serde_json::from_str(body).map_err(|error| format!("response is not JSON: {error}"))?;
        return answers(&message)
            .then_some(message)
            .ok_or_else(|| format!("response does not answer request {id}"));
    }
    let normalized = body.replace("\r\n", "\n");
    normalized
        .split("\n\n")
        .filter_map(|event| {
            let data: Vec<_> = event
                .lines()
                .filter_map(|line| line.strip_prefix("data:"))
                .map(|data| data.strip_prefix(' ').unwrap_or(data))
                .collect();
            serde_json::from_str::<Value>(&data.join("\n")).ok()
        })
        .find(answers)
        .ok_or_else(|| format!("event stream has no response to request {id}"))
}

/// How long a 429 without a Retry-After is waited out.
const DEFAULT_RETRY_WAIT: Duration = Duration::from_secs(5);
/// The longest a Retry-After is honoured: the check has every app to get to.
const LONGEST_RETRY_WAIT: Duration = Duration::from_secs(30);

/// One MCP session with an app through Connect's gateway.
struct Gateway<'a> {
    http: &'a Client,
    url: Url,
    customer_key: &'a str,
    session_id: Option<header::HeaderValue>,
    protocol_version: Option<String>,
    next_id: u64,
}

impl Gateway<'_> {
    fn post(&self, body: &Value) -> reqwest::RequestBuilder {
        let mut request = self
            .http
            .post(self.url.clone())
            .bearer_auth(self.customer_key)
            .header(header::ACCEPT, "application/json, text/event-stream")
            .json(body);
        if let Some(session_id) = &self.session_id {
            request = request.header("mcp-session-id", session_id);
        }
        if let Some(version) = &self.protocol_version {
            request = request.header("mcp-protocol-version", version);
        }
        request
    }

    /// Sends one JSON-RPC request and returns its `result`.
    async fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let message = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut response = self
            .post(&message)
            .send()
            .await
            .map_err(|error| format!("{method}: {error}"))?;
        // A vendor limiting requests isn't an app that's down: the gateway
        // relays its 429 and Retry-After, so wait as told, once. A second
        // 429 is the failure.
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            let wait = response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.trim().parse().ok())
                .map_or(DEFAULT_RETRY_WAIT, Duration::from_secs)
                .min(LONGEST_RETRY_WAIT);
            tokio::time::sleep(wait).await;
            response = self
                .post(&message)
                .send()
                .await
                .map_err(|error| format!("{method}: {error}"))?;
        }
        let status = response.status();
        if let Some(session_id) = response.headers().get("mcp-session-id") {
            self.session_id = Some(session_id.clone());
        }
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let body = response
            .text()
            .await
            .map_err(|error| format!("{method}: {error}"))?;
        // A reason carries a status and an error code, never text from the
        // vendor: what a vendor echoes is unknown, and the report is shared.
        if !status.is_success() {
            return Err(match serde_json::from_str::<McpErrorResponse>(&body) {
                Ok(error) => format!("{method}: gateway answered {status} {}", error.error),
                Err(_) => format!("{method}: gateway answered {status}"),
            });
        }
        let mut message =
            rpc_message(&content_type, &body, id).map_err(|error| format!("{method}: {error}"))?;
        if let Some(error) = message.get("error") {
            return Err(format!("{method}: JSON-RPC error {}", error["code"]));
        }
        Ok(message["result"].take())
    }

    async fn initialize(&mut self) -> Result<(), String> {
        let result = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": {
                        "name": "macro-connect-live-check",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                }),
            )
            .await?;
        let version = result["protocolVersion"]
            .as_str()
            .ok_or("initialize: result has no protocolVersion")?;
        self.protocol_version = Some(version.to_owned());
        let response = self
            .post(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .send()
            .await
            .map_err(|error| format!("notifications/initialized: {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "notifications/initialized: gateway answered {}",
                response.status()
            ));
        }
        Ok(())
    }

    /// Every tool the server lists, following its cursor.
    async fn tools(&mut self) -> Result<Vec<Value>, String> {
        let mut tools = Vec::new();
        let mut cursor = None;
        for _ in 0..TOOLS_LIST_PAGES {
            let params = match &cursor {
                Some(cursor) => json!({"cursor": cursor}),
                None => json!({}),
            };
            let mut result = self.request("tools/list", params).await?;
            match result["tools"].take() {
                Value::Array(page) => tools.extend(page),
                _ => return Err("tools/list: result has no tools array".to_owned()),
            }
            match result["nextCursor"].as_str() {
                Some(next) if !next.is_empty() => cursor = Some(next.to_owned()),
                _ => return Ok(tools),
            }
        }
        Err(format!(
            "tools/list: more than {TOOLS_LIST_PAGES} pages of tools"
        ))
    }

    async fn call(&mut self, name: &str, arguments: Value) -> Result<(), String> {
        let result = self
            .request("tools/call", json!({"name": name, "arguments": arguments}))
            .await?;
        if result["isError"] == true {
            return Err(format!("{name} answered isError"));
        }
        Ok(())
    }

    /// Ends the vendor's session, where it opened one. Best effort.
    async fn close(self) {
        if let Some(session_id) = &self.session_id {
            let _ = self
                .http
                .delete(self.url.clone())
                .bearer_auth(self.customer_key)
                .header("mcp-session-id", session_id)
                .send()
                .await;
        }
    }
}

/// What a real read through the gateway found.
struct ReadDone {
    tools: usize,
    read: String,
    note: String,
}

/// Decide from the vendor's status and JSON body alone. Response text never
/// enters a report: vendors may echo an access token in an error.
pub(crate) fn api_read_result(status: u16, body: &str, slack_ok: bool) -> Result<(), String> {
    if status != 200 {
        return Err(format!("api read: {status}"));
    }
    let value: Value =
        serde_json::from_str(body).map_err(|_| "api read: response is not JSON".to_owned())?;
    if slack_ok && value["ok"] != true {
        // Slack's error is a code from a fixed list (`token_revoked`,
        // `missing_scope`), never text it echoes, so it may go in the report;
        // anything else stays out.
        let code = value["error"].as_str().filter(|code| {
            !code.is_empty()
                && code.len() <= 40
                && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        });
        return Err(match code {
            Some(code) => format!("api read: Slack returned ok=false ({code})"),
            None => "api read: Slack returned ok=false".to_owned(),
        });
    }
    Ok(())
}

async fn read_vendor_api(http: &Client, entry: &ApiRead, token: &str) -> Result<String, String> {
    let url = api_read_url(entry, token)?;
    let host = url
        .host_str()
        .ok_or_else(|| "api read: URL has no host".to_owned())?
        .to_owned();
    let mut request = http
        .get(url)
        .bearer_auth(token)
        .timeout(Duration::from_secs(10));
    for (name, value) in entry.headers {
        request = request.header(*name, *value);
    }
    let response = request
        .send()
        .await
        .map_err(|_| "api read: request failed".to_owned())?;
    let status = response.status().as_u16();
    let body = response
        .text()
        .await
        .map_err(|_| "api read: response failed".to_owned())?;
    api_read_result(status, &body, entry.slack_ok)?;
    Ok(format!("{host} ok"))
}

pub(crate) fn pass_reason(
    token_note: &str,
    tools: usize,
    read_note: &str,
    api_read: Option<&str>,
) -> String {
    let mut reason = format!("{token_note}, {tools} tools, {read_note}");
    if let Some(api_read) = api_read {
        reason.push_str(&format!(", api {api_read}"));
    }
    reason
}

async fn read_through_gateway(gateway: &mut Gateway<'_>, app: &str) -> Result<ReadDone, String> {
    gateway.initialize().await?;
    let tools = gateway.tools().await?;
    match choose_read(app, &tools) {
        Read::Tool { name, arguments } => {
            gateway.call(name, arguments).await?;
            Ok(ReadDone {
                tools: tools.len(),
                read: name.to_owned(),
                note: format!("{name} ok"),
            })
        }
        Read::ListOnly(why) => Ok(ReadDone {
            tools: tools.len(),
            read: "tools/list".to_owned(),
            note: format!("tools/list counts as the read ({why})"),
        }),
    }
}

pub(crate) struct Config {
    pub(crate) base: Url,
    pub(crate) customer_key: zeroize::Zeroizing<String>,
    pub(crate) user: String,
    pub(crate) apps: Vec<String>,
}

/// What Connect says about the user's connections before any token moves.
struct Before {
    /// App to status, from the user's own connection list.
    statuses: BTreeMap<String, ConnectionStatus>,
    /// App to what the connection serves (`mcp`, `api`), from the same list;
    /// empty from a Connect that predates the field.
    access: BTreeMap<String, Vec<String>>,
    /// App to access-token expiry (epoch seconds), from the customer listing;
    /// `None` when that listing could not be read.
    expiries: Option<BTreeMap<String, Option<i64>>>,
}

async fn check_app(
    config: &Config,
    client: &ConnectClient,
    http: &Client,
    before: &Before,
    app: &str,
) -> AppReport {
    let report = |outcome, reason: String, refreshed, read, api_read| AppReport {
        app: app.to_owned(),
        outcome,
        reason,
        refreshed,
        read,
        api_read,
    };
    match before.statuses.get(app) {
        None => {
            return report(
                Outcome::Skip,
                "no connection: this user has not consented".to_owned(),
                None,
                None,
                None,
            );
        }
        // A grant that died before the run is as broken as one that dies
        // during it (the token export below): both FAIL, so a dead test
        // connection stays loud until someone consents again.
        Some(ConnectionStatus::NeedsReauth) => {
            return report(
                Outcome::Fail,
                "needs_reauth: the grant ended before this run; consent again".to_owned(),
                None,
                None,
                None,
            );
        }
        Some(ConnectionStatus::Active) => {}
    }
    if keyless(before, app) {
        return check_keyless(config, http, client, app).await;
    }
    // Held to the end of the check so its value can be redacted from anything
    // the vendor echoes; zeroized on drop.
    let token = match client.access_token(&config.user, app).await {
        Ok(token) => token,
        Err(error) => {
            return report(
                Outcome::Fail,
                clean(
                    &format!("token export: {error}"),
                    &[config.customer_key.as_str()],
                ),
                None,
                None,
                None,
            );
        }
    };
    let secrets = [config.customer_key.as_str(), token.access_token.as_str()];
    let refreshed = refreshed(
        before
            .expiries
            .as_ref()
            .and_then(|expiries| expiries.get(app).copied()),
        token.expires_at.map(|at| at.timestamp()),
    );
    let token_note = match refreshed {
        Some(true) => "token refreshed",
        Some(false) => "token not due",
        None => "refresh unknown",
    };
    if token.access_token.is_empty() {
        return report(
            Outcome::Fail,
            "token export: empty access token".to_owned(),
            refreshed,
            None,
            None,
        );
    }
    let api_read = if let Some(entry) = api_read(app) {
        match read_vendor_api(http, entry, token.access_token.as_str()).await {
            Ok(note) => Some(note),
            Err(error) => {
                return report(
                    Outcome::Fail,
                    clean(&format!("{token_note}, {error}"), &secrets),
                    refreshed,
                    None,
                    None,
                );
            }
        }
    } else {
        None
    };
    let upstream = client.mcp_upstream(&config.user, app);
    let mut gateway = Gateway {
        http,
        url: upstream.url.clone(),
        customer_key: config.customer_key.as_str(),
        session_id: None,
        protocol_version: None,
        next_id: 0,
    };
    let result = read_through_gateway(&mut gateway, app).await;
    gateway.close().await;
    match result {
        Ok(done) => report(
            Outcome::Pass,
            clean(
                &pass_reason(token_note, done.tools, &done.note, api_read.as_deref()),
                &secrets,
            ),
            refreshed,
            Some(done.read),
            api_read,
        ),
        Err(error) => report(
            Outcome::Fail,
            clean(&format!("{token_note}, {error}"), &secrets),
            refreshed,
            None,
            api_read,
        ),
    }
}

/// Whether the user connected an `[api_key]` app (Granola) without its key:
/// active, and Connect's listing says it serves the MCP only. Its export
/// answers 409 `needs_reauth` by design, though nothing died; only the MCP
/// can be checked.
fn keyless(before: &Before, app: &str) -> bool {
    api_read(app).is_some_and(|entry| entry.user_key)
        && before
            .access
            .get(app)
            .is_some_and(|access| !access.is_empty() && !access.iter().any(|kind| kind == "api"))
}

/// The MCP read alone, for a keyless connection: a `SKIP`, named in the
/// warning, while the MCP works (the API is a gap in coverage, as a missing
/// consent is), and a `FAIL` when it doesn't.
async fn check_keyless(
    config: &Config,
    http: &Client,
    client: &ConnectClient,
    app: &str,
) -> AppReport {
    let upstream = client.mcp_upstream(&config.user, app);
    let mut gateway = Gateway {
        http,
        url: upstream.url.clone(),
        customer_key: config.customer_key.as_str(),
        session_id: None,
        protocol_version: None,
        next_id: 0,
    };
    let result = read_through_gateway(&mut gateway, app).await;
    gateway.close().await;
    let secrets = [config.customer_key.as_str()];
    let (outcome, reason, read) = match result {
        Ok(done) => (
            Outcome::Skip,
            format!(
                "no API key: connected MCP-only, consent again with a key; mcp {} tools, {}",
                done.tools, done.note
            ),
            Some(done.read),
        ),
        Err(error) => (
            Outcome::Fail,
            format!("no API key (MCP-only), {error}"),
            None,
        ),
    };
    AppReport {
        app: app.to_owned(),
        outcome,
        reason: clean(&reason, &secrets),
        refreshed: None,
        read,
        api_read: None,
    }
}

async fn before(config: &Config, client: &ConnectClient) -> Result<Before, String> {
    let connections = client
        .connections(&config.user)
        .await
        .map_err(|error| format!("connections: {error}"))?;
    let statuses = connections
        .iter()
        .map(|connection| (connection.app_id.clone(), connection.status))
        .collect();
    let access = connections
        .into_iter()
        .map(|connection| (connection.app_id, connection.access))
        .collect();
    // Only the customer-wide listing carries the token's expiry. Without it
    // the check still runs; it just cannot say whether a refresh happened.
    let expiries = client
        .all_connections(ConnectionsQuery {
            limit: Some(500),
            ..ConnectionsQuery::default()
        })
        .await
        .ok()
        .map(|connections| {
            connections
                .into_iter()
                .filter(|connection| connection.external_user_id == config.user)
                .map(|connection| {
                    (
                        connection.app_id,
                        connection.access_token_expires_at.map(|at| at.timestamp()),
                    )
                })
                .collect()
        });
    Ok(Before {
        statuses,
        access,
        expiries,
    })
}

/// Checks every app in `config.apps`, in order, one at a time.
pub(crate) async fn run(config: &Config) -> Result<Report, String> {
    let http = Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| format!("HTTP client setup failed: {error}"))?;
    let client = ConnectClient::new(config.base.as_str(), config.customer_key.as_str())
        .map_err(|error| format!("Connect client setup failed: {error}"))?;
    let checked_at = rfc3339(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    );
    let mut apps = Vec::with_capacity(config.apps.len());
    match before(config, &client).await {
        Ok(before) => {
            for app in &config.apps {
                apps.push(check_app(config, &client, &http, &before, app).await);
            }
        }
        // Connect itself did not answer: every app fails for the same reason.
        Err(error) => {
            let reason = clean(&error, &[config.customer_key.as_str()]);
            apps.extend(config.apps.iter().map(|app| AppReport {
                app: app.clone(),
                outcome: Outcome::Fail,
                reason: reason.clone(),
                refreshed: None,
                read: None,
                api_read: None,
            }));
        }
    }
    Ok(Report {
        base_url: config.base.to_string(),
        user: config.user.clone(),
        checked_at,
        apps,
    })
}
