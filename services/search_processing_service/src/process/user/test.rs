use super::*;
use crate::process::test_support::fake_opensearch;

#[tokio::test]
async fn remove_user_profile_deletes_calendar_events_when_calendar_search_is_enabled() {
    let (opensearch, requests) = fake_opensearch().await;

    remove_user_profile(&opensearch, "macro|deleted@example.com", true)
        .await
        .unwrap();

    let recorded = requests.lock().unwrap().clone();
    assert!(
        recorded.iter().any(|(req, body)| {
            req == "POST /calendar_events/_delete_by_query"
                && serde_json::from_str::<serde_json::Value>(body).ok()
                    == Some(serde_json::json!({
                        "query": {
                            "term": {
                                "owner_id": "macro|deleted@example.com"
                            }
                        }
                    }))
        }),
        "expected calendar_events delete-by-query for owner_id, got: {recorded:?}"
    );
}

#[tokio::test]
async fn remove_user_profile_skips_calendar_events_when_calendar_search_is_disabled() {
    let (opensearch, requests) = fake_opensearch().await;

    remove_user_profile(&opensearch, "macro|deleted@example.com", false)
        .await
        .unwrap();

    let recorded = requests.lock().unwrap().clone();
    assert!(
        !recorded
            .iter()
            .any(|(req, _)| req.contains("/calendar_events/")),
        "expected no calendar_events request when disabled, got: {recorded:?}"
    );
}
