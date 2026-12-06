//! Code Mode as an agent session has it: the production ExecuteCode,
//! DescribeCodeTools and ReadCodeDocs tools, their descriptions and docs
//! routing, running programs in the pinned Deno against the eval's storage
//! stub instead of a deployment.

use crate::host::EvalHost;
use agent_code_mode::domain::{
    CodeModeError, CodeModeService, ExecutionCredentials, ExecutionId, ExecutionIdentity,
    ExecutionRecord, ExecutionStore, ExecutionTurns, Guidance, IssuedRun, select_documentation,
};
use agent_code_mode::inbound::toolset::{CodeModeToolContext, toolset};
use agent_session::domain::model::AgentSessionId;
use agent_session::testing::test_agent_session;
use async_trait::async_trait;
use code_execution::domain::{Egress, ExecutionService, Limits, RunEnvironment, SdkEndpoints};
use code_execution::outbound::deno::DenoRunner;
use code_execution::outbound::deno::check::DenoChecker;
use cognition::domain::{
    Cognition, DecisionRequest, DecisionResponse, GenerateObjectRequest, GenerateObjectResponse,
    RoutingRequest,
};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

/// The turn every eval program runs in.
pub const TURN: macro_uuid::Uuid = macro_uuid::Uuid::from_u128(0x0e7a1);

/// The SDK entities the docs routing selects for a deck request, in place of
/// Jev's ranking (a paid model call): the deck's own entity and documents.
const ROUTED_ENTITIES: &[&str] = &["presentations", "documents"];

/// The invocation context the harness prefixes to a prompt
/// (`agent_runtime_protocol::domain::action`), which ExecuteCode's
/// `turn_id` is copied from.
pub fn invocation() -> String {
    format!(
        "<invocation turn_id=\"{TURN}\">Use this turn_id for ExecuteCode calls originating in this prompt. Never substitute another turn's ID for a stale call.</invocation>"
    )
}

/// The `<macro_sdk>` block the harness appends to a turn's message: the
/// catalog and the routed entities' indexes and guides.
pub async fn documentation(user: &MacroUserIdStr<'static>, request: &str) -> String {
    let cognition: Arc<dyn Cognition> = Arc::new(FixedRouting);
    select_documentation(
        user,
        RoutingRequest {
            latest: request,
            previous: None,
        },
        Some(&cognition),
        Guidance::Selected,
        &CancellationToken::new(),
    )
    .await
    .render()
}

/// Answers the docs routing's questions with [`ROUTED_ENTITIES`].
struct FixedRouting;

#[async_trait]
impl Cognition for FixedRouting {
    async fn generate_object(
        &self,
        _: &MacroUserIdStr<'static>,
        _: GenerateObjectRequest,
    ) -> Result<GenerateObjectResponse, rootcause::Report> {
        Err(rootcause::report!(
            "the eval routes docs without generating"
        ))
    }

    async fn decide(
        &self,
        _: &MacroUserIdStr<'static>,
        request: DecisionRequest,
    ) -> Result<DecisionResponse, rootcause::Report> {
        // Each question reads "Would the SDK entity <name> help with this request? …".
        let probabilities = request
            .questions
            .iter()
            .map(|(key, question)| {
                let name = question.split_whitespace().nth(4).unwrap_or_default();
                let relevant = ROUTED_ENTITIES.contains(&name);
                (key.clone(), if relevant { 0.9 } else { 0.1 })
            })
            .collect();
        Ok(DecisionResponse { probabilities })
    }
}

/// The pinned Deno: `PRESENTATION_EVAL_DENO`, else `deno` on `PATH`.
fn deno_binary() -> anyhow::Result<PathBuf> {
    if let Some(path) = std::env::var_os("PRESENTATION_EVAL_DENO") {
        return Ok(PathBuf::from(path));
    }
    let which = std::process::Command::new("which").arg("deno").output()?;
    anyhow::ensure!(
        which.status.success(),
        "Deno {} is needed: put it on PATH or set PRESENTATION_EVAL_DENO",
        code_execution::outbound::deno::DENO_VERSION
    );
    Ok(PathBuf::from(String::from_utf8(which.stdout)?.trim()))
}

/// Code Mode for one case: its tools' context, over the stub at `stub`.
pub struct CodeMode {
    /// What the code-mode tools run with.
    pub context: CodeModeToolContext,
    executions: Arc<MemoryExecutions>,
    _scratch: tempfile::TempDir,
}

impl CodeMode {
    /// Starts Deno and the code-mode service for the stub at `stub`.
    pub async fn start(host: &EvalHost, stub: SocketAddr) -> anyhow::Result<Self> {
        let scratch = tempfile::tempdir()?;
        let binary = deno_binary()?;
        let deno = DenoRunner::new(binary.clone(), scratch.path().join("runs"), 128)
            .await
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let checker = DenoChecker::new(binary, scratch.path().join("checks"), 1, 4, 64 * 1024)
            .await
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let runner = ExecutionService::new(Arc::new(deno), Arc::new(checker), Limits::default())
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let url = format!("http://{stub}");
        let executions = Arc::new(MemoryExecutions::default());
        let service = CodeModeService::new(
            Some(Arc::new(runner)),
            Arc::new(Credentials {
                hosts: [("storage", &url), ("static-files", &url)]
                    .into_iter()
                    .map(|(name, url)| (name.to_owned(), url.clone()))
                    .collect(),
            }),
            executions.clone(),
            Arc::new(Turn),
            host.images.clone(),
        );
        let session = test_agent_session(AgentSessionId::new_from_uuid(
            macro_uuid::Uuid::from_u128(0x5e55),
        ));
        Ok(Self {
            context: CodeModeToolContext {
                service: Arc::new(service),
                session,
                cognition: Some(Arc::new(FixedRouting)),
            },
            executions,
            _scratch: scratch,
        })
    }

    /// The whole module an execution ran, by its id.
    pub fn source(&self, execution_id: &str) -> Option<String> {
        self.executions
            .0
            .lock()
            .ok()?
            .get(execution_id)
            .map(|record| record.source.clone())
    }

    /// The code-mode tools.
    pub fn toolset() -> Arc<dyn ai_toolset::ToolSet<CodeModeToolContext> + Send + Sync> {
        Arc::new(toolset())
    }
}

/// Runs against the stub, as the session owner.
struct Credentials {
    hosts: BTreeMap<String, String>,
}

#[async_trait]
impl ExecutionCredentials for Credentials {
    async fn issue(
        &self,
        identity: &ExecutionIdentity,
        _: &str,
        _: CancellationToken,
    ) -> Result<IssuedRun, CodeModeError> {
        Ok(IssuedRun {
            environment: RunEnvironment {
                token: "eval-run-token".into(),
                session_id: Some(identity.session.as_uuid()),
                execution_id: Some(identity.execution.as_uuid()),
                endpoints: SdkEndpoints {
                    hosts: self.hosts.clone(),
                    web_app_url: "https://macro.com".into(),
                },
                egress: Egress::Direct,
                ..RunEnvironment::default()
            },
            acting_user: identity.owner.clone(),
        })
    }
}

/// The eval's one turn is always active.
struct Turn;

#[async_trait]
impl ExecutionTurns for Turn {
    async fn active(&self, _: AgentSessionId) -> Result<Option<macro_uuid::Uuid>, CodeModeError> {
        Ok(Some(TURN))
    }
}

/// Execution records, for revisions of an earlier program.
#[derive(Default)]
struct MemoryExecutions(Mutex<HashMap<String, ExecutionRecord>>);

#[async_trait]
impl ExecutionStore for MemoryExecutions {
    async fn create(
        &self,
        _: AgentSessionId,
        record: &ExecutionRecord,
    ) -> Result<(), CodeModeError> {
        let mut records = self.0.lock().map_err(|_| CodeModeError::Unavailable)?;
        let key = record.execution_id.to_string();
        if records.contains_key(&key) {
            return Err(CodeModeError::Duplicate);
        }
        records.insert(key, record.clone());
        Ok(())
    }

    async fn save(&self, _: AgentSessionId, record: &ExecutionRecord) -> Result<(), CodeModeError> {
        if let Ok(mut records) = self.0.lock() {
            records.insert(record.execution_id.to_string(), record.clone());
        }
        Ok(())
    }

    async fn get(
        &self,
        _: AgentSessionId,
        execution: ExecutionId,
    ) -> Result<ExecutionRecord, CodeModeError> {
        self.0
            .lock()
            .ok()
            .and_then(|records| records.get(&execution.to_string()).cloned())
            .ok_or(CodeModeError::NotFound)
    }
}

#[cfg(test)]
mod test;
