//! Code mode end to end: the public MCP's `ExecuteCode` runs in the code
//! execution service's bubblewrap sandbox, not in the harness. The harness
//! sends the program over mTLS gRPC, the service runs Deno in a single-use
//! sandbox whose only way out is the SDK forwarder, and the result comes back
//! through the MCP.
//!
//! The probes in `fixtures/code_execution/` are the security audit's lab
//! programs, adapted to run as real programs: every escape they try must fail.
//!
//! The fail-closed test stops the service's container (and starts it again),
//! so it takes the write side of [`SERVICE`] while the others hold the read
//! side.

#[path = "support/http.rs"]
mod http;

use std::process::Command;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use anyhow::{Context, bail, ensure};
use local_e2e_test_support::{
    LocalE2eConfig, LocalE2eSeed, LocalJwtOptions, encode_local_jwt_with,
};
use reqwest::Client;
use serde_json::{Value, json};
use tokio::sync::RwLock;

const DEFAULT_MCP_URL: &str = "https://localhost:8090/mcp/mcp";
const DEFAULT_CODE_EXECUTION_HEALTH_URL: &str = "http://localhost:8114";
const DEFAULT_COMPOSE_PROJECT: &str = "macro";
const CODE_EXECUTION_SERVICE: &str = "code-execution-service";
const PROTOCOL_VERSION: &str = "2025-03-26";
/// Where the sandbox mounts the run directory.
const SANDBOX_RUN_DIR: &str = "/sandbox/run";
/// How long a dropped run may take to end: cancellation should end it at
/// once, and the 30 s deadline ends it in any case.
const TEARDOWN_DEADLINE: Duration = Duration::from_secs(40);
/// How long the service may take to come back after `docker start`.
const RESTART_DEADLINE: Duration = Duration::from_secs(120);

const FS_PROBES: &str = include_str!("fixtures/code_execution/fs.ts");
const NET_PROBES: &str = include_str!("fixtures/code_execution/net.ts");
const RUN_PROBES: &str = include_str!("fixtures/code_execution/run.ts");
const DOS_PROBE: &str = include_str!("fixtures/code_execution/dos.ts");

/// Tests that need the service up hold the read side; the one that stops it
/// holds the write side.
static SERVICE: LazyLock<RwLock<()>> = LazyLock::new(|| RwLock::new(()));

#[tokio::test]
#[ignore = "requires `just local-e2e-rust` with the code execution service"]
async fn a_program_runs_in_the_sandbox_and_reads_through_the_sdk() -> anyhow::Result<()> {
    let _service = SERVICE.read().await;
    let mcp = Mcp::connect().await?;
    let receipt = mcp
        .execute_code(
            r#"export async function main({ macro }: CodeContext) {
  const documents: string[] = [];
  for await (const document of macro.documents.recent({ pageSize: 1 })) {
    documents.push(document.id);
    break;
  }
  return { data: { cwd: Deno.cwd(), documents: documents.length } };
}
"#,
            None,
        )
        .await?;
    ensure!(
        receipt["status"] == "succeeded",
        "the program should succeed: {receipt}"
    );
    let data = &receipt["result"]["data"];
    ensure!(
        data["cwd"] == SANDBOX_RUN_DIR,
        "the program should run in the sandbox's run directory: {receipt}"
    );
    ensure!(
        data["documents"].as_u64().is_some(),
        "the SDK read should come back: {receipt}"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires `just local-e2e-rust` with the code execution service"]
async fn every_escape_probe_fails() -> anyhow::Result<()> {
    let _service = SERVICE.read().await;
    let mcp = Mcp::connect().await?;
    let mut escaped = Vec::new();
    for (name, source) in [("fs", FS_PROBES), ("net", NET_PROBES), ("run", RUN_PROBES)] {
        let receipt = mcp.execute_code(source, None).await?;
        ensure!(
            receipt["status"] == "succeeded",
            "the {name} probes should finish: {receipt}"
        );
        let data = &receipt["result"]["data"];
        let probes = data["probes"]
            .as_object()
            .with_context(|| format!("the {name} probes returned no probes: {receipt}"))?;
        ensure!(!probes.is_empty(), "the {name} probes ran nothing");
        for (probe, outcome) in probes {
            let outcome = outcome.as_str().unwrap_or_default();
            if !outcome.starts_with("ERR") {
                escaped.push(format!("{name}/{probe}: {outcome}"));
            }
        }
        println!("{name} probes: {}", serde_json::to_string_pretty(data)?);
    }
    ensure!(escaped.is_empty(), "probes that got out: {escaped:#?}");
    Ok(())
}

#[tokio::test]
#[ignore = "requires `just local-e2e-rust` with the code execution service"]
async fn memory_and_scratch_floods_end_at_the_memory_limit() -> anyhow::Result<()> {
    let _service = SERVICE.read().await;
    let mcp = Mcp::connect().await?;
    let receipt = mcp.execute_code(DOS_PROBE, None).await?;
    ensure!(
        receipt["status"] == "failed",
        "the flood should fail at a limit: {receipt}"
    );
    let error = receipt["error"].as_str().unwrap_or_default();
    ensure!(
        error.contains("memory"),
        "the flood should fail with the memory limit: {receipt}"
    );

    // The service and the next run are unaffected.
    let after = mcp
        .execute_code(
            "export async function main(_: CodeContext) { return { data: 1 }; }\n",
            None,
        )
        .await?;
    ensure!(
        after["status"] == "succeeded",
        "a run after the flood should succeed: {after}"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires `just local-e2e-rust` with the code execution service"]
async fn a_dropped_call_tears_its_sandbox_down() -> anyhow::Result<()> {
    let _service = SERVICE.read().await;
    let mcp = Mcp::connect().await?;
    let health = CodeExecutionHealth::from_config(&mcp.config)?;
    // The client gives up after three seconds and drops the connection; the
    // harness cancels the run, and the service kills and reaps it.
    let dropped = mcp
        .execute_code(
            "export async function main(_: CodeContext) { while (true) {} }\n",
            Some(Duration::from_secs(3)),
        )
        .await;
    ensure!(
        dropped.is_err(),
        "the endless program should not answer: {dropped:?}"
    );

    let started = Instant::now();
    loop {
        let live = health.live_sandboxes().await?;
        if live == 0 {
            return Ok(());
        }
        if started.elapsed() > TEARDOWN_DEADLINE {
            bail!("{live} sandboxes still run {TEARDOWN_DEADLINE:?} after the call was dropped");
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

#[tokio::test]
#[ignore = "requires `just local-e2e-rust` with the code execution service; stops and restarts it"]
async fn runs_fail_closed_when_the_service_is_down() -> anyhow::Result<()> {
    let _service = SERVICE.write().await;
    let mcp = Mcp::connect().await?;
    let health = CodeExecutionHealth::from_config(&mcp.config)?;
    let container = Container::of_service(&mcp.config, CODE_EXECUTION_SERVICE)?;

    container.docker("stop")?;
    let outcome = mcp
        .execute_code(
            "export async function main(_: CodeContext) { return { data: Deno.cwd() }; }\n",
            None,
        )
        .await;
    let restart = container.docker("start");
    let back = health.wait_until_up(RESTART_DEADLINE).await;

    let receipt = outcome?;
    ensure!(
        receipt["status"] == "failed",
        "a run with the service down must fail, never run in the harness: {receipt}"
    );
    let error = receipt["error"].as_str().unwrap_or_default();
    ensure!(
        error.contains("unavailable"),
        "the failure should say code execution is unavailable: {receipt}"
    );
    restart?;
    back
}

/// A public MCP client over streamable HTTP, signed in as the seeded user.
struct Mcp {
    config: LocalE2eConfig,
    http: Client,
    url: String,
    token: String,
    session: Option<String>,
}

impl Mcp {
    async fn connect() -> anyhow::Result<Self> {
        let config = LocalE2eConfig::load()?;
        let seed = LocalE2eSeed::from_config(&config)?;
        let user = seed
            .user_by_email(&seed.manifest.user.email)
            .context("the manifest's user is not seeded")?;
        let token = encode_local_jwt_with(&config, LocalJwtOptions::new(user))?;
        let url = config
            .get("LOCAL_E2E_MCP_URL")
            .unwrap_or(DEFAULT_MCP_URL)
            .to_owned();
        let mut mcp = Self {
            config,
            http: http::http_client()?,
            url,
            token,
            session: None,
        };
        let response = mcp
            .post(
                json!({
                    "jsonrpc": "2.0",
                    "id": 0,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": PROTOCOL_VERSION,
                        "capabilities": {},
                        "clientInfo": { "name": "local_e2e", "version": "1" },
                    },
                }),
                None,
            )
            .await?;
        mcp.session = response
            .headers()
            .get("mcp-session-id")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        read_reply(response, 0).await?;
        mcp.post(
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            None,
        )
        .await?
        .error_for_status()
        .context("initialized notification")?;
        Ok(mcp)
    }

    /// Run `source` with `ExecuteCode` and return its receipt. The call
    /// starts its own sampled trace, printed so the run can be found in Tempo
    /// (harness `code_execution.run` through the service to the egress).
    async fn execute_code(&self, source: &str, timeout: Option<Duration>) -> anyhow::Result<Value> {
        let id = 1;
        let trace_id = uuid::Uuid::now_v7().simple().to_string();
        let span_id = &uuid::Uuid::now_v7().simple().to_string()[16..];
        println!("ExecuteCode trace {trace_id}");
        let response = self
            .post_traced(
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "method": "tools/call",
                    "params": {
                        "name": "ExecuteCode",
                        "arguments": { "source": source },
                    },
                }),
                timeout,
                Some(format!("00-{trace_id}-{span_id}-01")),
            )
            .await?;
        let reply = read_reply(response, id).await?;
        let result = &reply["result"];
        if let Some(receipt) = result.get("structuredContent") {
            return Ok(receipt.clone());
        }
        let text = result["content"][0]["text"]
            .as_str()
            .with_context(|| format!("ExecuteCode returned no receipt: {reply}"))?;
        serde_json::from_str(text).with_context(|| format!("ExecuteCode's receipt: {text}"))
    }

    async fn post(
        &self,
        body: Value,
        timeout: Option<Duration>,
    ) -> anyhow::Result<reqwest::Response> {
        self.post_traced(body, timeout, None).await
    }

    async fn post_traced(
        &self,
        body: Value,
        timeout: Option<Duration>,
        traceparent: Option<String>,
    ) -> anyhow::Result<reqwest::Response> {
        let mut request = self
            .http
            .post(&self.url)
            .bearer_auth(&self.token)
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", PROTOCOL_VERSION)
            .json(&body);
        if let Some(session) = &self.session {
            request = request.header("mcp-session-id", session);
        }
        if let Some(timeout) = timeout {
            request = request.timeout(timeout);
        }
        if let Some(traceparent) = traceparent {
            request = request.header("traceparent", traceparent);
        }
        request
            .send()
            .await
            .with_context(|| format!("POST {}", self.url))
    }
}

/// The JSON-RPC reply with `id`, from a JSON body or an event stream.
async fn read_reply(response: reqwest::Response, id: u64) -> anyhow::Result<Value> {
    let status = response.status();
    let event_stream = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/event-stream"));
    let body = response.text().await.context("reading the MCP reply")?;
    ensure!(status.is_success(), "MCP answered {status}: {body}");
    let messages: Vec<Value> = if event_stream {
        body.lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .filter_map(|data| serde_json::from_str(data.trim()).ok())
            .collect()
    } else {
        vec![serde_json::from_str(&body).with_context(|| format!("MCP reply: {body}"))?]
    };
    messages
        .into_iter()
        .find(|message| message["id"] == id)
        .with_context(|| format!("no reply to request {id} in: {body}"))
}

/// The code execution service's `GET /health`.
struct CodeExecutionHealth {
    http: Client,
    url: String,
}

impl CodeExecutionHealth {
    fn from_config(config: &LocalE2eConfig) -> anyhow::Result<Self> {
        let base = config
            .get("LOCAL_E2E_CODE_EXECUTION_HEALTH_URL")
            .unwrap_or(DEFAULT_CODE_EXECUTION_HEALTH_URL);
        Ok(Self {
            http: Client::builder().timeout(Duration::from_secs(5)).build()?,
            url: format!("{}/health", base.trim_end_matches('/')),
        })
    }

    /// Sandboxes taken for runs and not yet torn down (warm pool members
    /// excluded).
    async fn live_sandboxes(&self) -> anyhow::Result<u64> {
        let health: Value = self
            .http
            .get(&self.url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("the health answer is not JSON")?;
        health["live_sandboxes"]
            .as_u64()
            .with_context(|| format!("no live_sandboxes in the health answer: {health}"))
    }

    async fn wait_until_up(&self, deadline: Duration) -> anyhow::Result<()> {
        let started = Instant::now();
        loop {
            let up = self
                .http
                .get(&self.url)
                .send()
                .await
                .is_ok_and(|response| response.status().is_success());
            if up {
                return Ok(());
            }
            if started.elapsed() > deadline {
                bail!("the code execution service is not healthy {deadline:?} after a restart");
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}

/// One Compose service's container in the stack under test.
struct Container {
    id: String,
}

impl Container {
    fn of_service(config: &LocalE2eConfig, service: &str) -> anyhow::Result<Self> {
        let project = config
            .get("LOCAL_E2E_COMPOSE_PROJECT")
            .or_else(|| config.get("COMPOSE_PROJECT_NAME"))
            .unwrap_or(DEFAULT_COMPOSE_PROJECT);
        let output = Command::new("docker")
            .args(["ps", "-aq"])
            .arg(format!(
                "--filter=label=com.docker.compose.project={project}"
            ))
            .arg(format!(
                "--filter=label=com.docker.compose.service={service}"
            ))
            .output()
            .context("running docker ps")?;
        ensure!(output.status.success(), "docker ps failed");
        let id = String::from_utf8(output.stdout)?.trim().to_owned();
        ensure!(
            !id.is_empty() && !id.contains('\n'),
            "expected one {service} container in Compose project {project}, found {id:?}"
        );
        Ok(Self { id })
    }

    fn docker(&self, verb: &str) -> anyhow::Result<()> {
        let status = Command::new("docker")
            .args([verb, &self.id])
            .status()
            .with_context(|| format!("running docker {verb}"))?;
        ensure!(status.success(), "docker {verb} {} failed", self.id);
        Ok(())
    }
}
