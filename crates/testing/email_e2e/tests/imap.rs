//! Journeys through the real IMAP engine, Dovecot and authenticated submission.

use email_e2e::{DEFAULT_TIMEOUT, Mail, Report, Stack, StackOptions, User, eventually};
use reqwest::Method;
use rootcause::prelude::*;
use serde_json::{Value, json};
use uuid::Uuid;

async fn preview(user: &User, link: Uuid, view: &str, subject: &str) -> Result<Value, Report> {
    eventually(
        "the IMAP thread in the public API",
        DEFAULT_TIMEOUT,
        async || {
            let listed = user
                .get(&format!("/email/threads/previews/cursor/{view}?limit=100"))
                .await?
                .ok()?;
            Ok(listed["items"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|item| item["linkId"] == link.to_string() && item["name"] == subject)
                .cloned())
        },
    )
    .await
}

/// Connects through user authorization, reads independently injected MIME,
/// proves account isolation, and sends through real authenticated SMTP.
#[tokio::test(flavor = "multi_thread")]
async fn imap_connect_receive_isolate_and_send() -> Result<(), Report> {
    let stack = Stack::start_with(StackOptions {
        imap: true,
        ..Default::default()
    })
    .await?;
    let alice = stack.unique_user("imap-alice").await?;
    let bob = stack.unique_user("imap-bob").await?;
    let lab = stack.imap_lab()?;
    let suggestion = alice.get("/email/links/suggestion").await?.ok()?;
    assert_eq!(suggestion["email"], alice.email());
    alice
        .post(
            "/email/links/imap/discover",
            Some(&json!({ "emailAddress": alice.email() })),
        )
        .await?
        .ok()?;
    let received_subject = format!("Real IMAP {}", Uuid::now_v7());
    let delivered = lab
        .deliver(
            alice.email(),
            &Mail::new(
                "Grace <grace@example.net>",
                &received_subject,
                "Real MIME survives the full provider path.",
            )
            .with_attachment(
                "proof.bin",
                "application/octet-stream",
                &[0, 1, 127, 128, 255],
            ),
        )
        .await?;
    let mut rejected = lab.connect_request(alice.email());
    rejected["imap"]["password"] = json!("wrong-lab-password");
    let rejected = alice.submit_imap_connection(&rejected).await?;
    assert_eq!(rejected.status, 422, "{}", rejected.text);
    let mut rejected_submission = lab.connect_request(alice.email());
    rejected_submission["smtp"]["password"] = json!("wrong-submission-password");
    let rejected_submission = alice.submit_imap_connection(&rejected_submission).await?;
    assert_eq!(
        rejected_submission.status, 422,
        "{}",
        rejected_submission.text
    );
    let internal_caller = alice
        .post(
            "/email/links/imap",
            Some(&lab.connect_request(alice.email())),
        )
        .await?;
    assert_eq!(internal_caller.status, 403, "{}", internal_caller.text);
    assert_eq!(internal_caller.json["code"], "person_required");
    let alice_link = alice.link_imap().await?;
    let bob_link = bob.link_imap().await?;
    let incoming = preview(&alice, alice_link, "inbox", &received_subject).await?;
    assert_eq!(incoming["isRead"], false);
    let thread_id = incoming["id"]
        .as_str()
        .ok_or_else(|| report!("IMAP preview omitted its thread id"))?;
    let thread = alice
        .get(&format!("/email/threads/{thread_id}?limit=100"))
        .await?
        .ok()?;
    assert!(
        thread["thread"]["messages"][0]["body_text"]
            .as_str()
            .unwrap_or_default()
            .contains("Real MIME survives"),
        "{thread}"
    );
    let attachment = &thread["thread"]["messages"][0]["attachments"][0];
    assert_eq!(attachment["filename"], "proof.bin", "{thread}");
    let attachment_id = attachment["db_id"]
        .as_str()
        .ok_or_else(|| report!("received attachment omitted its database id"))?;
    let attachment_read = alice
        .get(&format!("/email/attachments/{attachment_id}"))
        .await?
        .ok()?;
    let download_url = attachment_read["attachment"]["data_url"]
        .as_str()
        .ok_or_else(|| report!("received attachment omitted download URL"))?;
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()?;
    assert_eq!(
        http.get(download_url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?
            .as_ref(),
        &[0, 1, 127, 128, 255]
    );
    let cross_account_attachment = bob
        .get(&format!("/email/attachments/{attachment_id}"))
        .await?;
    assert!(matches!(cross_account_attachment.status, 403 | 404));
    let settings_path = format!("/email/links/{alice_link}/imap/settings");
    let settings = alice.get(&settings_path).await?.ok()?;
    assert!(
        !serde_json::to_string(&settings)?
            .to_ascii_lowercase()
            .contains("password")
    );
    let other_settings = bob.get(&settings_path).await?;
    assert!(matches!(other_settings.status, 403 | 404));
    let update = json!(
    {
        "expectedRevision": settings[
            "revision"
        ],
        "roleOverrides": {
        },
        "excludedFolderIds": [
        ]
    }
    );
    alice
        .request(Method::PATCH, &settings_path, None, Some(&update))
        .await?
        .ok()?;
    let stale_settings = alice
        .request(Method::PATCH, &settings_path, None, Some(&update))
        .await?;
    assert_eq!(stale_settings.status, 409, "{}", stale_settings.text);
    let other_edit = bob
        .request(Method::PATCH, &settings_path, None, Some(&update))
        .await?;
    assert!(matches!(other_edit.status, 403 | 404));

    let forbidden = bob
        .get(&format!("/email/threads/{thread_id}?limit=100"))
        .await?;
    assert!(
        matches!(forbidden.status, 401 | 403 | 404),
        "{}: {}",
        forbidden.status,
        forbidden.text
    );
    let bob_threads = bob
        .get("/email/threads/previews/cursor/inbox?limit=100")
        .await?
        .ok()?;
    assert!(
        !bob_threads["items"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|item| item["name"] == received_subject)
    );
    assert!(
        lab.messages(bob.email())
            .await
            .context("independent isolation read before any mailbox mutation")?
            .as_array()
            .is_some_and(Vec::is_empty)
    );
    assert_ne!(alice_link, bob_link);

    alice
        .request(
            Method::PATCH,
            &format!("/email/threads/{thread_id}/state"),
            Some(alice_link),
            Some(&json!({"field":"read","value":true})),
        )
        .await?
        .ok()?;
    let provider_message_id = delivered["messageId"]
        .as_str()
        .ok_or_else(|| report!("provider oracle omitted Message-ID"))?;
    eventually(
        "Macro's read state at the real provider",
        DEFAULT_TIMEOUT,
        async || {
            let messages = lab
                .messages(alice.email())
                .await
                .context("independent read-state check before the scenario requests Archive")?;
            Ok(messages
                .as_array()
                .into_iter()
                .flatten()
                .any(|message| {
                    message["messageId"] == provider_message_id && message["read"] == true
                })
                .then_some(()))
        },
    )
    .await?;
    lab.set_read(alice.email(), provider_message_id, false)
        .await
        .context("independent unread write before the scenario requests Archive")?;
    eventually(
        "another client's unread change in Macro",
        DEFAULT_TIMEOUT,
        async || {
            let listed = alice
                .get("/email/threads/previews/cursor/inbox?limit=100")
                .await?
                .ok()?;
            Ok(listed["items"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|item| item["id"] == thread_id && item["isRead"] == false)
                .then_some(()))
        },
    )
    .await?;
    alice
        .request(
            Method::PATCH,
            &format!("/email/threads/{thread_id}/archived"),
            Some(alice_link),
            Some(&json!({"value":true})),
        )
        .await?
        .ok()?;
    eventually(
        "Macro's archive at the real provider",
        DEFAULT_TIMEOUT,
        async || {
            let messages = lab
                .messages(alice.email())
                .await
                .context("independent Archive check after the scenario requested archived=true")?;
            let matches: Vec<_> = messages
                .as_array()
                .into_iter()
                .flatten()
                .filter(|message| message["messageId"] == provider_message_id)
                .collect();
            Ok((matches.len() == 1 && matches[0]["folder"] == "Archive").then_some(()))
        },
    )
    .await?;

    let sent_subject = format!("Real SMTP {}", Uuid::now_v7());
    alice
        .request(
            Method::POST,
            "/email/messages",
            Some(alice_link),
            Some(&json!(
            {
                "message": {
                    "subject": sent_subject,
                    "to": [
                        {
                            "email": "recipient@example.net"
                        }
                    ],
                    "bcc": [
                        {
                            "email": "blind@example.net"
                        }
                    ],
                    "body_text": "Sent through the account's own SMTP submission."
                }
            }
            )),
        )
        .await?
        .ok()?;
    eventually(
        "one real SMTP delivery in Mailpit",
        DEFAULT_TIMEOUT,
        async || {
            let captured = lab.received().await?;
            let count = captured["messages"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|message| message["Subject"] == sent_subject)
                .count();
            if count > 1 {
                bail!("SMTP submission duplicated a message");
            }
            Ok((count == 1).then_some(()))
        },
    )
    .await?;
    let captured = lab.received().await?;
    let captured = captured["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|message| message["Subject"] == sent_subject)
        .ok_or_else(|| report!("SMTP capture disappeared"))?;
    // Mailpit deliberately synthesizes a Bcc display header from envelope-only
    // recipients. Inspect the real relay's original DATA instead of that rewrite.
    let original = eventually(
        "the real relay's original SMTP DATA",
        DEFAULT_TIMEOUT,
        async || lab.submission_mime(&sent_subject).await,
    )
    .await?;
    assert!(!original["headerNames"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|name| name.eq_ignore_ascii_case("bcc") || name.eq_ignore_ascii_case("resent-bcc")));
    use base64::Engine;
    let original = base64::engine::general_purpose::STANDARD.decode(
        original["mimeBase64"]
            .as_str()
            .ok_or_else(|| report!("relay capture has no original MIME"))?,
    )?;
    assert!(!String::from_utf8_lossy(&original).contains("blind@example.net"));
    assert!(
        captured["Bcc"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|recipient| recipient["Address"] == "blind@example.net"),
        "blind envelope recipient missing: {captured}"
    );
    preview(&alice, alice_link, "sent", &sent_subject).await?;
    let copies = lab.messages(alice.email()).await?;
    assert_eq!(
        copies
            .as_array()
            .into_iter()
            .flatten()
            .filter(|message| message["subject"] == sent_subject)
            .count(),
        1,
        "{copies}"
    );
    let mut reconnect = lab.connect_request(alice.email());
    reconnect["linkId"] = json!(alice_link);
    let reconnected = alice.submit_imap_connection(&reconnect).await?.ok()?;
    assert_eq!(reconnected["linkId"], alice_link.to_string());
    preview(&alice, alice_link, "sent", &sent_subject).await?;
    alice
        .delete(&format!("/email/links/{alice_link}"), None)
        .await?
        .ok()?;
    eventually(
        "the disconnected account unavailable to its owner",
        DEFAULT_TIMEOUT,
        async || {
            let settings = alice.get(&settings_path).await?;
            Ok((settings.status == 404).then_some(()))
        },
    )
    .await?;
    let bob_settings = bob
        .get(&format!("/email/links/{bob_link}/imap/settings"))
        .await?
        .ok()?;
    assert!(bob_settings["folders"].is_array());
    stack.finish().await
}

/// Delivers an already-scheduled legacy draft through the real scheduled
/// queue and SMTP path. The claim lock isolates the queue's routing step.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "the scenario restores its own draft to the pre-migration representation"
)]
async fn a_pre_rollout_schedule_routes_and_submits_once() -> Result<(), Report> {
    let stack = Stack::start_with(StackOptions {
        imap: true,
        ..Default::default()
    })
    .await?;
    let user = stack.unique_user("imap-legacy-schedule").await?;
    let link = user.link_imap().await?;
    let subject = format!("Legacy scheduled {}", Uuid::now_v7());
    let draft = user
        .request(
            Method::POST,
            "/email/drafts",
            Some(link),
            Some(&json!({ "draft": {
                "subject": subject,
                "to": [{ "email": "recipient@example.net" }],
                "body_text": "A draft scheduled before the routing migration."
            }})),
        )
        .await?
        .ok()?;
    let id: Uuid = serde_json::from_value(draft["draft"]["db_id"].clone())
        .context("draft response has no message ID")?;
    let generation = draft["draft"]["draft_generation"]
        .as_i64()
        .ok_or_else(|| report!("draft response has no generation"))?;
    user.request(
        Method::PUT,
        &format!("/email/drafts/scheduled/{id}?draft_generation={generation}"),
        Some(link),
        Some(&json!({ "send_time": "2099-01-01T09:00:00Z" })),
    )
    .await?
    .ok()?;

    let mut claim_lock = stack
        .db()
        .begin()
        .await
        .context("begin draft fixture transaction")?;
    // Both providers can relabel a legacy window. Hold both claim lanes while
    // the scheduled wake runs so it must route this draft itself.
    for lock in [
        "email.outlook.mutation-claims",
        "email.mailbox.mutation-claims:OUTLOOK",
        "email.mailbox.mutation-claims:IMAP",
    ] {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
            .bind(lock)
            .execute(&mut *claim_lock)
            .await
            .context("hold the draft claim lock")?;
    }
    let mut legacy = stack
        .db()
        .begin()
        .await
        .context("begin draft fixture transaction")?;
    sqlx::raw_sql(
        "ALTER TABLE email_mailbox_drafts DISABLE TRIGGER email_mailbox_drafts_derive_provider;
         ALTER TABLE email_scheduled_messages DISABLE TRIGGER email_scheduled_messages_rearm_draft;",
    )
    .execute(&mut *legacy)
    .await.context("disable draft routing triggers")?;
    let draft_rows = sqlx::query(
        "UPDATE email_mailbox_drafts SET provider=NULL, blocked_until=NULL
         WHERE message_id=$1 AND link_id=$2",
    )
    .bind(id)
    .bind(link)
    .execute(&mut *legacy)
    .await
    .context("restore the legacy draft and schedule")?
    .rows_affected();
    assert_eq!(draft_rows, 1);
    let schedule_rows = sqlx::query(
        "UPDATE email_scheduled_messages SET send_time=now()-interval '1 second'
         WHERE message_id=$1 AND link_id=$2",
    )
    .bind(id)
    .bind(link)
    .execute(&mut *legacy)
    .await
    .context("restore the legacy draft and schedule")?
    .rows_affected();
    assert_eq!(schedule_rows, 1);
    sqlx::raw_sql(
        "ALTER TABLE email_mailbox_drafts ENABLE TRIGGER email_mailbox_drafts_derive_provider;
         ALTER TABLE email_scheduled_messages ENABLE TRIGGER email_scheduled_messages_rearm_draft;",
    )
    .execute(&mut *legacy)
    .await
    .context("restore draft routing triggers")?;
    legacy
        .commit()
        .await
        .context("commit the legacy draft fixture")?;

    let event = json!({ "link_id": link, "message_id": id });
    stack.send_to_queue("scheduled", &event).await?;
    eventually("the scheduled wake to finish", DEFAULT_TIMEOUT, || async {
        Ok((stack.queue_depth("scheduled").await? == 0).then_some(()))
    })
    .await?;
    let routed: Option<String> =
        sqlx::query_scalar("SELECT provider::text FROM email_mailbox_drafts WHERE message_id=$1")
            .bind(id)
            .fetch_one(stack.db())
            .await
            .context("read the provider after the scheduled wake")?;
    assert_eq!(
        routed.as_deref(),
        Some("IMAP"),
        "the wake must route the draft before a worker claims it"
    );
    claim_lock
        .commit()
        .await
        .context("release the draft claim locks")?;

    preview(&user, link, "sent", &subject).await?;
    stack.send_to_queue("scheduled", &event).await?;
    eventually(
        "the duplicate scheduled wake to finish",
        DEFAULT_TIMEOUT,
        || async { Ok((stack.queue_depth("scheduled").await? == 0).then_some(())) },
    )
    .await?;

    let captured = stack.imap_lab()?.received().await?;
    assert_eq!(
        captured["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|message| message["Subject"] == subject)
            .count(),
        1,
    );
    stack.finish().await
}

/// A deploy kills the worker, and the IMAP engine in it, while a claimed send
/// is connecting to SMTP: before any terminator. The replacement worker
/// submits the same send again once the leases expire, so it is delivered
/// exactly once. Fails when the claimed send is left unconfirmed with nothing
/// delivered, or when it is delivered twice.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "the scenario brings its own send due and expires the killed worker's leases"
)]
async fn a_send_killed_before_its_terminator_is_submitted_once_after_restart() -> Result<(), Report>
{
    let mut stack = Stack::start_with(StackOptions {
        imap: true,
        ..Default::default()
    })
    .await?;
    let user = stack.unique_user("imap-interrupted-send").await?;
    let link = user.link_imap().await?;
    let subject = format!("Interrupted send {}", Uuid::now_v7());
    let draft = user
        .request(
            Method::POST,
            "/email/drafts",
            Some(link),
            Some(&json!({ "draft": {
                "subject": subject,
                "to": [{ "email": "recipient@example.net" }],
                "body_text": "Sent once, after the worker comes back."
            }})),
        )
        .await?
        .ok()?;
    let id: Uuid = serde_json::from_value(draft["draft"]["db_id"].clone())
        .context("draft response has no message ID")?;
    let generation = draft["draft"]["draft_generation"]
        .as_i64()
        .ok_or_else(|| report!("draft response has no generation"))?;

    // Submission reaches a listener that accepts and never greets, so the
    // engine is held before its first SMTP reply.
    let held = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .context("bind the silent submission listener")?;
    let held_address = held.local_addr()?.to_string();
    let (connected, mut connection) = tokio::sync::mpsc::unbounded_channel();
    let silent = tokio::spawn(async move {
        let mut sockets = Vec::new();
        while let Ok((socket, _)) = held.accept().await {
            sockets.push(socket);
            let _ = connected.send(());
        }
    });
    stack.stop_workers().await;
    stack.route_worker_submission(Some(&held_address))?;
    stack.start_workers()?;
    user.request(
        Method::PUT,
        &format!("/email/drafts/scheduled/{id}?draft_generation={generation}"),
        Some(link),
        Some(&json!({ "send_time": "2099-01-01T09:00:00Z" })),
    )
    .await?
    .ok()?;
    // Only a future time is accepted; bring it due and wake the send.
    let due = sqlx::query(
        "UPDATE email_scheduled_messages SET send_time = now() - interval '1 second'
         WHERE message_id = $1 AND link_id = $2",
    )
    .bind(id)
    .bind(link)
    .execute(stack.db())
    .await
    .context("bring the send due")?
    .rows_affected();
    assert_eq!(due, 1);
    stack
        .send_to_queue("scheduled", &json!({ "link_id": link, "message_id": id }))
        .await?;
    tokio::time::timeout(DEFAULT_TIMEOUT, connection.recv())
        .await
        .context("the worker never connected to submission")?;
    stack.stop_workers().await;
    silent.abort();
    let stage: Option<String> = sqlx::query_scalar(
        "SELECT checkpoint->>'stage' FROM email_mailbox_drafts WHERE message_id = $1",
    )
    .bind(id)
    .fetch_one(stack.db())
    .await
    .context("read the draft checkpoint")?;
    assert_eq!(stage.as_deref(), Some("submitting"));
    let lab = stack.imap_lab()?;
    let delivered = |captured: &Value| {
        captured["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|message| message["Subject"] == subject)
            .count()
    };
    assert_eq!(delivered(&lab.received().await?), 0);

    // The killed worker's leases expire, as they would after their budgets.
    sqlx::query("UPDATE email_mailbox_drafts SET lease_until = now() WHERE message_id = $1")
        .bind(id)
        .execute(stack.db())
        .await
        .context("expire the draft lease")?;
    sqlx::query("UPDATE imap_accounts SET lease_until = now() WHERE link_id = $1")
        .bind(link)
        .execute(stack.db())
        .await
        .context("expire the engine's command lease")?;
    stack.route_worker_submission(None)?;
    stack.start_workers()?;
    preview(&user, link, "sent", &subject).await?;
    eventually("the one delivery", DEFAULT_TIMEOUT, || async {
        Ok((delivered(&lab.received().await?) == 1).then_some(()))
    })
    .await?;
    let state: String =
        sqlx::query_scalar("SELECT state FROM email_mailbox_drafts WHERE message_id = $1")
            .bind(id)
            .fetch_one(stack.db())
            .await
            .context("read the settled draft")?;
    assert_eq!(state, "sent");
    assert_eq!(delivered(&lab.received().await?), 1);
    stack.finish().await
}
