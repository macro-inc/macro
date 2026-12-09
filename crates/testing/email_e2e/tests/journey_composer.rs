//! A day in the web composer, end to end over the GraphQL API the web app
//! uses: open a thread, reply from a saved draft, send it, take back the
//! read and Done state, and throw away a second draft. Then a new message to
//! several people with a signature, through the same path.
//!
//! Every step is checked twice: as Macro answers it (GraphQL, as the app
//! reads it) and at the provider, where the user's other mail clients see it.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use email_e2e::{
    Inbox, Mail, Provider, ProviderMessage, Report, Stack, StackOptions, gmail_emulator,
};
use serde_json::{Value, json};
use uuid::Uuid;

/// What the app reads of a thread after each step.
const THREAD: &str = "query($threadId: ID!) { user { id emailThread(input: { threadId: $threadId }) { \
    id isRead inboxVisible linkId hasReceivedMail reminderReturnedAt \
    latestInboundMessageTs latestOutboundMessageTs latestNonSpamMessageTs \
    mailAllPreview { id subject isDraft } mailDraftPreview { id isDraft } mailSentPreview { id } \
    mailDraftState { drafts { id macroDraft } } \
    messages(offset: 0, limit: 50) { id threadId isRead isDraft isSent draftGeneration subject \
      bodyText bodyHtmlSanitized from { email } to { email } cc { email } bcc { email } } } } }";

/// The fields of a thread a mutation answers with.
const THREAD_FIELDS: &str = "id isRead inboxVisible \
    messages(offset: 0, limit: 50) { id isDraft isSent draftGeneration bodyText }";

/// The signature the composer froze at Send.
const SIGNATURE: &str = r#"<p style="margin:0">Ada Example, Operations</p>"#;

/// A stack that serves the GraphQL API.
async fn stack_with_graphql() -> Result<Stack, Report> {
    Stack::start_with(StackOptions {
        document_storage: true,
        ..StackOptions::default()
    })
    .await
}

/// An HTML body the way the composer hands it over: base64, URL-safe,
/// unpadded.
fn html(body: &str) -> String {
    URL_SAFE_NO_PAD.encode(body)
}

/// The thread as the app reads it, or null once it is gone.
async fn thread(inbox: &Inbox, thread_id: &str) -> Result<Value, Report> {
    let data = inbox
        .user()
        .graphql(THREAD, &json!({ "threadId": thread_id }))
        .await?;
    Ok(data["user"]["emailThread"].clone())
}

/// The thread's messages, as the app reads them.
fn messages(thread: &Value) -> Vec<Value> {
    thread["messages"].as_array().cloned().unwrap_or_default()
}

/// A thread mutation that takes `{ threadId }` and answers the thread.
async fn thread_mutation(inbox: &Inbox, name: &str, input: &Value) -> Result<Value, Report> {
    let input_type = format!("{}Input", upper_first(name));
    let query = format!(
        "mutation($input: {input_type}!) {{ {name}(input: $input) {{ {THREAD_FIELDS} }} }}"
    );
    let data = inbox
        .user()
        .graphql(&query, &json!({ "input": input }))
        .await?;
    Ok(data[name].clone())
}

fn upper_first(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// `saveEmailDraft` on this inbox; answers `{ draftId, draft, thread }`.
async fn save_draft(inbox: &Inbox, input: &Value) -> Result<Value, Report> {
    let mut input = input.clone();
    input["linkId"] = json!(inbox.link_id());
    let query = format!(
        "mutation($input: SaveEmailDraftInput!) {{ saveEmailDraft(input: $input) {{ \
         draftId draft {{ id isDraft draftGeneration bodyText }} thread {{ {THREAD_FIELDS} }} }} }}"
    );
    let data = inbox
        .user()
        .graphql(&query, &json!({ "input": input }))
        .await?;
    Ok(data["saveEmailDraft"].clone())
}

/// The message at the provider whose subject is `subject` and that is not a
/// draft, once there is one.
async fn delivered(inbox: &Inbox, subject: &str) -> Result<ProviderMessage, Report> {
    inbox
        .wait_for_provider_message(&format!("{subject:?} delivered"), |message| {
            message.subject == subject && !is_draft(message)
        })
        .await
}

/// Whether the provider holds the message as a draft.
fn is_draft(message: &ProviderMessage) -> bool {
    message
        .labels
        .iter()
        .any(|label| label == "DRAFT" || label.eq_ignore_ascii_case("drafts"))
}

/// The copies of `subject` the provider holds that are not drafts.
fn copies(inbox: &Inbox, subject: &str) -> Result<usize, Report> {
    Ok(inbox
        .provider_messages()?
        .iter()
        .filter(|message| message.subject == subject && !is_draft(message))
        .count())
}

/// Replying from the composer: the thread is marked seen, a reply is saved
/// as a draft and edited, Send delivers the edited reply once and leaves
/// the thread with the two messages and no draft; the thread is then marked
/// unread and Done, and a second draft is thrown away. Each change reaches
/// the provider.
///
/// When it fails, the web app's own path is broken: a draft does not keep
/// an edit, a reply goes out twice or not as written, read or Done does not
/// reach Gmail or Outlook, or a discarded draft stays behind.
async fn reply_from_the_composer_round_trip(provider: Provider) -> Result<(), Report> {
    let stack = stack_with_graphql().await?;
    let ada = stack.user("ada").await?;
    let grace = stack.user("grace").await?;
    let inbox = ada.link(provider, ada.email()).await?;
    let correspondent = grace.link(provider, grace.email()).await?;

    let question = inbox.deliver(&Mail::new(
        &format!("Grace <{}>", grace.email()),
        "Venue for the offsite",
        "Which hall should we book?",
    ))?;
    let preview = inbox
        .wait_for_preview("inbox", "Venue for the offsite")
        .await?;
    let thread_id = preview["id"].as_str().unwrap_or_default().to_owned();
    let opened = thread(&inbox, &thread_id).await?;
    assert_eq!(opened["isRead"], false, "{opened}");
    // What the mail views sort and file the thread by: received mail, in this
    // inbox, never sent from, never returned by a reminder.
    assert_eq!(opened["hasReceivedMail"], true, "{opened}");
    assert_eq!(opened["linkId"], inbox.link_id().to_string(), "{opened}");
    assert!(opened["latestInboundMessageTs"].is_string(), "{opened}");
    assert_eq!(
        opened["latestNonSpamMessageTs"], opened["latestInboundMessageTs"],
        "{opened}"
    );
    assert!(opened["latestOutboundMessageTs"].is_null(), "{opened}");
    assert!(opened["reminderReturnedAt"].is_null(), "{opened}");
    assert_eq!(
        opened["mailAllPreview"]["subject"], "Venue for the offsite",
        "{opened}"
    );
    assert_eq!(opened["mailAllPreview"]["isDraft"], false, "{opened}");
    assert!(opened["mailDraftPreview"].is_null(), "{opened}");
    assert!(opened["mailSentPreview"].is_null(), "{opened}");
    let received_id = messages(&opened)
        .first()
        .and_then(|message| message["id"].as_str().map(str::to_owned))
        .ok_or_else(|| rootcause::report!("the thread has no message: {opened}"))?;

    // Opening the thread marks it seen, in Macro and at the provider.
    let seen = thread_mutation(
        &inbox,
        "markEmailThreadSeen",
        &json!({ "threadId": thread_id }),
    )
    .await?;
    assert_eq!(seen["isRead"], true, "{seen}");
    inbox
        .wait_for_provider_message("the question to be read at the provider", |message| {
            message.id == question.id && message.read
        })
        .await?;

    // A reply is saved as a draft, then edited.
    let handle = Uuid::now_v7();
    let reply = |generation: i64, text: &str| {
        json!({
            "draftId": handle,
            "draftGeneration": generation,
            "replyingToId": received_id,
            "threadDbId": thread_id,
            "subject": "Re: Venue for the offsite",
            "to": [{ "email": grace.email() }],
            "bodyText": text,
            "bodyHtml": html(&format!("<html><body><div>{text}</div></body></html>")),
        })
    };
    let first = save_draft(&inbox, &reply(0, "The hall works.")).await?;
    let draft_id = first["draftId"].as_str().unwrap_or_default().to_owned();
    assert_eq!(first["draft"]["isDraft"], true, "{first}");
    assert_eq!(first["thread"]["id"], thread_id.as_str(), "{first}");
    let generation = first["draft"]["draftGeneration"]
        .as_i64()
        .unwrap_or_default();

    let edited_text = "The hall works. Booked for Friday.";
    let edited = save_draft(&inbox, &reply(generation, edited_text)).await?;
    assert_eq!(
        edited["draftId"],
        draft_id.as_str(),
        "the edit made another draft: {edited}"
    );
    let generation = edited["draft"]["draftGeneration"]
        .as_i64()
        .unwrap_or_default();
    let with_draft = thread(&inbox, &thread_id).await?;
    let drafts: Vec<Value> = messages(&with_draft)
        .into_iter()
        .filter(|message| message["isDraft"] == true)
        .collect();
    assert_eq!(drafts.len(), 1, "one draft in the thread: {drafts:?}");
    assert_eq!(drafts[0]["bodyText"], edited_text, "{drafts:?}");
    // The Drafts view shows the thread by its draft, and the app has what it
    // needs to take the draft back out of the views.
    assert_eq!(
        with_draft["mailDraftPreview"]["id"], drafts[0]["id"],
        "{with_draft}"
    );
    assert_eq!(
        with_draft["mailDraftPreview"]["isDraft"], true,
        "{with_draft}"
    );
    let draft_entries = with_draft["mailDraftState"]["drafts"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(draft_entries.len(), 1, "{with_draft}");
    assert_eq!(draft_entries[0]["id"], drafts[0]["id"], "{with_draft}");
    assert_eq!(draft_entries[0]["macroDraft"], true, "{with_draft}");
    if provider == Provider::Outlook {
        // Outlook keeps Macro's drafts in its Drafts folder.
        inbox
            .wait_for_provider_message("the reply draft in Outlook", |message| {
                message.subject == "Re: Venue for the offsite" && is_draft(message)
            })
            .await?;
    }

    // Send delivers the edited reply, once, in the same conversation.
    let attempt_id = Uuid::now_v7();
    let accepted = inbox
        .send_attempt(attempt_id, &reply(generation, edited_text), &json!({}))
        .await?;
    assert_eq!(accepted["status"], "ACCEPTED", "{accepted}");
    let sent = inbox.wait_for_send_attempt(attempt_id, "SENT").await?;
    assert_eq!(sent["message"]["threadId"], thread_id.as_str(), "{sent}");
    let arrived = correspondent
        .wait_for_preview("inbox", "Re: Venue for the offsite")
        .await?;
    let arrived = correspondent
        .thread(arrived["id"].as_str().unwrap_or_default())
        .await?;
    assert!(
        arrived["messages"][0]["body_text"]
            .as_str()
            .is_some_and(|text| text.contains("Booked for Friday")),
        "the recipient got another text: {arrived}"
    );
    let own_copy = delivered(&inbox, "Re: Venue for the offsite").await?;
    assert_eq!(
        own_copy.thread_id, question.thread_id,
        "the reply left its conversation"
    );

    let sent_thread = thread(&inbox, &thread_id).await?;
    let after_send = messages(&sent_thread);
    assert_eq!(
        after_send.len(),
        2,
        "the question and the reply: {after_send:?}"
    );
    assert!(
        after_send.iter().all(|message| message["isDraft"] == false),
        "a draft is left in the thread: {after_send:?}"
    );
    assert_eq!(
        after_send
            .iter()
            .filter(|message| message["isSent"] == true)
            .count(),
        1
    );
    // The Sent view files the thread by the reply; no draft is left to show.
    let reply_id = after_send
        .iter()
        .find(|message| message["isSent"] == true)
        .map(|message| message["id"].clone());
    assert_eq!(
        Some(&sent_thread["mailSentPreview"]["id"]),
        reply_id.as_ref(),
        "{sent_thread}"
    );
    assert!(
        sent_thread["latestOutboundMessageTs"].is_string(),
        "{sent_thread}"
    );
    assert!(sent_thread["mailDraftPreview"].is_null(), "{sent_thread}");
    assert_eq!(sent_thread["hasReceivedMail"], true, "{sent_thread}");

    // Mark unread, then Done.
    let unread = thread_mutation(
        &inbox,
        "markEmailThreadUnread",
        &json!({ "threadId": thread_id }),
    )
    .await?;
    assert_eq!(unread["isRead"], false, "{unread}");
    inbox
        .wait_for_provider_message("the question to be unread at the provider", |message| {
            message.id == question.id && !message.read
        })
        .await?;
    let done = thread_mutation(
        &inbox,
        "setEmailThreadArchived",
        &json!({ "threadId": thread_id, "archived": true }),
    )
    .await?;
    assert_eq!(done["inboxVisible"], false, "{done}");
    inbox
        .wait_for_provider_message(
            "the question to leave the inbox at the provider",
            |message| message.id == question.id && !message.in_inbox,
        )
        .await?;
    assert!(
        !inbox
            .previews("inbox")
            .await?
            .iter()
            .any(|listed| listed["id"] == thread_id.as_str()),
        "the thread is still listed in the inbox"
    );

    // A second draft, then Discard.
    let second_handle = Uuid::now_v7();
    let second = save_draft(
        &inbox,
        &json!({
            "draftId": second_handle,
            "subject": "Catering",
            "to": [{ "email": grace.email() }],
            "bodyText": "Not sure yet.",
        }),
    )
    .await?;
    let second_thread = second["thread"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    inbox.wait_for_preview("drafts", "Catering").await?;
    if provider == Provider::Outlook {
        inbox
            .wait_for_provider_message("the second draft in Outlook", |message| {
                message.subject == "Catering" && is_draft(message)
            })
            .await?;
    }
    let deleted = inbox
        .user()
        .graphql(
            "mutation($input: DeleteEmailDraftInput!) { deleteEmailDraft(input: $input) { \
             draftId deleted threadDeleted threadId } }",
            &json!({ "input": {
                "draftId": second_handle,
                "draftGeneration": second["draft"]["draftGeneration"],
            } }),
        )
        .await?;
    let deleted = &deleted["deleteEmailDraft"];
    assert_eq!(deleted["deleted"], true, "{deleted}");
    assert!(
        !inbox
            .previews("drafts")
            .await?
            .iter()
            .any(|listed| listed["name"] == "Catering"),
        "the discarded draft is still under Drafts"
    );
    match provider {
        // Gmail drafts live only in Macro: the draft-only thread goes at once.
        Provider::Gmail => {
            assert_eq!(deleted["threadDeleted"], true, "{deleted}");
            assert!(thread(&inbox, &second_thread).await?.is_null());
        }
        // An Outlook draft is deleted at Outlook first; its thread goes once
        // the mailbox no longer holds it.
        Provider::Outlook => {
            email_e2e::eventually(
                "the discarded draft to leave Outlook",
                email_e2e::DEFAULT_TIMEOUT,
                async || {
                    let gone = inbox
                        .provider_messages()?
                        .iter()
                        .all(|message| message.subject != "Catering");
                    Ok(gone.then_some(()))
                },
            )
            .await?;
            email_e2e::eventually(
                "the draft-only thread to go",
                email_e2e::DEFAULT_TIMEOUT,
                async || {
                    Ok(thread(&inbox, &second_thread)
                        .await?
                        .is_null()
                        .then_some(()))
                },
            )
            .await?;
            assert!(
                inbox
                    .provider_messages()?
                    .iter()
                    .any(|message| message.subject == "Re: Venue for the offsite"),
                "the discard took the sent reply with it"
            );
        }
    }

    // Nothing else left: one reply at the recipient, and the discarded
    // draft never went anywhere. A later mail is the barrier.
    inbox
        .send(&json!({
            "subject": "Barrier",
            "to": [{ "email": grace.email() }],
            "body_text": "Later.",
        }))
        .await?;
    correspondent.wait_for_preview("inbox", "Barrier").await?;
    assert_eq!(copies(&correspondent, "Re: Venue for the offsite")?, 1);
    assert_eq!(copies(&correspondent, "Catering")?, 0);

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_reply_from_the_composer_round_trip() -> Result<(), Report> {
    reply_from_the_composer_round_trip(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_reply_from_the_composer_round_trip() -> Result<(), Report> {
    reply_from_the_composer_round_trip(Provider::Outlook).await
}

/// A new message from the composer to one recipient, one copied and one
/// blind-copied: each gets it once, with the signature the composer froze
/// at Send under the text; the copied recipient sees the visible
/// recipients and not the blind one.
///
/// When it fails, a recipient is dropped, the blind copy leaks to the
/// others, or the signature is missing from what people receive.
async fn new_message_to_several_people_carries_the_signature(
    provider: Provider,
) -> Result<(), Report> {
    let stack = stack_with_graphql().await?;
    let ada = stack.user("ada").await?;
    let grace = stack.user("grace").await?;
    let alan = stack.user("alan").await?;
    let joan = stack.user("joan").await?;
    let inbox = ada.link(provider, ada.email()).await?;
    let to = grace.link(provider, grace.email()).await?;
    let cc = alan.link(provider, alan.email()).await?;
    let bcc = joan.link(provider, joan.email()).await?;

    // The composer's From offers the inbox's own address first. Outlook has
    // no aliases: it is that address alone, under no name of its own.
    let offered = send_as(&inbox).await?;
    assert_eq!(
        offered.first().map(|(email, _)| email.as_str()),
        Some(ada.email()),
        "{offered:?}"
    );
    if provider == Provider::Outlook {
        assert_eq!(offered, [(ada.email().to_owned(), String::new())]);
    }

    let attempt_id = Uuid::now_v7();
    let text = "The plan for next quarter is attached below.";
    let accepted = inbox
        .send_attempt(
            attempt_id,
            &json!({
                "draftId": Uuid::now_v7(),
                "subject": "Quarter plan",
                "to": [{ "email": grace.email(), "name": "Grace" }],
                "cc": [{ "email": alan.email(), "name": "Alan" }],
                "bcc": [{ "email": joan.email(), "name": "Joan" }],
                "bodyText": text,
                "bodyHtml": html(&format!("<html><body><div>{text}</div></body></html>")),
            }),
            &json!({ "signatureHtml": SIGNATURE, "includeSignature": true }),
        )
        .await?;
    assert_eq!(accepted["status"], "ACCEPTED", "{accepted}");
    let sent = inbox.wait_for_send_attempt(attempt_id, "SENT").await?;
    assert_eq!(sent["message"]["bcc"][0]["email"], joan.email(), "{sent}");

    for recipient in [&to, &cc, &bcc] {
        let preview = recipient.wait_for_preview("inbox", "Quarter plan").await?;
        assert_eq!(preview["senderEmail"], ada.email(), "{preview}");
        let received = recipient
            .thread(preview["id"].as_str().unwrap_or_default())
            .await?;
        let message = &received["messages"][0];
        let html = message["body_html_sanitized"].as_str().unwrap_or_default();
        let body = html.find("next quarter");
        let signature = html.find("Ada Example, Operations");
        assert!(
            body.is_some() && signature.is_some() && body < signature,
            "{} got no signature under the text: {message}",
            recipient.email()
        );
        assert_eq!(
            html.matches("Ada Example, Operations").count(),
            1,
            "the signature is there more than once: {message}"
        );
    }

    // What the copied recipient sees: who it was to and copied to, and no
    // blind copy.
    let at_cc = cc.wait_for_preview("inbox", "Quarter plan").await?;
    let at_cc = cc.thread(at_cc["id"].as_str().unwrap_or_default()).await?;
    let visible = at_cc["messages"][0].to_string();
    assert!(visible.contains(grace.email()), "{visible}");
    assert!(visible.contains(alan.email()), "{visible}");
    assert!(
        !visible.contains(joan.email()),
        "the blind copy leaked: {visible}"
    );

    // One copy each, and the sender's own copy is in Sent. A later mail
    // to the same people is the barrier.
    inbox.wait_for_preview("sent", "Quarter plan").await?;
    inbox
        .send(&json!({
            "subject": "Barrier",
            "to": [
                { "email": grace.email() },
                { "email": alan.email() },
                { "email": joan.email() },
            ],
            "body_text": "Later.",
        }))
        .await?;
    for recipient in [&to, &cc, &bcc] {
        recipient.wait_for_preview("inbox", "Barrier").await?;
    }
    for recipient in [&to, &cc, &bcc] {
        assert_eq!(
            copies(recipient, "Quarter plan")?,
            1,
            "{}",
            recipient.email()
        );
    }

    // Sent correspondence feeds composer recipient scoring across To/Cc/Bcc,
    // excluding the sender's own address.
    inbox.wait_for_preview("sent", "Barrier").await?;
    let scores = inbox
        .user()
        .graphql(RECIPIENT_SCORES, &json!({ "limit": 50 }))
        .await?;
    let scored = scores["user"]["emailRecipientScores"]
        .as_array()
        .expect("emailRecipientScores array");
    let scored_ids: Vec<&str> = scored
        .iter()
        .filter_map(|row| row["userId"].as_str())
        .collect();
    for recipient in [&grace, &alan, &joan] {
        let expected = format!("macro|{}", recipient.email().to_ascii_lowercase());
        assert!(
            scored_ids.contains(&expected.as_str()),
            "missing scored recipient {expected} in {scored:?}"
        );
    }
    let self_id = format!("macro|{}", ada.email().to_ascii_lowercase());
    assert!(
        !scored_ids.contains(&self_id.as_str()),
        "sender address leaked into recipient scores: {scored:?}"
    );

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_new_message_to_several_people_carries_the_signature() -> Result<(), Report> {
    new_message_to_several_people_carries_the_signature(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_new_message_to_several_people_carries_the_signature() -> Result<(), Report> {
    new_message_to_several_people_carries_the_signature(Provider::Outlook).await
}

const SEND_AS: &str = "query { user { id emailLinks { id sendAs { emailAddress displayName } } } }";
const RECIPIENT_SCORES: &str = "query($limit: Int) { user { id emailRecipientScores(limit: $limit) { userId frecencyMs lastSentMs } } }";

/// The addresses the composer's From offers for an inbox, with their names.
async fn send_as(inbox: &Inbox) -> Result<Vec<(String, String)>, Report> {
    let data = inbox.user().graphql(SEND_AS, &json!({})).await?;
    let link_id = inbox.link_id().to_string();
    let links = data["user"]["emailLinks"].as_array();
    let senders = links
        .into_iter()
        .flatten()
        .filter(|link| link["id"] == link_id.as_str())
        .filter_map(|link| link["sendAs"].as_array());
    Ok(senders
        .flatten()
        .map(|sender| {
            (
                sender["emailAddress"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                sender["displayName"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            )
        })
        .collect())
}

/// A send-as alias of a Gmail mailbox, verified there or still pending.
fn alias(email: &str, name: &str, verified: bool) -> gmail_emulator::SeedSendAs {
    gmail_emulator::SeedSendAs {
        email: email.to_owned(),
        name: Some(name.to_owned()),
        signature: None,
        verified,
    }
}

/// The From list of a Gmail inbox is the mailbox's address and the aliases
/// Gmail has verified, never one still pending; and it follows Gmail: once
/// the pending alias is verified there and another removed, a message sent
/// from the newly verified alias goes out under it and the list shows the
/// aliases as Gmail now has them.
///
/// When it fails, the composer offers an address Gmail will not send from,
/// misses an alias the user set up, or keeps offering one they removed.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_from_list_is_the_verified_aliases_and_follows_gmail() -> Result<(), Report> {
    let stack = stack_with_graphql().await?;
    let ada = stack.user("ada").await?;
    let grace = stack.user("grace").await?;
    let (sales, billing) = ("sales@example.com", "billing@example.com");
    stack.gmail().add_mailbox(&gmail_emulator::SeedMailbox {
        email: ada.email().to_owned(),
        send_as: vec![
            alias(sales, "Sales", true),
            alias(billing, "Billing", false),
        ],
        ..Default::default()
    })?;
    let inbox = ada.link_gmail().await?;
    let to = grace.link_gmail().await?;

    let offered = send_as(&inbox).await?;
    let addresses: Vec<&str> = offered.iter().map(|(email, _)| email.as_str()).collect();
    assert_eq!(addresses, [ada.email(), sales], "{offered:?}");
    assert_eq!(offered[1].1, "Sales");

    // At Gmail the pending alias is verified and the other one removed.
    stack
        .gmail()
        .set_send_as(ada.email(), vec![alias(billing, "Billing", true)])?;
    // Sending asks Gmail for the aliases anew, so the alias verified a
    // moment ago can be sent from at once.
    let attempt_id = Uuid::now_v7();
    let text = "Your invoice is on its way.";
    inbox
        .send_attempt(
            attempt_id,
            &json!({
                "draftId": Uuid::now_v7(),
                "senderEmail": billing,
                "subject": "Invoice",
                "to": [{ "email": grace.email(), "name": "Grace" }],
                "bodyText": text,
                "bodyHtml": html(&format!("<html><body><div>{text}</div></body></html>")),
            }),
            &json!({}),
        )
        .await?;
    inbox.wait_for_send_attempt(attempt_id, "SENT").await?;
    let sent = delivered(&inbox, "Invoice").await?;
    assert!(
        sent.from
            .as_deref()
            .is_some_and(|from| from.contains(billing)),
        "{sent:?}"
    );
    let preview = to.wait_for_preview("inbox", "Invoice").await?;
    assert_eq!(preview["senderEmail"], billing, "{preview}");
    // Ada's own Sent shows the alias as the sender too.
    let own = inbox.wait_for_preview("sent", "Invoice").await?;
    assert_eq!(own["senderEmail"], billing, "{own}");

    let offered = send_as(&inbox).await?;
    let addresses: Vec<&str> = offered.iter().map(|(email, _)| email.as_str()).collect();
    assert_eq!(addresses, [ada.email(), billing], "{offered:?}");

    stack.finish().await
}
