use super::*;
use connectors_core::models::ApiResponse;
use connectors_outbound::composition::Connectors;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use {
    connectors_outbound::fake::ApiCall, connectors_outbound::fake::FakeConnection,
    connectors_outbound::fake::FakeConnectors,
};

fn connection() -> Connection {
    Connection {
        id: macro_uuid::generate_uuid_v7(),
        namespace: macro_uuid::generate_uuid_v7(),
        user_id: MacroUserIdStr::parse_from_str("macro|owner@test.com")
            .unwrap()
            .into_owned(),
        scope: Scope::Personal,
        enabled: true,
        endpoint_id: None,
        secret: None,
        started_at: Utc::now(),
        last_synced_at: None,
        last_error: None,
    }
}
fn note() -> Note {
    serde_json::from_value(json!({
        "id": "not_123456789abcde", "title": "Design review",
        "owner": {"name": "Owner", "email": "owner@test.com"},
        "created_at": "2026-10-07T11:00:00Z",
        "updated_at": "2026-10-07T15:00:00Z", "deleted_at": null,
        "web_url": "https://notes.granola.ai/d/example",
        "calendar_event": {
            "event_title": null, "organiser": null, "calendar_event_id": null,
            "scheduled_start_time": "2026-10-07T12:00:00Z", "scheduled_end_time": null,
            "invitees": []
        },
        "attendees": [{"name": "Guest", "email": "guest@test.com"}],
        "summary_markdown": "Decided to ship", "summary_text": "Decided to ship", "private_notes_text": "Do not import"
    }))
    .unwrap()
}

/// Without transcript timing, a meeting starts when its calendar event was
/// scheduled, so an old note never sorts as a meeting held today.
#[test]
fn meetings_without_transcripts_start_at_their_calendar_event_without_macro_participants() {
    let call = map_meeting(&connection(), note(), vec![]).unwrap();
    assert_eq!(
        call.started_at.unwrap().to_rfc3339(),
        "2026-10-07T12:00:00+00:00"
    );
    assert!(call.ended_at.is_none());
    assert!(call.transcript.is_none());
    assert_eq!(call.participants.len(), 1);
    assert!(call.participants[0].user_id.is_none());
    assert!(call.participants[0].attendance.is_empty());
    assert_eq!(call.source.provider, CallProvider::Granola);
    assert_eq!(call.source.metadata["summary"], "Decided to ship");
    assert!(
        !json!(call.source.metadata)
            .to_string()
            .contains("Do not import")
    );
}

/// With neither transcript timing nor a calendar event, a meeting starts
/// when its note was created.
#[test]
fn meetings_without_timing_or_calendar_start_when_the_note_was_created() {
    let mut note = note();
    note.calendar_event = None;
    let call = map_meeting(&connection(), note, vec![]).unwrap();
    assert_eq!(
        call.started_at.unwrap().to_rfc3339(),
        "2026-10-07T11:00:00+00:00"
    );
}

#[test]
fn transcript_timing_is_relative_to_observed_audio_and_speakers_are_not_guessed() {
    let segments = serde_json::from_value(json!([
        {"text":"Hello","start_time":"2026-10-07T12:03:00Z","end_time":"2026-10-07T12:03:02Z","speaker":{"attribution":"me","source":"microphone"}},
        {"text":"Hi","start_time":"2026-10-07T12:03:03Z","end_time":"2026-10-07T12:03:04Z","speaker":{"attribution":"them","source":"speaker"}},
        {"text":"Labeled","start_time":"2026-10-07T12:03:05Z","end_time":"2026-10-07T12:03:06Z","speaker":{"diarization_label":"Speaker A","source":"microphone"}}
    ])).unwrap();
    let call = map_meeting(&connection(), note(), segments).unwrap();
    assert_eq!(
        call.started_at.unwrap().to_rfc3339(),
        "2026-10-07T12:03:00+00:00"
    );
    let transcript = call.transcript.unwrap();
    assert_eq!(transcript.segments[1].start_ms, Some(3000));
    assert_eq!(
        transcript.segments[0].speaker_label.as_deref(),
        Some("Owner")
    );
    assert_eq!(
        transcript.segments[1].speaker_label.as_deref(),
        Some("Other participants")
    );
    assert_eq!(
        transcript.segments[2].speaker_label.as_deref(),
        Some("Speaker A")
    );
    assert!(
        transcript
            .segments
            .iter()
            .all(|s| s.participant_id.is_none())
    );
}

/// Granola's API for the test connection's user, answering `responses` in
/// turn.
fn adapter(responses: Vec<(u16, Value)>) -> (FakeConnectors, GranolaApi<Connectors>) {
    let fake = FakeConnectors::new().with_connection(
        &connection().user_id,
        FakeConnection::app("granola").answering_in_turn(responses.into_iter().map(
            |(status, body)| ApiResponse {
                status: http::StatusCode::from_u16(status).unwrap(),
                headers: http::HeaderMap::new(),
                body: body.to_string(),
            },
        )),
    );
    let adapter = GranolaApi(Arc::new(fake.build()));
    (fake, adapter)
}

fn urls(fake: &FakeConnectors) -> Vec<String> {
    fake.api_calls()
        .into_iter()
        .map(|call: ApiCall| call.url)
        .collect()
}

#[tokio::test]
async fn provider_ids_cannot_change_the_request_path() {
    let (fake, adapter) = adapter(vec![(200, meeting_json())]);
    let id = NoteId("../webhook-endpoints?x=1#".into());
    assert!(adapter.meeting(&connection(), &id).await.is_err());
    assert!(fake.api_calls().is_empty());
}

/// Sync reads Granola only through a connection that gives API access; one
/// with tools only has none.
#[tokio::test]
async fn without_api_access_nothing_is_called() {
    let user = connection().user_id;
    let fake = FakeConnectors::new()
        .with_service_app("granola", false)
        .with_connection(&user, FakeConnection::app("granola"));
    let adapter = GranolaApi(Arc::new(fake.build()));
    assert!(
        adapter
            .meeting(&connection(), &NoteId("not_123456789abcde".into()))
            .await
            .is_err()
    );
    assert!(fake.api_calls().is_empty());
}

fn meeting_json() -> Value {
    json!({"id":"not_123456789abcde", "title":"Review", "owner":{"name":null,"email":"owner@example.com"},
        "created_at":"2026-10-07T11:00:00Z","updated_at":"2026-10-07T15:00:00Z",
        "deleted_at":null,"web_url":"https://notes.granola.ai/t/test","calendar_event":null,
        "attendees":[],"summary_markdown":null,"summary_text":"Review"})
}

#[tokio::test]
async fn pagination_fetches_all_text_and_encodes_opaque_cursors() {
    let (fake, adapter) = adapter(vec![
        (200, meeting_json()),
        (
            200,
            json!({"transcript":[{"text":"One","start_time":"2026-10-07T12:03:00Z","end_time":"2026-10-07T12:03:02Z","speaker":{"source":"microphone"}}],"hasMore":true,"cursor":"next/&?"}),
        ),
        (
            200,
            json!({"transcript":[{"text":"Two","start_time":"2026-10-07T12:03:00Z","end_time":"2026-10-07T12:03:02Z","speaker":{"source":"microphone"}}],"hasMore":false,"cursor":null}),
        ),
    ]);
    let call = adapter
        .meeting(&connection(), &NoteId("not_123456789abcde".into()))
        .await
        .unwrap()
        .unwrap();
    let segments = call.transcript.unwrap().segments;
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[1].content, "Two");
    assert!(urls(&fake)[2].ends_with("?cursor=next%2F%26%3F"));
}

#[tokio::test]
async fn failed_later_pages_never_commit_partial_transcripts() {
    for status in [404, 429, 500] {
        let (_, adapter) = adapter(vec![
            (200, meeting_json()),
            (
                200,
                json!({"transcript":[{"text":"Partial","start_time":"2026-10-07T12:03:00Z","end_time":"2026-10-07T12:03:02Z","speaker":{"source":"microphone"}}],"hasMore":true,"cursor":"next"}),
            ),
            (status, Value::Null),
        ]);
        assert!(
            adapter
                .meeting(&connection(), &NoteId("not_123456789abcde".into()))
                .await
                .is_err()
        );
    }
}

#[tokio::test]
async fn disabled_transcript_access_still_imports_a_meeting() {
    let (_, adapter) = adapter(vec![
        (200, meeting_json()),
        (403, json!({"code": "FORBIDDEN"})),
    ]);
    let meeting = adapter
        .meeting(&connection(), &NoteId("not_123456789abcde".into()))
        .await
        .unwrap()
        .unwrap();
    assert!(meeting.transcript.is_none());
}

#[tokio::test]
async fn documented_missing_codes_distinguish_notes_from_transcripts() {
    let note_id = NoteId("not_123456789abcde".into());
    for code in ["NOT_FOUND", "NOTE_NOT_FOUND"] {
        let (_, missing_note) = adapter(vec![(404, json!({"code":code}))]);
        assert!(
            missing_note
                .meeting(&connection(), &note_id)
                .await
                .unwrap()
                .is_none()
        );

        let (_, missing_transcript) =
            adapter(vec![(200, meeting_json()), (404, json!({"code":code}))]);
        let meeting = missing_transcript
            .meeting(&connection(), &note_id)
            .await
            .unwrap()
            .unwrap();
        assert!(meeting.transcript.is_none());
        assert_eq!(meeting.title.as_deref(), Some("Review"));
    }
}

fn listed(id: &str, deleted_at: Value) -> Value {
    json!({"id": id, "object": "note", "title": "Listed", "owner": {"email": "owner@example.com"},
        "created_at": "2026-09-01T10:00:00Z", "updated_at": "2026-09-01T11:00:00Z",
        "deleted_at": deleted_at})
}

#[tokio::test]
async fn notes_are_listed_a_page_at_a_time_with_opaque_cursors() {
    let (fake, adapter) = adapter(vec![
        (
            200,
            json!({"notes": [listed("not_aaaaaaaaaaaaaa", Value::Null),
                listed("not_bbbbbbbbbbbbbb", json!("2026-09-02T00:00:00Z"))],
                "hasMore": true, "cursor": "next/&?"}),
        ),
        (200, json!({"notes": [], "hasMore": false, "cursor": null})),
    ]);

    let first = adapter.notes(&connection(), None).await.unwrap();
    let last = adapter.notes(&connection(), Some("next/&?")).await.unwrap();

    assert_eq!(
        first,
        NotesPage {
            notes: vec![
                ListedNote {
                    id: NoteId("not_aaaaaaaaaaaaaa".into()),
                    deleted: false,
                },
                ListedNote {
                    id: NoteId("not_bbbbbbbbbbbbbb".into()),
                    deleted: true,
                },
            ],
            next: Some("next/&?".into()),
        }
    );
    assert_eq!(
        last,
        NotesPage {
            notes: vec![],
            next: None,
        }
    );
    let urls = urls(&fake);
    assert_eq!(
        urls[0],
        "https://public-api.granola.ai/v1/notes?page_size=10"
    );
    assert_eq!(
        urls[1],
        "https://public-api.granola.ai/v1/notes?page_size=10&cursor=next%2F%26%3F"
    );
}

#[tokio::test]
async fn a_failed_or_unterminated_list_page_is_an_error() {
    for (status, body) in [
        (429, json!({"code": "RATE_LIMITED"})),
        (404, Value::Null),
        (200, json!({"notes": [], "hasMore": true, "cursor": null})),
    ] {
        let (_, adapter) = adapter(vec![(status, body)]);
        assert!(adapter.notes(&connection(), None).await.is_err());
    }
}

#[tokio::test]
async fn a_rate_limited_request_is_reported_as_such() {
    let (_, limited) = adapter(vec![(429, json!({"code": "RATE_LIMITED"}))]);
    let error = limited.notes(&connection(), None).await.unwrap_err();
    assert!(error.downcast_current_context::<RateLimited>().is_some());

    let (_, failing) = adapter(vec![(500, json!({"code": "INTERNAL_ERROR"}))]);
    let error = failing.notes(&connection(), None).await.unwrap_err();
    assert!(error.downcast_current_context::<RateLimited>().is_none());
}

#[tokio::test]
async fn a_rate_limit_carries_granolas_retry_after_in_seconds() {
    for (header, expected) in [
        (Some("120"), Some(std::time::Duration::from_secs(120))),
        (
            Some("Wed, 21 Oct 2015 07:28:00 GMT"),
            Some(std::time::Duration::ZERO),
        ),
        (None, None),
    ] {
        let mut headers = http::HeaderMap::new();
        if let Some(header) = header {
            headers.insert(
                http::header::RETRY_AFTER,
                http::HeaderValue::from_static(header),
            );
        }
        let fake = FakeConnectors::new().with_connection(
            &connection().user_id,
            FakeConnection::app("granola").answering_in_turn([ApiResponse {
                status: http::StatusCode::TOO_MANY_REQUESTS,
                headers,
                body: json!({"code": "RATE_LIMITED"}).to_string(),
            }]),
        );
        let adapter = GranolaApi(Arc::new(fake.build()));
        let error = adapter.notes(&connection(), None).await.unwrap_err();
        let limited = error.downcast_current_context::<RateLimited>().unwrap();
        assert_eq!(limited.retry_after, expected);
    }
}

#[tokio::test]
async fn html_429_carries_the_provider_delay() {
    let connection = connection();
    let fake = FakeConnectors::new().with_connection(
        &connection.user_id,
        FakeConnection::app("granola").answering_in_turn([ApiResponse {
            status: http::StatusCode::TOO_MANY_REQUESTS,
            headers: [(http::header::RETRY_AFTER, "7200".parse().unwrap())]
                .into_iter()
                .collect(),
            body: "<html>rate limited</html>".into(),
        }]),
    );
    let error = GranolaApi(Arc::new(fake.build()))
        .notes(&connection, None)
        .await
        .unwrap_err();
    assert_eq!(
        error
            .downcast_current_context::<RateLimited>()
            .unwrap()
            .retry_after,
        Some(std::time::Duration::from_secs(7200))
    );
}

#[tokio::test]
async fn http_date_429_carries_the_time_until_retry() {
    let connection = connection();
    let date = http::HeaderValue::from_str(
        &(Utc::now() + chrono::Duration::hours(2))
            .format("%a, %d %b %Y %H:%M:%S GMT")
            .to_string(),
    )
    .unwrap();
    let fake = FakeConnectors::new().with_connection(
        &connection.user_id,
        FakeConnection::app("granola").answering_in_turn([ApiResponse {
            status: http::StatusCode::TOO_MANY_REQUESTS,
            headers: [(http::header::RETRY_AFTER, date)].into_iter().collect(),
            body: json!({"code":"RATE_LIMITED"}).to_string(),
        }]),
    );
    let error = GranolaApi(Arc::new(fake.build()))
        .notes(&connection, None)
        .await
        .unwrap_err();
    let wait = error
        .downcast_current_context::<RateLimited>()
        .unwrap()
        .retry_after
        .unwrap();
    assert!((7190..=7200).contains(&wait.as_secs()));
}

#[tokio::test]
async fn listing_error_reports_do_not_echo_upstream_details() {
    let (_, adapter) = adapter(vec![(
        400,
        json!({
            "code":"VALIDATION_ERROR",
            "details":[{"field":"cursor","issue":"private upstream content"}]
        }),
    )]);
    let error = adapter.notes(&connection(), None).await.unwrap_err();
    assert!(!format!("{error:?}").contains("private upstream content"));
}

#[tokio::test]
async fn terminal_pages_require_an_explicit_cursor_key() {
    let (_, adapter) = adapter(vec![(200, json!({"notes":[],"hasMore":false}))]);
    assert!(adapter.notes(&connection(), None).await.is_err());
}

#[tokio::test]
async fn malformed_retained_calendar_fields_fail_decode() {
    let note_id = NoteId("not_123456789abcde".into());
    for (end, invitees) in [
        (json!("invalid-date"), json!([])),
        (Value::Null, json!([{"email": 7}])),
    ] {
        let mut payload = meeting_json();
        payload["calendar_event"] = json!({
            "event_title":null,"organiser":null,"calendar_event_id":null,
            "scheduled_start_time":null,"scheduled_end_time":end,"invitees":invitees
        });
        let (_, adapter) = adapter(vec![(200, payload), (404, json!({"code":"NOT_FOUND"}))]);

        let error = adapter
            .meeting(&connection(), &note_id)
            .await
            .err()
            .unwrap();
        assert!(matches!(
            error.downcast_current_context::<ProviderError>(),
            Some(ProviderError::Decode)
        ));
    }
}

#[tokio::test]
async fn optional_speaker_fields_reject_explicit_null() {
    let note_id = NoteId("not_123456789abcde".into());
    for field in ["name", "attribution", "diarization_label"] {
        let mut speaker = json!({"source":"microphone"});
        speaker[field] = Value::Null;
        let (_, adapter) = adapter(vec![
            (200, meeting_json()),
            (
                200,
                json!({
                    "transcript":[{"text":"Hello", "start_time":"2026-10-07T12:00:00Z",
                        "end_time":"2026-10-07T12:00:03Z","speaker":speaker}],
                    "hasMore":false,"cursor":null
                }),
            ),
        ]);

        let error = adapter
            .meeting(&connection(), &note_id)
            .await
            .err()
            .unwrap();
        assert!(matches!(
            error.downcast_current_context::<ProviderError>(),
            Some(ProviderError::Decode)
        ));
    }
}

#[tokio::test]
async fn terminal_transcript_pages_reject_a_continuation_cursor() {
    let (_, adapter) = adapter(vec![
        (200, meeting_json()),
        (
            200,
            json!({"transcript":[],"hasMore":false,"cursor":"contradictory"}),
        ),
    ]);
    let error = adapter
        .meeting(&connection(), &NoteId("not_123456789abcde".into()))
        .await
        .err()
        .unwrap();
    assert!(matches!(
        error.downcast_current_context::<ProviderError>(),
        Some(ProviderError::Decode)
    ));
}

#[tokio::test]
async fn an_unrecognized_404_is_retryable_for_note_and_transcript() {
    let note_id = NoteId("not_123456789abcde".into());
    for responses in [
        vec![(404, json!({"code":"PROXY_ROUTE_MISSING"}))],
        vec![(200, meeting_json()), (404, Value::Null)],
    ] {
        let (_, adapter) = adapter(responses);
        let error = adapter
            .meeting(&connection(), &note_id)
            .await
            .err()
            .unwrap();
        assert!(matches!(
            error.downcast_current_context::<ProviderError>(),
            Some(ProviderError::Http(404))
        ));
    }
}

#[tokio::test]
async fn mixed_case_request_ids_keep_the_response_note_identity() {
    let (fake, adapter) = adapter(vec![
        (200, meeting_json()),
        (404, json!({"code":"NOT_FOUND"})),
    ]);
    let call = adapter
        .meeting(&connection(), &NoteId("NOT_123456789ABCDE".into()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(call.source.external_id.as_ref(), "not_123456789abcde");
    assert!(urls(&fake)[1].ends_with("/notes/not_123456789abcde/transcript"));
}

/// The connector service names each Granola connection (its connection
/// id), so a reconnect to another Granola account while a note is in
/// flight is caught before the note is admitted.
#[tokio::test]
async fn a_reconnect_to_another_account_mid_fetch_is_a_credential_change() {
    let user = connection().user_id;
    let fake = FakeConnectors::new().with_service_app("granola", true);
    let accounts = fake.accounts();
    let reconnecting = user.clone();
    let fake = fake.with_connection(
        &user,
        FakeConnection::app("granola")
            .with_account("first")
            .answering_with(move |call| {
                // The user reconnects Granola to another account while the
                // note is being read.
                accounts.switch(&reconnecting, "granola", "second");
                let body = if call.url.ends_with("/transcript") {
                    json!({"transcript": [], "hasMore": false, "cursor": null})
                } else {
                    meeting_json()
                };
                ApiResponse {
                    status: http::StatusCode::OK,
                    headers: http::HeaderMap::new(),
                    body: body.to_string(),
                }
            }),
    );
    let adapter = GranolaApi(Arc::new(fake.build()));

    let Err(error) = adapter
        .meeting(&connection(), &NoteId("not_123456789abcde".into()))
        .await
    else {
        panic!("a note read across a reconnect was admitted");
    };

    assert!(matches!(
        error.downcast_current_context::<ProviderError>(),
        Some(ProviderError::CredentialChanged)
    ));
    assert!(
        urls(&fake)
            .iter()
            .all(|url| url.starts_with("https://public-api.granola.ai/v1/notes/"))
    );
}
