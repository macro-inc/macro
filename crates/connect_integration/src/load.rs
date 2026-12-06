//! `--load`: fixed-rate MCP gateway reads against a deployed Connect.
//!
//! The live check initializes before `tools/list`, so each app gets one
//! `initialize` and `notifications/initialized` before the load clock starts.
//! The session ID and negotiated protocol version are reused on every read.
//! By default only API connectors are allowed: Connect serves their MCP itself,
//! so repeated `tools/list` measures Connect without sending load to a vendor.

use std::{collections::BTreeMap, process::ExitCode, sync::Arc, time::Duration};

use connect_client::ConnectClient;
use connect_registry::{App, Connector, all_apps};
use reqwest::{Client, header};
use serde_json::{Value, json};
use tokio::{task::JoinSet, time::Instant};
use url::Url;
use zeroize::Zeroizing;

use crate::{live::rpc_message, run::is_origin};

const PROTOCOL_VERSION: &str = "2025-06-18";

pub(crate) struct Config {
    pub(crate) base: Url,
    pub(crate) key: Zeroizing<String>,
    pub(crate) user: String,
    pub(crate) apps: Vec<String>,
    pub(crate) rps: f64,
    pub(crate) duration_secs: u64,
    pub(crate) json: bool,
    pub(crate) allow_vendor_mcp: bool,
}

#[derive(Clone)]
struct Gateway {
    url: Url,
    session_id: Option<header::HeaderValue>,
    protocol_version: String,
}

#[derive(Clone, Copy)]
struct Sample {
    status: u16,
    latency_ms: f64,
}

pub(crate) struct Report {
    pub(crate) base_url: String,
    pub(crate) user: String,
    pub(crate) apps: Vec<String>,
    pub(crate) rps: f64,
    pub(crate) duration_secs: u64,
    pub(crate) sent: usize,
    pub(crate) counts_by_status: BTreeMap<u16, usize>,
    pub(crate) latencies_ms: Vec<f64>,
}

/// Nearest-rank percentile, with no value for an empty run.
pub(crate) fn percentile(values: &[f64], rank: usize) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let index = (rank * sorted.len()).div_ceil(100).saturating_sub(1);
    sorted.get(index).copied()
}

impl Report {
    fn errors_5xx(&self) -> usize {
        self.counts_by_status
            .iter()
            .filter(|(status, _)| **status == 0 || **status >= 500)
            .map(|(_, count)| count)
            .sum()
    }

    pub(crate) fn verdict(&self) -> Result<(), &'static str> {
        if self.errors_5xx() > 0 {
            Err("5xx or transport errors")
        } else if self.percentile_99().is_some_and(|p99| p99 >= 1000.0) {
            Err("p99 latency is at least 1000 ms")
        } else {
            Ok(())
        }
    }

    fn percentile_99(&self) -> Option<f64> {
        percentile(&self.latencies_ms, 99)
    }

    fn verdict_line(&self) -> String {
        match self.verdict() {
            Ok(()) => "LOAD PASS".to_owned(),
            Err(why) => format!("LOAD FAIL: {why}"),
        }
    }

    pub(crate) fn json(&self) -> Value {
        json!({
            "base_url": self.base_url,
            "user": self.user,
            "apps": self.apps,
            "rps": self.rps,
            "duration_secs": self.duration_secs,
            "sent": self.sent,
            "achieved_rps": self.sent as f64 / self.duration_secs as f64,
            "counts_by_status": self.counts_by_status,
            "errors_5xx": self.errors_5xx(),
            "p50_ms": percentile(&self.latencies_ms, 50),
            "p95_ms": percentile(&self.latencies_ms, 95),
            "p99_ms": self.percentile_99(),
            "max_ms": self.latencies_ms.iter().copied().max_by(f64::total_cmp),
            "verdict": self.verdict_line(),
        })
    }

    fn text(&self) -> String {
        let data = self.json();
        format!(
            "base_url={} user={} apps={} rps={} duration_secs={} sent={} achieved_rps={}\ncounts_by_status={} errors_5xx={}\np50_ms={} p95_ms={} p99_ms={} max_ms={}\n{}",
            self.base_url,
            self.user,
            self.apps.join(","),
            self.rps,
            self.duration_secs,
            self.sent,
            data["achieved_rps"],
            data["counts_by_status"],
            self.errors_5xx(),
            data["p50_ms"],
            data["p95_ms"],
            data["p99_ms"],
            data["max_ms"],
            self.verdict_line(),
        )
    }
}

/// Reject a vendor's own MCP unless explicitly opted in. All apps are checked
/// before any gateway request is sent.
pub(crate) fn check_vendor_mcp(
    registry: &[App],
    selected: &[String],
    allow_vendor_mcp: bool,
) -> Result<(), String> {
    for id in selected {
        let app = registry
            .iter()
            .find(|app| app.id.as_str() == id)
            .ok_or_else(|| format!("unknown app: {id}"))?;
        if app.connector != Connector::Api && !allow_vendor_mcp {
            return Err(format!(
                "{id} uses vendor MCP; --allow-vendor-mcp is required"
            ));
        }
    }
    Ok(())
}

fn post(
    http: &Client,
    url: &Url,
    key: &str,
    session_id: Option<&header::HeaderValue>,
    protocol_version: Option<&str>,
    body: &Value,
) -> reqwest::RequestBuilder {
    let mut request = http
        .post(url.clone())
        .bearer_auth(key)
        .header(header::ACCEPT, "application/json, text/event-stream")
        .json(body);
    if let Some(session_id) = session_id {
        request = request.header("mcp-session-id", session_id);
    }
    if let Some(version) = protocol_version {
        request = request.header("mcp-protocol-version", version);
    }
    request
}

async fn initialize(http: &Client, url: Url, key: &str) -> Result<Gateway, &'static str> {
    let response = post(
        http,
        &url,
        key,
        None,
        None,
        &json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "macro-connect-load", "version": env!("CARGO_PKG_VERSION")},
            }
        }),
    )
    .send()
    .await
    .map_err(|_| "initialize transport error")?;
    if !response.status().is_success() {
        return Err("initialize HTTP error");
    }
    let session_id = response.headers().get("mcp-session-id").cloned();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let body = response.text().await.map_err(|_| "initialize body error")?;
    let message =
        rpc_message(&content_type, &body, 1).map_err(|_| "initialize invalid JSON-RPC response")?;
    let version = message["result"]["protocolVersion"]
        .as_str()
        .ok_or("initialize has no protocol version")?
        .to_owned();
    let response = post(
        http,
        &url,
        key,
        session_id.as_ref(),
        Some(&version),
        &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    )
    .send()
    .await
    .map_err(|_| "initialized notification transport error")?;
    if !response.status().is_success() {
        return Err("initialized notification HTTP error");
    }
    response
        .bytes()
        .await
        .map_err(|_| "initialized notification body error")?;
    Ok(Gateway {
        url,
        session_id,
        protocol_version: version,
    })
}

async fn request(http: Client, gateway: Gateway, key: Arc<Zeroizing<String>>, id: u64) -> Sample {
    let request = post(
        &http,
        &gateway.url,
        key.as_str(),
        gateway.session_id.as_ref(),
        Some(&gateway.protocol_version),
        &json!({"jsonrpc": "2.0", "id": id, "method": "tools/list", "params": {}}),
    );
    let start = Instant::now();
    let status = match request.send().await {
        Ok(response) => {
            let status = response.status().as_u16();
            if response.bytes().await.is_ok() {
                status
            } else {
                0
            }
        }
        Err(_) => 0,
    };
    Sample {
        status,
        latency_ms: start.elapsed().as_secs_f64() * 1000.0,
    }
}

async fn measure(
    base: Url,
    key: Zeroizing<String>,
    user: String,
    apps: Vec<String>,
    rps: f64,
    duration_secs: u64,
) -> Result<Report, String> {
    let http = Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "HTTP client setup failed".to_owned())?;
    let client = ConnectClient::new(base.as_str(), key.as_str())
        .map_err(|_| "Connect client setup failed".to_owned())?;
    let mut gateways = Vec::with_capacity(apps.len());
    for app in &apps {
        let url = client.mcp_upstream(&user, app).url.clone();
        gateways.push(
            initialize(&http, url, key.as_str())
                .await
                .map_err(|reason| format!("{app}: {reason}"))?,
        );
    }
    let key = Arc::new(key);
    let mut tasks = JoinSet::new();
    let start = Instant::now();
    let stop = start + Duration::from_secs(duration_secs);
    let period = Duration::from_secs_f64(1.0 / rps);
    let mut ticker = tokio::time::interval_at(start, period);
    let mut sent = 0usize;
    loop {
        tokio::select! {
            biased;
            _ = tokio::time::sleep_until(stop) => break,
            _ = ticker.tick() => {
                let gateway = gateways[sent % gateways.len()].clone();
                tasks.spawn(request(http.clone(), gateway, Arc::clone(&key), sent as u64 + 2));
                sent += 1;
            }
        }
    }
    let mut counts_by_status = BTreeMap::new();
    let mut latencies_ms = Vec::with_capacity(sent);
    let deadline = Instant::now() + Duration::from_secs(30);
    while !tasks.is_empty() {
        match tokio::time::timeout_at(deadline, tasks.join_next()).await {
            Ok(Some(Ok(sample))) => {
                *counts_by_status.entry(sample.status).or_insert(0) += 1;
                latencies_ms.push(sample.latency_ms);
            }
            Ok(Some(Err(_))) => {
                *counts_by_status.entry(0).or_insert(0) += 1;
                latencies_ms.push(30_000.0);
            }
            Ok(None) => break,
            Err(_) => {
                tasks.abort_all();
                let unfinished = sent - latencies_ms.len();
                *counts_by_status.entry(0).or_insert(0) += unfinished;
                latencies_ms.extend(std::iter::repeat_n(30_000.0, unfinished));
                break;
            }
        }
    }
    Ok(Report {
        base_url: base.to_string(),
        user,
        apps,
        rps,
        duration_secs,
        sent,
        counts_by_status,
        latencies_ms,
    })
}

pub(crate) async fn run(config: Config) -> ExitCode {
    let period = 1.0 / config.rps;
    if !is_origin(&config.base)
        || config.user.is_empty()
        || config.apps.is_empty()
        || config.duration_secs == 0
        || !period.is_finite()
        || !(1e-9..=u64::MAX as f64).contains(&period)
    {
        eprintln!(
            "load requires an HTTP(S) base origin, user, app, positive rps, and positive duration-secs"
        );
        return ExitCode::from(2);
    }
    let registry = match all_apps() {
        Ok(apps) => apps,
        Err(_) => {
            eprintln!("registry unavailable");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = check_vendor_mcp(registry, &config.apps, config.allow_vendor_mcp) {
        eprintln!("{error}");
        return ExitCode::from(2);
    }
    match measure(
        config.base,
        config.key,
        config.user,
        config.apps,
        config.rps,
        config.duration_secs,
    )
    .await
    {
        Ok(report) => {
            if config.json {
                println!("{}", report.json());
            } else {
                println!("{}", report.text());
            }
            ExitCode::from(u8::from(report.verdict().is_err()))
        }
        Err(error) => {
            eprintln!("LOAD FAIL: {error}");
            ExitCode::FAILURE
        }
    }
}
