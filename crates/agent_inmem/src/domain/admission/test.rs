use std::sync::Arc;

use super::*;
use crate::testing::TestAdmission;
use agent_api_keys::domain::NoAgentKeys;
use ai_billing::domain::DenyReason;
use macro_user_id::user_id::MacroUserIdStr;

const MODEL: &str = "anthropic/claude-opus-5-5";

fn funding(result: Result<(), AiAdmissionError>) -> (SessionFunding, Arc<TestAdmission>) {
    let admission = Arc::new(TestAdmission::new(result));
    (
        SessionFunding::new(Arc::new(NoAgentKeys), admission.clone()),
        admission,
    )
}

#[tokio::test]
async fn turns_use_the_trusted_owner_and_agent_session_feature() {
    let owner = Owner::User(MacroUserIdStr::try_from_email("owner@macro.com").unwrap());
    for result in [
        Ok(()),
        Err(AiAdmissionError::Denied(DenyReason::AllowanceExhausted)),
        Err(AiAdmissionError::Unavailable),
    ] {
        let (funding, admission) = funding(result);
        let funded = fund_turn(&funding, &owner, None, AiFeature::AgentSession, MODEL).await;
        match result {
            Ok(()) => assert!(funded.unwrap().agent_key().is_none()),
            Err(expected) => assert!(
                matches!(funded, Err(TurnFundingError::Admission(error)) if error == expected)
            ),
        }
        assert_eq!(
            *admission.calls.lock().unwrap(),
            vec![("macro|owner@macro.com".to_owned(), AiFeature::AgentSession)]
        );
    }
    assert!(
        fund_turn(
            &crate::testing::admitting_funding(),
            &owner,
            None,
            AiFeature::AgentSession,
            MODEL
        )
        .await
        .is_ok()
    );
}

#[tokio::test]
async fn unsupported_owners_are_not_substituted_with_system_identity() {
    let (funding, admission) = funding(Ok(()));
    for owner in [
        Owner::Bot(bot_id::BotId::TEST_A),
        Owner::Team(macro_uuid::generate_uuid_v7()),
    ] {
        assert!(matches!(
            fund_turn(
                &funding,
                &owner,
                None,
                AiFeature::NonBillableAgentSession,
                MODEL
            )
            .await,
            Err(TurnFundingError::Admission(AiAdmissionError::Unavailable))
        ));
    }
    assert!(admission.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn turns_admit_as_the_feature_the_session_was_opened_with() {
    let owner = Owner::User(MacroUserIdStr::try_from_email("owner@macro.com").unwrap());
    let (funding, admission) = funding(Ok(()));
    let feature = session_feature(SessionBilling::NonBillable);
    assert!(
        fund_turn(&funding, &owner, None, feature, MODEL)
            .await
            .is_ok()
    );
    assert_eq!(
        *admission.calls.lock().unwrap(),
        vec![(
            "macro|owner@macro.com".to_owned(),
            AiFeature::NonBillableAgentSession
        )]
    );
    assert_eq!(
        session_feature(SessionBilling::default()),
        AiFeature::AgentSession
    );
}
