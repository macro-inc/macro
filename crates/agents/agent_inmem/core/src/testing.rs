//! Test doubles shared by this crate's tests.

use agent_loop::{AgentError, StreamPart};
use ai_billing_core::{AdmissionFuture, AiAdmissionError, AiAdmissionService};
use ai_usage_core::AiFeature;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Mutex;
use tokio::sync::mpsc;

use crate::engine::{AgentIdentity, TurnEngine, TurnRequest};

/// Mutable admission result, recording the trusted identity and feature.
pub struct TestAdmission {
    pub result: Mutex<Result<(), AiAdmissionError>>,
    pub calls: Mutex<Vec<(String, AiFeature)>>,
}

impl TestAdmission {
    pub fn new(result: Result<(), AiAdmissionError>) -> Self {
        Self {
            result: Mutex::new(result),
            calls: Mutex::new(Vec::new()),
        }
    }
}

/// Funding that admits every turn and knows no keys.
pub fn admitting_funding() -> agent_api_keys_core::SessionFunding {
    agent_api_keys_core::SessionFunding::new(
        std::sync::Arc::new(agent_api_keys_core::NoAgentKeys),
        std::sync::Arc::new(ai_billing_core::DisabledAiAdmissionService),
    )
}

/// What tests' turns run on: Macro usage, admitted by disabled admission.
pub fn macro_funding() -> agent_api_keys_core::TurnFunding {
    let owner = MacroUserIdStr::try_from_email("owner@macro.com").expect("a valid user id");
    futures::executor::block_on(admitting_funding().fund_turn(
        None,
        &owner,
        AiFeature::AgentSession,
        "test-model",
    ))
    .expect("disabled admission admits every turn")
}

impl AiAdmissionService for TestAdmission {
    fn admit<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'_>,
        feature: AiFeature,
    ) -> AdmissionFuture<'a> {
        self.calls.lock().unwrap().push((user.to_string(), feature));
        let result = *self.result.lock().unwrap();
        Box::pin(async move { result })
    }
}

/// Real disabled policy around unavailable billing: no admission path may touch it.
pub fn disabled_admission() -> std::sync::Arc<dyn AiAdmissionService> {
    std::sync::Arc::new(ai_billing_core::BillingAdmissionService::new(
        std::sync::Arc::new(UnavailableBilling),
        ai_usage_core::AiUsageEnforcement::Disabled,
    ))
}

struct UnavailableBilling;

impl ai_billing_core::BillingService for UnavailableBilling {
    async fn change_plan(
        &self,
        _: &MacroUserIdStr<'_>,
        _: ai_billing_core::plan_change::PlanChange,
    ) -> ai_billing_core::Result<()> {
        panic!("this use case must not change plans")
    }

    async fn check_allowance(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> ai_billing_core::Result<ai_billing_core::AllowanceDecision> {
        panic!("disabled policy must not contact unavailable billing")
    }

    async fn allowance_position(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> ai_billing_core::Result<ai_billing_core::AllowancePosition> {
        panic!("disabled policy must not contact unavailable billing")
    }

    async fn snapshot(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> ai_billing_core::Result<ai_billing_core::UsageSnapshot> {
        panic!("admission must not fetch snapshots")
    }

    async fn settle(&self, _: &MacroUserIdStr<'_>) -> ai_billing_core::Result<()> {
        panic!("admission must not settle")
    }

    async fn update_overage(
        &self,
        _: &MacroUserIdStr<'_>,
        _: bool,
        _: i64,
    ) -> ai_billing_core::Result<ai_billing_core::UsageSnapshot> {
        panic!("admission must not change settings")
    }

    async fn update_auto_reload(
        &self,
        _: &MacroUserIdStr<'_>,
        _: bool,
        _: ai_billing_core::AutoReloadThresholds,
    ) -> ai_billing_core::Result<ai_billing_core::UsageSnapshot> {
        panic!("admission must not change settings")
    }

    async fn purchase_credits(
        &self,
        _: &MacroUserIdStr<'_>,
        _: i64,
    ) -> ai_billing_core::Result<ai_billing_core::CreditPurchase> {
        panic!("admission must not purchase credits")
    }

    async fn create_credit_checkout(
        &self,
        _: &MacroUserIdStr<'_>,
        _: i64,
        _: String,
        _: String,
    ) -> ai_billing_core::Result<String> {
        panic!("admission must not purchase credits")
    }

    async fn apply_credit_purchase(
        &self,
        _: &MacroUserIdStr<'_>,
        _: i64,
        _: &str,
    ) -> ai_billing_core::Result<()> {
        panic!("admission must not apply credits")
    }

    async fn sync_period(
        &self,
        _: &MacroUserIdStr<'_>,
        _: chrono::DateTime<chrono::Utc>,
        _: chrono::DateTime<chrono::Utc>,
        _: Option<ai_billing_core::period::SubscriptionPeriod>,
    ) -> ai_billing_core::Result<()> {
        panic!("admission must not sync periods")
    }

    async fn mark_overage_invoice(&self, _: &str, _: bool) -> ai_billing_core::Result<()> {
        panic!("admission must not handle invoices")
    }

    async fn mark_credit_reload_invoice(
        &self,
        _: &str,
        _: Option<macro_uuid::Uuid>,
        _: bool,
    ) -> ai_billing_core::Result<()> {
        panic!("admission must not handle invoices")
    }
}

/// Models advertised by shared test engines.
pub const TEST_MODELS: &[&str] = &[
    "anthropic/claude-sonnet-5-5",
    "other-model",
    ai_chat_core::models::FREE_MODEL,
];

/// An engine that plays back a script of parts for every turn.
pub struct ScriptedEngine {
    script: Vec<StreamPart>,
    /// One entry per turn the engine has been asked to run.
    requests: std::sync::Mutex<Vec<RecordedTurn>>,
}

/// What one turn asked of the engine, as far as tests care.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedTurn {
    pub purpose: crate::engine::TurnPurpose,
    /// Model the turn was to run on.
    pub model: String,
    /// Reasoning effort the turn was to use.
    pub reasoning_effort: agent_loop::ReasoningEffort,
    /// Provider speed selected for this turn.
    pub speed: agent_loop::ModelSpeed,
    /// The conversation, flattened to text per message.
    pub messages: Vec<String>,
    /// Every image URL attached across the conversation, in order.
    pub images: Vec<String>,
    /// The session's instructions, as handed to the engine.
    pub instructions: Option<String>,
    /// Who the agent is, as handed to the engine.
    pub identity: Option<AgentIdentity>,
    /// The agent whose own key the turn ran on, if any.
    pub agent_key: Option<macro_uuid::Uuid>,
    /// What the turn's usage is metered as.
    pub feature: AiFeature,
    /// Whether the turn came with Gemini replay history.
    pub gemini: bool,
}

impl ScriptedEngine {
    pub fn new(script: Vec<StreamPart>) -> Self {
        Self {
            script,
            requests: std::sync::Mutex::new(Vec::new()),
        }
    }

    pub fn requests(&self) -> Vec<RecordedTurn> {
        self.requests.lock().expect("requests lock").clone()
    }
}

impl TurnEngine for ScriptedEngine {
    fn supported_models(&self) -> &[&str] {
        TEST_MODELS
    }

    fn run_turn(&self, request: TurnRequest) -> mpsc::Receiver<Result<StreamPart, AgentError>> {
        self.requests
            .lock()
            .expect("requests lock")
            .push(RecordedTurn {
                purpose: request.purpose,
                feature: request.feature,
                model: request.model.clone(),
                reasoning_effort: request.reasoning_effort,
                speed: request.speed,
                messages: request
                    .messages
                    .iter()
                    .map(|message| message.content.message_text_with_tools())
                    .collect(),
                images: request
                    .messages
                    .iter()
                    .filter_map(|message| message.attachments.as_ref())
                    .flat_map(|attachments| attachments.parts().iter())
                    .filter_map(|resolved| resolved.as_ref().ok())
                    .flat_map(|content| content.content.iter())
                    .filter_map(|part| match part {
                        attachment::AttachmentPart::Image(
                            attachment::image::ImageData::StaticUrl(url),
                        ) => Some(url.clone()),
                        _ => None,
                    })
                    .collect(),
                instructions: request.instructions.clone(),
                identity: request.identity.clone(),
                agent_key: request.funding.agent_key().map(|key| key.bot_id),
                gemini: request.gemini.is_some(),
            });
        let (parts, receiver) = mpsc::channel(64);
        let script = self.script.clone();
        tokio::spawn(async move {
            for part in script {
                if parts.send(Ok(part)).await.is_err() {
                    break;
                }
            }
        });
        receiver
    }
}

/// An engine that never produces anything until cancelled.
pub struct HangingEngine;

impl TurnEngine for HangingEngine {
    fn supported_models(&self) -> &[&str] {
        TEST_MODELS
    }

    fn run_turn(&self, request: TurnRequest) -> mpsc::Receiver<Result<StreamPart, AgentError>> {
        let (parts, receiver) = mpsc::channel(1);
        tokio::spawn(async move {
            request.cancel.cancelled().await;
            drop(parts);
        });
        receiver
    }
}

/// Mutable plan lookup used to exercise upgrades, downgrades, and lookup errors.
pub struct TestModelAccess {
    pub result:
        Mutex<Result<crate::model_access::ModelAccess, crate::model_access::ModelAccessError>>,
    pub owners: Mutex<Vec<model_owner::Owner>>,
}

impl TestModelAccess {
    pub fn new(access: crate::model_access::ModelAccess) -> Self {
        Self {
            result: Mutex::new(Ok(access)),
            owners: Mutex::new(Vec::new()),
        }
    }

    pub fn paid() -> Self {
        Self::new(crate::model_access::ModelAccess::Paid)
    }
}

#[async_trait::async_trait]
impl crate::model_access::InMemModelAccess for TestModelAccess {
    async fn access(
        &self,
        owner: &model_owner::Owner,
    ) -> Result<crate::model_access::ModelAccess, crate::model_access::ModelAccessError> {
        self.owners.lock().unwrap().push(owner.clone());
        *self.result.lock().unwrap()
    }
}
