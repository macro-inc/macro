//! Refreshes' view of routines: read and run as their owner through the
//! scheduled-action service's own routes, as an internal caller acting for
//! that owner, so a page's run takes exactly the path "Run now" takes.

#[cfg(test)]
mod test;

use std::time::Duration;

use artifacts::domain::error::ArtifactError;
use artifacts::domain::refresh::models::{RoutineFacts, RunRefusal, RunStart};
use artifacts::domain::refresh::ports::OwnerRoutines;
use chrono::{DateTime, TimeDelta, Utc};
use macro_authorization::{INTERNAL_API_KEY_HEADER, INTERNAL_MACRO_USER_ID_HEADER};
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::{Client, Method, StatusCode, Url};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

/// How long one call to the scheduler may take.
const TIMEOUT: Duration = Duration::from_secs(10);

/// How long a claimed run may hold a routine before the scheduler counts it
/// as gone (`MAX_ACTION_TIME` in `scheduled_action`).
const MAX_RUN_TIME: TimeDelta = TimeDelta::minutes(20);

fn internal(error: impl std::fmt::Display) -> ArtifactError {
    ArtifactError::Internal(anyhow::anyhow!("routine service: {error}"))
}

/// Routines through the scheduled-action service.
#[derive(Clone)]
pub(crate) struct DssOwnerRoutines {
    client: Client,
    base: Url,
    key: String,
}

impl DssOwnerRoutines {
    /// Calls to the scheduler at `base` (`ScheduledActionServiceUrl`) with
    /// the internal key.
    pub(crate) fn new(base: &str, key: String) -> anyhow::Result<Self> {
        Ok(Self {
            client: Client::builder().timeout(TIMEOUT).build()?,
            base: Url::parse(&format!("{}/", base.trim_end_matches('/')))?,
            key,
        })
    }

    async fn send(
        &self,
        owner: &MacroUserIdStr<'static>,
        method: Method,
        path: &str,
    ) -> Result<reqwest::Response, ArtifactError> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        self.client
            .request(method, self.base.join(path).map_err(internal)?)
            .headers(headers)
            .header(INTERNAL_API_KEY_HEADER, &self.key)
            .header(INTERNAL_MACRO_USER_ID_HEADER, owner.as_ref())
            .send()
            .await
            .map_err(internal)
    }
}

/// The fields of a routine (`ScheduledActionResponse`) a refresh reads.
#[derive(Deserialize)]
struct WireRoutine {
    owner: String,
    name: String,
    enabled: bool,
    configuration_revision: i64,
    #[serde(default)]
    claimed: Option<DateTime<Utc>>,
    #[serde(default)]
    task: Value,
}

/// The fields of a finished run (`ExecutionRecordResponse`) a refresh reads.
#[derive(Deserialize)]
struct WireRun {
    start_time: DateTime<Utc>,
}

/// The apps a stored task lists, by display name, and whether any step
/// hands the run to a model. A task without steps is a single agent task.
fn task_facts(task: &Value) -> (Vec<String>, bool) {
    let apps = task
        .get("mcp_servers")
        .and_then(Value::as_array)
        .map(|servers| {
            servers
                .iter()
                .filter_map(|server| {
                    server
                        .get("server_name")
                        .or_else(|| server.get("app_slug"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default();
    let has_agent_step = match task.get("steps").and_then(Value::as_array) {
        Some(steps) => steps
            .iter()
            .any(|step| step.get("type").and_then(Value::as_str) == Some("agent")),
        None => true,
    };
    (apps, has_agent_step)
}

impl OwnerRoutines for DssOwnerRoutines {
    #[tracing::instrument(name = "artifact.refresh.read_routine", skip_all, fields(routine_id = %routine_id), err)]
    async fn routine(
        &self,
        owner: &MacroUserIdStr<'static>,
        routine_id: Uuid,
    ) -> Result<Option<RoutineFacts>, ArtifactError> {
        let response = self
            .send(
                owner,
                Method::GET,
                &format!("scheduled-actions/{routine_id}"),
            )
            .await?;
        match response.status() {
            status if status.is_success() => {}
            StatusCode::NOT_FOUND | StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED => {
                return Ok(None);
            }
            status => return Err(internal(format!("reading a routine answered {status}"))),
        }
        let routine: WireRoutine = response.json().await.map_err(internal)?;

        let history = self
            .send(
                owner,
                Method::GET,
                &format!("scheduled-actions/{routine_id}/history"),
            )
            .await?;
        if !history.status().is_success() {
            return Err(internal(format!(
                "reading a routine's runs answered {}",
                history.status()
            )));
        }
        let runs: Vec<WireRun> = history.json().await.map_err(internal)?;

        // A claim younger than the longest run is a run in progress; it
        // started when it was claimed, before any finished run it outlasts.
        let now = Utc::now();
        let running = routine
            .claimed
            .filter(|claimed| now - *claimed < MAX_RUN_TIME);
        let last_started_at = runs.iter().map(|run| run.start_time).chain(running).max();
        let (apps, has_agent_step) = task_facts(&routine.task);
        Ok(Some(RoutineFacts {
            name: routine.name,
            owner: MacroUserIdStr::try_from(routine.owner).ok(),
            enabled: routine.enabled,
            revision: routine.configuration_revision,
            apps,
            has_agent_step,
            last_started_at,
            running: running.is_some(),
        }))
    }

    #[tracing::instrument(name = "artifact.refresh.run_now", skip_all, fields(routine_id = %routine_id, status = tracing::field::Empty), err)]
    async fn run_now(
        &self,
        owner: &MacroUserIdStr<'static>,
        routine_id: Uuid,
    ) -> Result<RunStart, ArtifactError> {
        let response = self
            .send(
                owner,
                Method::POST,
                &format!("scheduled-actions/{routine_id}/execute"),
            )
            .await?;
        let status = response.status();
        tracing::Span::current().record("status", status.as_u16());
        Ok(match status {
            status if status.is_success() => RunStart::Started,
            StatusCode::CONFLICT => RunStart::AlreadyRunning,
            StatusCode::PAYMENT_REQUIRED => RunStart::Refused(RunRefusal::AllowanceExhausted),
            StatusCode::UNPROCESSABLE_ENTITY => RunStart::Refused(RunRefusal::AppsNotConnected),
            StatusCode::SERVICE_UNAVAILABLE => RunStart::Refused(RunRefusal::Unavailable),
            status => return Err(internal(format!("starting a run answered {status}"))),
        })
    }
}
