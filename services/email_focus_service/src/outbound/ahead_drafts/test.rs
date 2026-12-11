use super::*;
use email_service_rpc::ErrorResponse;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::Notify;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

/// email_service's drafts ahead of time: remembers whose thread it was asked
/// to draft and answers that it was skipped. While `held`, every request
/// waits for it to be notified. Clones share what was asked.
#[derive(Clone, Default)]
struct FakeDrafts {
    asked: Arc<Mutex<Vec<String>>>,
    held: Option<Arc<Notify>>,
}

impl FakeDrafts {
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl DraftReplies for FakeDrafts {
    type Error = ErrorResponse;

    async fn draft_ahead(
        &self,
        owner: MacroUserIdStr<'static>,
        thread_id: Uuid,
    ) -> Result<DraftAheadOutcome, ErrorResponse> {
        self.asked
            .lock()
            .unwrap()
            .push(format!("{} {thread_id}", owner.as_ref()));
        if let Some(held) = &self.held {
            held.notified().await;
        }
        Ok(DraftAheadOutcome::Skipped(
            email_service_rpc::api::DraftSkipReason::AheadOff,
        ))
    }
}

#[tokio::test]
async fn asks_the_email_service_to_draft_as_the_owner() {
    let drafts = FakeDrafts::default();
    let thread_id = Uuid::now_v7();
    let tracker = TaskTracker::new();
    let ahead = AheadDrafts::new(
        drafts.clone(),
        AheadRollout::Everyone,
        tracker.clone(),
        CancellationToken::new(),
    );

    ahead.request(
        MacroUserIdStr::try_from_email("owner@example.com").unwrap(),
        thread_id,
    );
    tracker.close();
    tracker.wait().await;

    assert_eq!(
        drafts.asked(),
        vec![format!("macro|owner@example.com {thread_id}")]
    );
}

#[tokio::test]
async fn drops_a_request_while_too_many_wait() {
    let held = Arc::new(Notify::new());
    let drafts = FakeDrafts {
        asked: Arc::default(),
        held: Some(Arc::clone(&held)),
    };
    let tracker = TaskTracker::new();
    let ahead = AheadDrafts::with_pending_limit(
        drafts.clone(),
        AheadRollout::Everyone,
        tracker.clone(),
        CancellationToken::new(),
        1,
    );
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();

    ahead.request(owner.clone(), Uuid::now_v7());
    ahead.request(owner, Uuid::now_v7());
    held.notify_one();
    tracker.close();
    tracker.wait().await;

    assert_eq!(drafts.asked().len(), 1);
}

#[tokio::test]
async fn asks_only_for_owners_with_draft_reply() {
    let posthog = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/flags/definitions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"flags": [{
                "key": DRAFT_REPLY_FLAG.key(), "active": true,
                "filters": {"groups": [{"properties": [
                    {"key": "email", "type": "person", "operator": "icontains", "value": "@acme.example"},
                ], "rollout_percentage": 100}]},
            }]})),
        )
        .mount(&posthog)
        .await;
    let flags = LocalFeatureFlags::from_reader(
        feature_flags_outbound::LocalReader::PostHog(
            feature_flags_outbound::posthog_local::PostHogLocalFeatureFlags::new(
                &posthog.uri(),
                "test-project-key",
                "test-secret-key".to_owned(),
                &[DRAFT_REPLY_FLAG],
                Duration::from_secs(2),
                feature_flags_core::FlagRefresh::default(),
                macro_env::Environment::Production,
            )
            .unwrap(),
        ),
        macro_env::Environment::Production,
    );
    let drafts = FakeDrafts::default();
    let tracker = TaskTracker::new();
    let ahead = AheadDrafts::new(
        drafts.clone(),
        AheadRollout::Flagged(flags),
        tracker.clone(),
        CancellationToken::new(),
    );
    let thread_id = Uuid::now_v7();

    ahead.request(
        MacroUserIdStr::try_from_email("ada@acme.example").unwrap(),
        thread_id,
    );
    ahead.request(
        MacroUserIdStr::try_from_email("owner@example.com").unwrap(),
        Uuid::now_v7(),
    );
    tracker.close();
    tracker.wait().await;

    // Only Ada's: the owner without the flag asked for nothing at all.
    assert_eq!(
        drafts.asked(),
        vec![format!("macro|ada@acme.example {thread_id}")]
    );
}
