use super::*;

#[tokio::test]
async fn a_harness_with_no_slot_store_fails_rather_than_run_uncapped() {
    let teammate = MacroUserIdStr::try_from_email("ada@agents.example.com").unwrap();
    let session = AgentSessionId::new();

    assert!(UnconfiguredFanout.is_teammate(&teammate).await.is_err());
    assert!(UnconfiguredFanout.claim(&teammate, session).await.is_err());
    assert!(UnconfiguredFanout.waiting_teammates(1).await.is_err());
}
