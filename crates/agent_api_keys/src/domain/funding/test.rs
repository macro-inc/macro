use std::sync::Mutex;

use ai_billing::{AdmissionFuture, DenyReason};

use super::*;
use crate::domain::ProviderApiKey;

/// What the agent's key lookup answers.
#[derive(Clone, Copy)]
enum Key {
    Anthropic,
    None,
    Unreadable,
}

#[async_trait::async_trait]
impl AgentKeys for Key {
    async fn usable_provider(
        &self,
        _bot_id: Uuid,
        _user: &MacroUserIdStr<'_>,
    ) -> crate::domain::Result<Option<ModelProvider>> {
        match self {
            Key::Anthropic => Ok(Some(ModelProvider::Anthropic)),
            Key::None => Ok(None),
            Key::Unreadable => Err(AgentKeyError::Cipher),
        }
    }

    async fn usable_key(
        &self,
        bot_id: Uuid,
        _user: &MacroUserIdStr<'_>,
    ) -> crate::domain::Result<Option<UsableAgentKey>> {
        match self {
            Key::Anthropic => Ok(Some(UsableAgentKey {
                bot_id,
                key: ProviderApiKey::parse(ModelProvider::Anthropic, "sk-ant-api03-abc")
                    .expect("valid key"),
            })),
            Key::None => Ok(None),
            Key::Unreadable => Err(AgentKeyError::Cipher),
        }
    }
}

/// Billing that answers `verdict` and counts what it was asked.
struct Billing {
    verdict: Option<AiAdmissionError>,
    calls: Mutex<Vec<AiFeature>>,
}

impl AiAdmissionService for Billing {
    fn admit<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'_>,
        feature: AiFeature,
    ) -> AdmissionFuture<'a> {
        self.calls.lock().unwrap().push(feature);
        let verdict = self.verdict;
        Box::pin(async move { verdict.map_or(Ok(()), Err) })
    }
}

fn funding(key: Key, verdict: Option<AiAdmissionError>) -> (SessionFunding, Arc<Billing>) {
    let billing = Arc::new(Billing {
        verdict,
        calls: Mutex::new(Vec::new()),
    });
    (SessionFunding::new(Arc::new(key), billing.clone()), billing)
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id")
}

fn denied() -> AiAdmissionError {
    AiAdmissionError::Denied(DenyReason::AllowanceExhausted)
}

const AGENT: Option<Uuid> = Some(Uuid::nil());
const CLAUDE: &str = "anthropic/claude-opus-5-5";

#[tokio::test]
async fn work_on_a_usable_key_never_asks_the_allowance() {
    let (funding, billing) = funding(Key::Anthropic, Some(denied()));
    assert_eq!(
        funding
            .admit(AGENT, &owner(), AiFeature::AgentSession)
            .await
            .unwrap(),
        Funder::AgentKey(ModelProvider::Anthropic)
    );
    let turn = funding
        .fund_turn(AGENT, &owner(), AiFeature::AgentSession, CLAUDE)
        .await
        .unwrap();
    assert_eq!(turn.provider(), Some(ModelProvider::Anthropic));
    assert!(turn.agent_key().is_some());
    assert!(billing.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn work_without_a_key_is_admitted_as_its_feature() {
    let (funding, billing) = funding(Key::None, None);
    assert_eq!(
        funding
            .admit(AGENT, &owner(), AiFeature::AgentSession)
            .await
            .unwrap(),
        Funder::Macro
    );
    let turn = funding
        .fund_turn(None, &owner(), AiFeature::NonBillableAgentSession, CLAUDE)
        .await
        .unwrap();
    assert!(turn.agent_key().is_none());
    assert!(turn.serves("google/gemini-4-hydrogen"));
    assert_eq!(
        *billing.calls.lock().unwrap(),
        [AiFeature::AgentSession, AiFeature::NonBillableAgentSession]
    );
}

#[tokio::test]
async fn work_without_a_key_is_refused_when_the_allowance_is() {
    let (funding, _) = funding(Key::None, Some(denied()));
    assert_eq!(
        funding
            .admit(AGENT, &owner(), AiFeature::AgentSession)
            .await,
        Err(denied())
    );
    assert!(matches!(
        funding
            .fund_turn(AGENT, &owner(), AiFeature::AgentSession, CLAUDE)
            .await,
        Err(TurnFundingError::Admission(error)) if error == denied()
    ));
}

#[tokio::test]
async fn an_unreadable_key_is_unavailable_and_never_charged() {
    let (funding, billing) = funding(Key::Unreadable, None);
    assert_eq!(
        funding
            .admit(AGENT, &owner(), AiFeature::AgentSession)
            .await,
        Err(AiAdmissionError::Unavailable)
    );
    assert!(matches!(
        funding
            .fund_turn(AGENT, &owner(), AiFeature::AgentSession, CLAUDE)
            .await,
        Err(TurnFundingError::KeyUnavailable(_))
    ));
    assert!(billing.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_keyed_turn_on_another_providers_model_is_refused_not_charged() {
    let (funding, billing) = funding(Key::Anthropic, None);
    let refused = funding
        .fund_turn(AGENT, &owner(), AiFeature::AgentSession, "openai/gpt-6")
        .await;
    assert!(matches!(
        refused,
        Err(TurnFundingError::WrongModel(ModelProvider::Anthropic))
    ));
    assert!(billing.calls.lock().unwrap().is_empty());
}
