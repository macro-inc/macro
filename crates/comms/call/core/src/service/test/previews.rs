use super::*;
use crate::models::{
    CallRecordPreview, CallRecordPreviewData, GetBatchCallRecordPreviewRequest, WithCallId,
};

const VIEWER: &str = "viewer@example.com";

fn found(call_id: Uuid) -> CallRecordPreview {
    CallRecordPreview::Exists(CallRecordPreviewData {
        call_id,
        channel_id: Some(Uuid::now_v7()),
        channel_name: Some("private channel".to_string()),
        custom_name: Some("call name".to_string()),
        started_at: DateTime::<Utc>::from_timestamp(1_775_000_000, 0).expect("valid time"),
        ended_at: None,
    })
}

fn preview_service(
    repo_previews: Vec<CallRecordPreview>,
    call_levels: HashMap<String, Option<AccessLevel>>,
) -> impl CallService {
    let mut repo = MockCallRepository::new();
    repo.expect_batch_get_call_record_previews()
        .times(1)
        .return_once(move |_, _| Box::pin(async move { Ok(repo_previews) }));
    build_webhook_service_with_connection(
        repo,
        MockCallRtcClient::new(),
        StubConnectionService,
        access::TeamAccessService {
            call_levels,
            ..Default::default()
        },
        RecordingEventBroker::default(),
    )
}

#[tokio::test]
async fn previews_withhold_calls_the_caller_may_not_view() {
    let visible = Uuid::now_v7();
    let hidden = Uuid::now_v7();
    let missing = Uuid::now_v7();
    let service = preview_service(
        vec![
            found(visible),
            found(hidden),
            CallRecordPreview::DoesNotExist(WithCallId { call_id: missing }),
        ],
        HashMap::from([
            (visible.to_string(), Some(AccessLevel::View)),
            (hidden.to_string(), None),
        ]),
    );

    let response = service
        .get_batch_call_record_previews(
            GetBatchCallRecordPreviewRequest {
                call_ids: vec![visible, hidden, missing],
            },
            user(VIEWER),
        )
        .await
        .expect("previews resolve");

    let previews = serde_json::to_value(&response.previews).expect("previews serialize");
    assert_eq!(previews[0]["type"], "exists");
    assert_eq!(previews[0]["callId"], visible.to_string());
    assert_eq!(previews[0]["customName"], "call name");
    assert_eq!(
        previews[1],
        json!({ "type": "does_not_exist", "callId": hidden.to_string() })
    );
    assert_eq!(
        previews[2],
        json!({ "type": "does_not_exist", "callId": missing.to_string() })
    );
}

#[tokio::test]
async fn previews_fail_when_access_cannot_be_checked() {
    let call_id = Uuid::now_v7();
    let service = preview_service(vec![found(call_id)], HashMap::new());

    let result = service
        .get_batch_call_record_previews(
            GetBatchCallRecordPreviewRequest {
                call_ids: vec![call_id],
            },
            user(VIEWER),
        )
        .await;

    assert!(matches!(result, Err(CallError::Internal(_))));
}
