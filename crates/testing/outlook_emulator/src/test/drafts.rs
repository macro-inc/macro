use email_api_client_core::models::{
    AttachmentContent, DraftRequest, EmailApiError, SendRequest, SubmissionOutcome, UploadProgress,
};
use email_api_client_core::ports::{MailboxActionWriter, MailboxContentReader, MailboxDraftClient};
use email_types::email::service::address::ContactInfo;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

use super::{ADA, BOB, folders, id, message_id, start, token};
use crate::{Fault, FaultError, MessageChange, Route};

const TWO_MAILBOXES: &str = r#"
mailboxes:
  - email: ada@example.com
    name: Ada Example
    messages:
      - from: Bob Example <bob@example.com>
        subject: Lunch?
        text: Are you free on Friday?
        message_id: lunch-1@example.com
  - email: bob@example.com
    name: Bob Example
    messages:
      - from: Bob Example <bob@example.com>
        to: Ada Example <ada@example.com>
        subject: Lunch?
        text: Are you free on Friday?
        message_id: lunch-1@example.com
        folder: sentitems
"#;

fn request(subject: &str, html: &str) -> DraftRequest {
    let message = json!({
        "link_id": Uuid::now_v7(),
        "subject": subject,
        "body_html": html,
        "to": [{"email": BOB, "name": "Bob Example"}],
    });
    DraftRequest {
        reply_to: None,
        correlation: Uuid::now_v7(),
        revision: 1,
        content: SendRequest {
            message_id: None,
            message: serde_json::from_value(message).unwrap(),
            from: ContactInfo {
                email: ADA.into(),
                name: Some("Ada Example".into()),
                photo_url: None,
            },
            parent_message_id: None,
            references: None,
        },
    }
}

#[tokio::test]
async fn a_draft_is_created_found_by_correlation_updated_and_deleted() {
    let (emulator, api) = start(TWO_MAILBOXES).await;
    let token = token(&emulator, ADA);
    let mut request = request("Plan", "<p>First</p>");

    let created = api.create_draft(&token, &request).await.unwrap();
    assert!(created.is_draft);
    assert!(created.content_fingerprint.is_some());

    let found = api.find_drafts(&token, request.correlation).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, created.id);
    assert_eq!(found[0].app_revision, Some(1));
    assert_eq!(found[0].content_fingerprint, created.content_fingerprint);
    assert!(
        api.find_drafts(&token, Uuid::now_v7())
            .await
            .unwrap()
            .is_empty()
    );

    request.revision = 2;
    request.content.message.body_html = Some("<p>Second</p>".into());
    let version = created.version.clone().unwrap();
    let updated = api
        .update_draft(&token, &created.id, &request, &version)
        .await
        .unwrap();
    assert_ne!(updated.content_fingerprint, created.content_fingerprint);
    let read = api.get_draft(&token, &created.id).await.unwrap().unwrap();
    assert_eq!(read.app_revision, Some(2));

    // The first version no longer matches.
    let stale = api
        .update_draft(&token, &created.id, &request, &version)
        .await;
    assert!(stale.is_err());

    api.delete_draft(&token, &created.id, &updated.version.unwrap())
        .await
        .unwrap();
    assert!(api.get_draft(&token, &created.id).await.unwrap().is_none());
}

#[tokio::test]
async fn sending_a_draft_delivers_it_to_the_recipients_mailbox() {
    let (emulator, api) = start(TWO_MAILBOXES).await;
    let ada = token(&emulator, ADA);
    let request = request("Plan", "<p>See attached</p>");
    let draft = api.create_draft(&ada, &request).await.unwrap();
    let file = AttachmentContent {
        name: "plan.txt",
        content_type: "text/plain",
        content_id: "plan-1",
        inline: false,
        data: b"the plan",
    };
    api.add_attachment(&ada, &draft.id, file).await.unwrap();

    let outcome = api.submit_draft(&ada, &draft.id).await.unwrap();
    assert!(matches!(outcome, SubmissionOutcome::Accepted));

    let sent = emulator.messages(ADA).unwrap();
    let sent = sent.iter().find(|m| m.subject == "Plan").unwrap();
    assert_eq!(sent.id, draft.id.as_str());
    assert_eq!(sent.folder, "Sent Items");
    assert!(!sent.is_draft);

    // Bob reads it with the real client, attachment included.
    let bob = token(&emulator, BOB);
    let received = message_id(&emulator, BOB, "Plan");
    let bob_folders = folders(&api, &bob).await;
    let read = api
        .message(&bob, Uuid::now_v7(), &received, &bob_folders)
        .await
        .unwrap()
        .unwrap();
    assert!(read.state.in_inbox && !read.state.is_read);
    assert_eq!(read.content.message.from.as_ref().unwrap().email, ADA);
    assert_eq!(
        read.content.message.global_id,
        Some(sent.internet_message_id.clone())
    );
    let attachment = id(read.content.message.attachments[0]
        .provider_id
        .as_ref()
        .unwrap());
    let bytes = api.attachment(&bob, &received, &attachment).await.unwrap();
    assert_eq!(bytes, b"the plan");

    // Ada's copy reads as sent, by the flag that survives folder moves.
    let ada_folders = folders(&api, &ada).await;
    let own = api
        .message(&ada, Uuid::now_v7(), &draft.id, &ada_folders)
        .await
        .unwrap()
        .unwrap();
    assert!(own.content.message.is_sent);
    assert_eq!(own.draft_correlation, Some(request.correlation));
}

#[tokio::test]
async fn the_sync_read_and_the_draft_read_of_a_draft_hold_the_same_content() {
    let (emulator, api) = start(TWO_MAILBOXES).await;
    let ada = token(&emulator, ADA);
    let created = api
        .create_draft(&ada, &request("Plan", "<p>First</p>"))
        .await
        .unwrap();
    let ada_folders = folders(&api, &ada).await;
    let read = async || {
        let synced = api
            .message(&ada, Uuid::now_v7(), &created.id, &ada_folders)
            .await
            .unwrap()
            .unwrap();
        let draft = api.get_draft(&ada, &created.id).await.unwrap().unwrap();
        assert_eq!(synced.version, draft.version);
        assert!(synced.draft_content.is_some());
        assert_eq!(synced.draft_content, draft.content());
        synced.draft_content
    };

    let before = read().await;
    let edit = MessageChange {
        body: Some("<p>Second</p>".into()),
        ..MessageChange::default()
    };
    emulator
        .update_message(ADA, created.id.as_str(), &edit)
        .unwrap();
    assert_ne!(read().await, before);

    api.submit_draft(&ada, &created.id).await.unwrap();
    let synced = api
        .message(&ada, Uuid::now_v7(), &created.id, &ada_folders)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(synced.draft_content, None);
}

#[tokio::test]
async fn a_native_reply_joins_the_parents_conversation_on_both_sides() {
    let (emulator, api) = start(TWO_MAILBOXES).await;
    let ada = token(&emulator, ADA);
    let parent = message_id(&emulator, ADA, "Lunch?");
    let mut request = request("Re: Lunch?", "<p>Yes</p>");
    request.reply_to = Some(parent.clone());
    request.content.parent_message_id = Some("<lunch-1@example.com>".into());
    request.content.references = Some(vec!["<lunch-1@example.com>".into()]);

    let draft = api.create_draft(&ada, &request).await.unwrap();
    api.submit_draft(&ada, &draft.id).await.unwrap();

    let conversation = |email: &str, subject: &str| {
        let messages = emulator.messages(email).unwrap();
        let message = messages.iter().find(|m| m.subject == subject).unwrap();
        message.conversation_id.clone()
    };
    assert_eq!(draft.conversation_id.as_str(), conversation(ADA, "Lunch?"));
    assert_eq!(conversation(BOB, "Re: Lunch?"), conversation(BOB, "Lunch?"));
}

#[tokio::test]
async fn a_refused_native_reply_falls_back_to_a_standalone_draft() {
    let (emulator, api) = start(TWO_MAILBOXES).await;
    let ada = token(&emulator, ADA);
    emulator.inject_fault(Fault {
        route: Some(Route::MessagesCreateReply),
        error: Some(FaultError::InvalidOperation),
        times: Some(1),
        ..Fault::default()
    });
    let mut request = request("Re: Lunch?", "<p>Yes</p>");
    request.reply_to = Some(message_id(&emulator, ADA, "Lunch?"));
    request.content.parent_message_id = Some("<lunch-1@example.com>".into());

    let draft = api.create_draft(&ada, &request).await.unwrap();

    // The RFC reply header still threads it with its parent.
    let messages = emulator.messages(ADA).unwrap();
    let parent = messages.iter().find(|m| m.subject == "Lunch?").unwrap();
    assert_eq!(draft.conversation_id.as_str(), parent.conversation_id);
    let routes: Vec<_> = emulator.requests().iter().filter_map(|r| r.route).collect();
    assert_eq!(
        routes,
        vec![Route::MessagesCreateReply, Route::MessagesCreate]
    );
}

#[tokio::test]
async fn a_large_attachment_uploads_in_ranges_and_refuses_a_range_it_already_has() {
    let (emulator, api) = start(TWO_MAILBOXES).await;
    let ada = token(&emulator, ADA);
    let draft = api
        .create_draft(&ada, &request("Big", "<p>Big</p>"))
        .await
        .unwrap();
    let data: Vec<u8> = (0..3_500_000u32).map(|n| (n % 251) as u8).collect();
    let file = AttachmentContent {
        name: "big.bin",
        content_type: "application/octet-stream",
        content_id: "big-1",
        inline: false,
        data: &data,
    };
    let total = data.len() as u64;
    let block = 5 * 320 * 1024;

    let session = api.create_upload(&ada, &draft.id, file).await.unwrap();
    assert_eq!(session.next_offset, 0);
    let progress = api
        .upload_range(&session.url, 0, total, &data[..block])
        .await
        .unwrap();
    let UploadProgress::Continue(checkpoint) = progress else {
        panic!("the first range does not complete the upload");
    };
    assert_eq!(checkpoint.next_offset, block as u64);
    // The first range again, as after a crash lost its reply: Microsoft
    // refuses a range it already has.
    let repeated = api
        .upload_range(&session.url, 0, total, &data[..block])
        .await
        .unwrap_err();
    assert_eq!(
        repeated,
        EmailApiError::Permanent {
            message: "Microsoft Graph returned HTTP 416 (InvalidRange)".into()
        }
    );

    let progress = api
        .upload_range(&session.url, block as u64, total, &data[block..])
        .await
        .unwrap();
    assert!(matches!(progress, UploadProgress::Complete));

    let attachments = api.draft_attachments(&ada, &draft.id).await.unwrap();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].name, "big.bin");
    // Graph reports more than the file's length: the attachment's other
    // properties count too.
    assert!(attachments[0].size > total);
    assert_eq!(attachments[0].content_id.as_deref(), Some("big-1"));
    let bytes = api
        .attachment(&ada, &draft.id, &attachments[0].id)
        .await
        .unwrap();
    assert_eq!(bytes, data);

    api.delete_attachment(&ada, &draft.id, &attachments[0].id)
        .await
        .unwrap();
    assert!(
        api.draft_attachments(&ada, &draft.id)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_subject_keeps_its_first_255_characters() {
    let (emulator, api) = start(TWO_MAILBOXES).await;
    let ada = token(&emulator, ADA);
    let long = "s".repeat(300);

    let draft = api.create_draft(&ada, &request(&long, "<p>Hi</p>")).await;
    let draft = draft.unwrap();

    let stored = emulator.messages(ADA).unwrap();
    let stored = stored.iter().find(|m| m.id == draft.id.as_str()).unwrap();
    assert_eq!(stored.subject, long[..255]);
}

#[tokio::test]
async fn a_write_without_a_body_length_is_refused_before_the_mailbox() {
    let (emulator, api) = start(TWO_MAILBOXES).await;
    let ada = token(&emulator, ADA);
    let draft = api.create_draft(&ada, &request("Plan", "<p>Hi</p>")).await;
    let draft = draft.unwrap();
    let address = emulator.graph_url();
    let address = address.strip_prefix("http://").unwrap();
    let (authority, root) = address.split_once('/').unwrap();
    let bearer = emulator.access_token(ADA).unwrap();

    // What a client that leaves `Content-Length` off a bodyless POST sends.
    let mut stream = tokio::net::TcpStream::connect(authority).await.unwrap();
    let request = format!(
        "POST /{root}/me/messages/{}/send HTTP/1.1\r\nHost: {authority}\r\n\
         Authorization: Bearer {bearer}\r\nConnection: close\r\n\r\n",
        draft.id.as_str()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();

    assert!(answer.starts_with("HTTP/1.1 411"), "{answer}");
    assert!(answer.contains("Length Required"), "{answer}");
    let stored = emulator.messages(ADA).unwrap();
    assert!(
        stored
            .iter()
            .any(|m| m.id == draft.id.as_str() && m.is_draft)
    );

    // The real client names the length, and the same draft goes out.
    let outcome = api.submit_draft(&ada, &draft.id).await.unwrap();
    assert!(matches!(outcome, SubmissionOutcome::Accepted));
}
