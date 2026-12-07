//! Attachments as Macro documents, through the real document storage.

#![expect(
    clippy::disallowed_methods,
    reason = "a test query against the scenario's database, which the offline query cache does not cover"
)]

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use email_e2e::{
    DEFAULT_TIMEOUT, Mail, Provider, Report, Stack, StackOptions, eventually, gmail_emulator,
    outlook_emulator,
};
use serde_json::json;
use tokio::task::JoinSet;

const REPORT: &[u8] = b"%PDF-1.4 the quarterly report";

/// A received attachment becomes one Macro document, created by the real
/// document storage service.
///
/// When it fails: opening an attachment in Macro errors.
async fn received_attachment_becomes_a_document(provider: Provider) -> Result<(), Report> {
    let stack = Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link(provider, ada.email()).await?;

    inbox.deliver(
        &Mail::new("Grace <grace@example.com>", "The report", "See attached.").with_attachment(
            "report.pdf",
            "application/pdf",
            REPORT,
        ),
    )?;
    let preview = inbox.wait_for_preview("inbox", "The report").await?;
    let thread_id = preview["id"].as_str().unwrap_or_default().to_owned();
    let thread = inbox
        .wait_for_thread(&thread_id, "the message to list its attachment", |thread| {
            thread["messages"][0]["attachments"][0]["db_id"].is_string()
        })
        .await?;
    let id = thread["messages"][0]["attachments"][0]["db_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();

    let first = inbox
        .get(&format!("/email/attachments/{id}/document_id"))
        .await?;
    let second = inbox
        .get(&format!("/email/attachments/{id}/document_id"))
        .await?;
    assert_eq!(first.status, 200, "{}", first.text);
    assert_eq!(second.status, 200, "{}", second.text);
    let document = first.json["document_id"].as_str().unwrap_or_default();
    assert!(!document.is_empty(), "no document id: {}", first.text);
    // Asking again gives the same document, not a second one.
    assert_eq!(first.json["document_id"], second.json["document_id"]);

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_received_attachment_becomes_a_document() -> Result<(), Report> {
    received_attachment_becomes_a_document(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_received_attachment_becomes_a_document() -> Result<(), Report> {
    received_attachment_becomes_a_document(Provider::Outlook).await
}

/// The path of the stand-in request that creates a document.
const CREATE_DOCUMENT: &str = "/internal/documents";

/// How many attachments the burst converts at once: more than a mailbox
/// lets through to Gmail (five) or Outlook (three) at a time.
const BURST: usize = 8;

/// How long the provider takes over each attachment download in the burst,
/// so the first conversions still hold the mailbox when the rest arrive.
const SLOW_DOWNLOAD_MS: u64 = 2_000;

/// An agent converts every attachment of a message to a document at once
/// while the provider is slow: the conversions past what a mailbox lets
/// through wait for room instead of being refused, and every one finishes.
///
/// When it fails: agent runs that convert many attachments at once get 429s.
async fn a_burst_of_attachment_conversions_finishes(provider: Provider) -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link(provider, ada.email()).await?;

    // CSV files: the sync leaves them out of the Drive import, so each
    // conversion downloads its attachment from the provider.
    let mail = (0..BURST).fold(
        Mail::new("Grace <grace@example.com>", "The numbers", "All of them."),
        |mail, part| {
            mail.with_attachment(
                &format!("part-{part}.csv"),
                "text/csv",
                b"month,total\n1,2\n",
            )
        },
    );
    inbox.deliver(&mail)?;
    let preview = inbox.wait_for_preview("inbox", "The numbers").await?;
    let thread = inbox
        .wait_for_thread(
            preview["id"].as_str().unwrap_or_default(),
            "the message to list its attachments",
            |thread| {
                thread["messages"][0]["attachments"]
                    .as_array()
                    .is_some_and(|attachments| attachments.len() == BURST)
            },
        )
        .await?;
    let ids: Vec<String> = thread["messages"][0]["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|attachment| attachment["db_id"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(ids.len(), BURST, "{thread}");
    assert_eq!(
        documents_asked_for(&stack),
        0,
        "the sync made documents of the attachments"
    );

    match provider {
        Provider::Gmail => {
            stack.gmail().inject_fault(gmail_emulator::Fault {
                mailbox: Some(ada.email().to_owned()),
                route: Some(gmail_emulator::Route::AttachmentsGet),
                delay_ms: Some(SLOW_DOWNLOAD_MS),
                ..Default::default()
            });
        }
        Provider::Outlook => {
            stack.outlook().inject_fault(outlook_emulator::Fault {
                mailbox: Some(ada.email().to_owned()),
                route: Some(outlook_emulator::Route::AttachmentsValue),
                delay_ms: Some(SLOW_DOWNLOAD_MS),
                ..Default::default()
            });
        }
    }

    let mut conversions = JoinSet::new();
    for id in ids {
        let inbox = inbox.clone();
        conversions.spawn(async move {
            inbox
                .get(&format!("/email/attachments/{id}/document_id"))
                .await
        });
    }
    let mut documents = Vec::with_capacity(BURST);
    while let Some(converted) = conversions.join_next().await {
        let converted = converted??;
        assert_eq!(converted.status, 200, "{}", converted.text);
        let document = converted.json["document_id"].as_str().unwrap_or_default();
        assert!(!document.is_empty(), "no document id: {}", converted.text);
        documents.push(document.to_owned());
    }
    documents.sort();
    documents.dedup();
    assert_eq!(documents.len(), BURST, "{documents:?}");
    assert_eq!(documents_asked_for(&stack), BURST);

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_burst_of_attachment_conversions_finishes() -> Result<(), Report> {
    a_burst_of_attachment_conversions_finishes(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_burst_of_attachment_conversions_finishes() -> Result<(), Report> {
    a_burst_of_attachment_conversions_finishes(Provider::Outlook).await
}

/// How many documents the email services have asked document storage for.
fn documents_asked_for(stack: &Stack) -> usize {
    stack
        .service_requests()
        .iter()
        .filter(|request| request.service == "document-storage" && request.path == CREATE_DOCUMENT)
        .count()
}

/// The copy an open makes is marked ready as soon as its bytes are uploaded,
/// instead of when the upload finalizer gets to it.
///
/// When it fails: the first open of an attachment waits a second or two for
/// its copy.
async fn opened_attachment_copy_is_marked_ready_after_its_upload(
    provider: Provider,
) -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link(provider, ada.email()).await?;

    // A CSV file: the sync leaves it out of the Drive import, so the open
    // makes the copy.
    inbox.deliver(
        &Mail::new("Grace <grace@example.com>", "The numbers", "Attached.").with_attachment(
            "numbers.csv",
            "text/csv",
            b"month,total\n1,2\n",
        ),
    )?;
    let preview = inbox.wait_for_preview("inbox", "The numbers").await?;
    let thread = inbox
        .wait_for_thread(
            preview["id"].as_str().unwrap_or_default(),
            "the message to list its attachment",
            |thread| thread["messages"][0]["attachments"][0]["db_id"].is_string(),
        )
        .await?;
    let id = thread["messages"][0]["attachments"][0]["db_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();

    let opened = inbox
        .get(&format!("/email/attachments/{id}/document_id"))
        .await?;
    assert_eq!(opened.status, 200, "{}", opened.text);
    let document = opened.json["document_id"].as_str().unwrap_or_default();
    let asked: Vec<String> = stack
        .service_requests()
        .into_iter()
        .filter(|request| request.service == "document-storage")
        .map(|request| format!("{} {}", request.method, request.path))
        .collect();
    let created = asked
        .iter()
        .position(|request| request == &format!("POST {CREATE_DOCUMENT}"));
    let marked = asked.iter().position(|request| {
        request == &format!("POST /internal/documents/{document}/upload-ready")
    });
    assert!(
        created.is_some() && marked > created,
        "the copy was never marked ready after it was made: {asked:?}"
    );

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_opened_attachment_copy_is_marked_ready_after_its_upload() -> Result<(), Report> {
    opened_attachment_copy_is_marked_ready_after_its_upload(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_opened_attachment_copy_is_marked_ready_after_its_upload() -> Result<(), Report> {
    opened_attachment_copy_is_marked_ready_after_its_upload(Provider::Outlook).await
}

/// A draft with a PDF attached, as Gmail's own composer stores it.
const DRAFT: &str = concat!(
    "From: ada@example.com\r\n",
    "To: grace@example.com\r\n",
    "Subject: The report\r\n",
    "MIME-Version: 1.0\r\n",
    "Content-Type: multipart/mixed; boundary=\"part\"\r\n",
    "\r\n",
    "--part\r\n",
    "Content-Type: text/plain; charset=utf-8\r\n",
    "\r\n",
    "Attached.\r\n",
    "--part\r\n",
    "Content-Type: application/pdf; name=\"report.pdf\"\r\n",
    "Content-Disposition: attachment; filename=\"report.pdf\"\r\n",
    "Content-Transfer-Encoding: base64\r\n",
    "\r\n",
    "JVBERi0xLjQgdGhlIHF1YXJ0ZXJseSByZXBvcnQ=\r\n",
    "--part--\r\n",
);

/// Saves the draft in Gmail itself, as its composer does, and returns the
/// draft's id: a new draft, or `draft` saved again.
async fn save_in_gmail(stack: &Stack, email: &str, draft: Option<&str>) -> Result<String, Report> {
    let drafts = format!("{}/users/me/drafts", stack.gmail().gmail_url());
    let http = reqwest::Client::new();
    let request = match draft {
        Some(id) => http.put(format!("{drafts}/{id}")),
        None => http.post(drafts),
    };
    let saved = request
        .bearer_auth(stack.gmail().access_token(email)?)
        .json(&json!({ "message": { "raw": URL_SAFE_NO_PAD.encode(DRAFT) } }))
        .send()
        .await?
        .error_for_status()?
        .json::<serde_json::Value>()
        .await?;
    Ok(saved["id"].as_str().unwrap_or_default().to_owned())
}

/// A draft that Gmail drops while one of its attachments is being opened
/// (every save in Gmail replaces the draft's message) answers not found:
/// document storage tells the email service that the attachment is gone.
///
/// When it fails: opening the attachment answers a server error.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_attachment_of_a_replaced_draft_is_not_found() -> Result<(), Report> {
    let stack = Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_gmail().await?;

    let draft = save_in_gmail(&stack, inbox.email(), None).await?;
    let preview = inbox.wait_for_preview("all", "The report").await?;
    let thread = inbox
        .wait_for_thread(
            preview["id"].as_str().unwrap_or_default(),
            "the draft to list its attachment",
            |thread| thread["messages"][0]["attachments"][0]["db_id"].is_string(),
        )
        .await?;
    let id = thread["messages"][0]["attachments"][0]["db_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    // The sync leaves a draft's attachments out of the Drive import, so the
    // request to hold is the one the user's click makes.
    assert_eq!(
        documents_asked_for(&stack),
        0,
        "the sync asked for a document for the draft's attachment"
    );

    let mut held = stack.hold_next_service_request("document-storage", "POST", CREATE_DOCUMENT)?;
    let path = format!("/email/attachments/{id}/document_id");
    let (opened, replaced) = tokio::join!(inbox.get(&path), async {
        held.arrived().await?;
        // Saved again in Gmail: the draft's message is replaced by a new one.
        save_in_gmail(&stack, inbox.email(), Some(&draft)).await?;
        let first: uuid::Uuid = id.parse()?;
        eventually(
            "the first revision's attachment to leave Macro",
            DEFAULT_TIMEOUT,
            async || {
                let left: i64 =
                    sqlx::query_scalar("SELECT count(*) FROM email_attachments WHERE id = $1")
                        .bind(first)
                        .fetch_one(stack.db())
                        .await?;
                Ok((left == 0).then_some(()))
            },
        )
        .await?;
        held.release();
        Ok::<(), Report>(())
    });
    replaced?;
    let opened = opened?;
    assert_eq!(opened.status, 404, "{}", opened.text);

    stack.finish().await
}
