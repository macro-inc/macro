use email_api_client_core::models::{
    EmailApiError, FolderRole, MailboxChangePage, ProviderId, RoundStart, StreamPosition,
    StreamToken,
};
use email_api_client_core::ports::{FolderChangeReader, MailboxContentReader};
use email_types::email::service::message::RecentMailFolder;
use uuid::Uuid;

use super::{ADA, folders, id, message_id, start, token};
use crate::{MessageChange, NewMessage, OutlookEmulator};

fn seed_with_inbox(count: usize) -> String {
    let mut seed = format!("mailboxes:\n  - email: {ADA}\n    messages:\n");
    for index in 0..count {
        seed.push_str(&format!(
            "      - subject: Message {index:03}\n        text: Body {index}\n"
        ));
    }
    seed
}

/// Reads a delta round to its checkpoint.
async fn round(
    api: &impl FolderChangeReader,
    token: &email_api_client_core::models::AccessToken,
    folder: &ProviderId,
    mut position: Option<StreamToken>,
) -> (Vec<MailboxChangePage>, StreamToken) {
    let mut pages = Vec::new();
    loop {
        let page = api
            .folder_changes(token, folder, position.as_ref(), RoundStart::Unordered)
            .await
            .unwrap();
        let next = page.position.clone();
        pages.push(page);
        match next {
            StreamPosition::Continue(next) => position = Some(next),
            StreamPosition::Checkpoint(checkpoint) => return (pages, checkpoint),
        }
    }
}

#[tokio::test]
async fn first_delta_round_pages_through_the_folder_with_skip_tokens() {
    let (emulator, api) = start(&seed_with_inbox(250)).await;
    let token = token(&emulator, ADA);

    let (pages, _checkpoint) = round(&api, &token, &id("inbox"), None).await;

    let sizes: Vec<usize> = pages.iter().map(|page| page.changed.len()).collect();
    assert_eq!(sizes, vec![100, 100, 50]);
    let mut seen: Vec<&ProviderId> = pages.iter().flat_map(|page| &page.changed).collect();
    seen.sort_by_key(|id| id.as_str().to_owned());
    seen.dedup();
    assert_eq!(seen.len(), 250);
    assert!(pages.iter().all(|page| page.removed.is_empty()));
}

#[tokio::test]
async fn a_round_that_fills_its_last_page_ends_with_an_empty_one() {
    let (emulator, api) = start(&seed_with_inbox(200)).await;
    let token = token(&emulator, ADA);

    let (pages, _checkpoint) = round(&api, &token, &id("inbox"), None).await;

    let sizes: Vec<usize> = pages.iter().map(|page| page.changed.len()).collect();
    assert_eq!(sizes, vec![100, 100, 0]);
}

/// The delta pages a plain HTTP client reads by following the links, and the
/// delta link the round ends with.
async fn raw_round(
    emulator: &OutlookEmulator,
    first: String,
    prefer: Option<&str>,
) -> (Vec<usize>, String) {
    let http = reqwest::Client::new();
    let access_token = emulator.access_token(ADA).unwrap();
    let mut url = first;
    let mut sizes = Vec::new();
    loop {
        let mut request = http.get(&url).bearer_auth(&access_token);
        if let Some(prefer) = prefer {
            request = request.header("Prefer", prefer);
        }
        let page: serde_json::Value = request.send().await.unwrap().json().await.unwrap();
        sizes.push(page["value"].as_array().unwrap().len());
        match page["@odata.nextLink"].as_str() {
            Some(next) => url = next.to_string(),
            None => {
                return (
                    sizes,
                    page["@odata.deltaLink"].as_str().unwrap().to_string(),
                );
            }
        }
    }
}

#[tokio::test]
async fn delta_pages_are_sized_by_the_prefer_header_and_top_caps_the_round() {
    let (emulator, _api) = start(&seed_with_inbox(45)).await;
    let delta = format!(
        "{}/v1.0/me/mailFolders/inbox/messages/delta",
        emulator.base_url()
    );

    let (unsized_pages, _) = raw_round(&emulator, delta.clone(), None).await;
    assert_eq!(unsized_pages, vec![10, 10, 10, 10, 5]);

    let (sized, _) = raw_round(&emulator, delta.clone(), Some("odata.maxpagesize=20")).await;
    assert_eq!(sized, vec![20, 20, 5]);

    // `$top` ends the round at 25 entries, and the next round does not
    // report the 20 it left out.
    let (capped, checkpoint) = raw_round(&emulator, format!("{delta}?$top=25"), None).await;
    assert_eq!(capped, vec![10, 10, 5]);
    let (after, _) = raw_round(&emulator, checkpoint, None).await;
    assert_eq!(after, vec![0]);
}

#[tokio::test]
async fn later_rounds_report_only_what_changed_since_the_checkpoint() {
    let (emulator, api) = start(&seed_with_inbox(3)).await;
    let token = token(&emulator, ADA);
    let inbox = id("inbox");
    let (_, checkpoint) = round(&api, &token, &inbox, None).await;

    let (pages, checkpoint) = round(&api, &token, &inbox, Some(checkpoint)).await;
    assert_eq!(pages.len(), 1);
    assert!(pages[0].changed.is_empty() && pages[0].removed.is_empty());

    let read = message_id(&emulator, ADA, "Message 000");
    let moved = message_id(&emulator, ADA, "Message 001");
    let deleted = message_id(&emulator, ADA, "Message 002");
    let arrived = emulator
        .deliver(
            ADA,
            &NewMessage {
                subject: Some("New mail".into()),
                ..NewMessage::default()
            },
        )
        .unwrap();
    let mark_read = MessageChange {
        read: Some(true),
        ..MessageChange::default()
    };
    emulator
        .update_message(ADA, read.as_str(), &mark_read)
        .unwrap();
    let to_archive = MessageChange {
        folder: Some("archive".into()),
        ..MessageChange::default()
    };
    emulator
        .update_message(ADA, moved.as_str(), &to_archive)
        .unwrap();
    emulator.delete_message(ADA, deleted.as_str()).unwrap();

    let (pages, _) = round(&api, &token, &inbox, Some(checkpoint)).await;
    let mut changed: Vec<ProviderId> = pages.iter().flat_map(|p| p.changed.clone()).collect();
    let mut removed: Vec<ProviderId> = pages.iter().flat_map(|p| p.removed.clone()).collect();
    changed.sort_by_key(|id| id.as_str().to_owned());
    removed.sort_by_key(|id| id.as_str().to_owned());
    let mut expected_changed = vec![read, id(&arrived.id)];
    expected_changed.sort_by_key(|id| id.as_str().to_owned());
    let mut expected_removed = vec![moved.clone(), deleted];
    expected_removed.sort_by_key(|id| id.as_str().to_owned());
    assert_eq!(changed, expected_changed);
    assert_eq!(removed, expected_removed);

    // The moved message keeps its immutable id and shows up in Archive.
    let (pages, _) = round(&api, &token, &id("archive"), None).await;
    assert_eq!(pages[0].changed, vec![moved]);
}

#[tokio::test]
async fn mail_deleted_for_good_leaves_every_listed_folder_but_still_reads_by_id() {
    let (emulator, api) = start(&seed_with_inbox(1)).await;
    let token = token(&emulator, ADA);
    let deleted_items = id("deleteditems");
    let message = message_id(&emulator, ADA, "Message 000");
    let to = |folder: &str| MessageChange {
        folder: Some(folder.into()),
        ..MessageChange::default()
    };
    emulator
        .update_message(ADA, message.as_str(), &to("deleteditems"))
        .unwrap();
    let (_, checkpoint) = round(&api, &token, &deleted_items, None).await;

    emulator
        .update_message(ADA, message.as_str(), &to("recoverableitemsdeletions"))
        .unwrap();

    let (pages, _) = round(&api, &token, &deleted_items, Some(checkpoint)).await;
    let removed: Vec<ProviderId> = pages.iter().flat_map(|p| p.removed.clone()).collect();
    assert_eq!(removed, vec![message.clone()]);
    let folders = folders(&api, &token).await;
    assert!(
        folders
            .iter()
            .all(|folder| !folder.name.contains("Recoverable") && folder.name != "Deletions"),
        "no folder listing shows Recoverable Items"
    );
    let read = api
        .message(&token, Uuid::now_v7(), &message, &folders)
        .await
        .unwrap()
        .expect("Graph still reads it by id");
    let folder = read.folder_id.expect("it names its folder");
    assert!(folders.iter().all(|listed| listed.id != folder));
    assert!(!read.state.in_inbox && !read.state.in_trash);
    let recoverable = api.recoverable_folders(&token).await.unwrap();
    assert_eq!(recoverable.len(), 3, "Deletions, Versions and Purges");
    assert!(recoverable.contains(&folder));
    let mailbox_wide: serde_json::Value = reqwest::Client::new()
        .get(format!("{}/me/messages", emulator.graph_url()))
        .bearer_auth(emulator.access_token(ADA).unwrap())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        mailbox_wide["value"]
            .as_array()
            .unwrap()
            .iter()
            .all(|listed| listed["id"] != message.as_str()),
        "/me/messages looks only under the root folder"
    );
}

#[tokio::test]
async fn a_message_read_in_outlook_is_listed_but_keeps_its_change_key() {
    let (emulator, api) = start(&seed_with_inbox(1)).await;
    let token = token(&emulator, ADA);
    let folders = folders(&api, &token).await;
    let inbox = id("inbox");
    let message = message_id(&emulator, ADA, "Message 000");
    let read = || async {
        api.message(&token, Uuid::now_v7(), &message, &folders)
            .await
            .unwrap()
            .unwrap()
    };
    let (_, checkpoint) = round(&api, &token, &inbox, None).await;
    let unread = read().await;

    let mark_read = MessageChange {
        read: Some(true),
        ..MessageChange::default()
    };
    emulator
        .update_message(ADA, message.as_str(), &mark_read)
        .unwrap();

    let (pages, checkpoint) = round(&api, &token, &inbox, Some(checkpoint)).await;
    assert_eq!(pages[0].changed, vec![message.clone()]);
    let marked = read().await;
    assert!(marked.state.is_read);
    assert_eq!(marked.version, unread.version);

    let flag = MessageChange {
        flagged: Some(true),
        ..MessageChange::default()
    };
    emulator
        .update_message(ADA, message.as_str(), &flag)
        .unwrap();
    round(&api, &token, &inbox, Some(checkpoint)).await;
    assert_ne!(read().await.version, unread.version);
}

#[tokio::test]
async fn an_expired_delta_token_is_an_outdated_cursor() {
    let (emulator, api) = start(&seed_with_inbox(2)).await;
    let token = token(&emulator, ADA);
    let inbox = id("inbox");
    let (_, checkpoint) = round(&api, &token, &inbox, None).await;

    emulator.expire_delta_tokens(ADA).unwrap();

    let error = api
        .folder_changes(&token, &inbox, Some(&checkpoint), RoundStart::Unordered)
        .await
        .unwrap_err();
    assert!(matches!(error, EmailApiError::OutdatedCursor));
    // A fresh round works again.
    let (pages, _) = round(&api, &token, &inbox, None).await;
    assert_eq!(pages[0].changed.len(), 2);
}

#[tokio::test]
async fn a_delta_token_outlives_its_lifetime_only_until_the_clock_passes_it() {
    let seed = format!(
        "mailboxes:\n  - email: {ADA}\n    delta_token_lifetime_days: 7\n    messages:\n      - subject: One\n"
    );
    let (emulator, api) = start(&seed).await;
    let token = token(&emulator, ADA);
    let inbox = id("inbox");
    let (_, checkpoint) = round(&api, &token, &inbox, None).await;

    emulator.advance_clock(std::time::Duration::from_secs(8 * 86_400));

    let token = super::token(&emulator, ADA);
    let error = api
        .folder_changes(&token, &inbox, Some(&checkpoint), RoundStart::Unordered)
        .await
        .unwrap_err();
    assert!(matches!(error, EmailApiError::OutdatedCursor));
}

#[tokio::test]
async fn folders_carry_their_roles_and_nested_children() {
    let seed = format!(
        "mailboxes:\n  - email: {ADA}\n    folders:\n      - name: Projects\n      - name: Apollo\n        parent: Projects\n"
    );
    let (emulator, api) = start(&seed).await;
    let token = token(&emulator, ADA);

    let folders = folders(&api, &token).await;

    let role = |name: &str| folders.iter().find(|f| f.name == name).unwrap().role;
    assert_eq!(role("Inbox"), FolderRole::Inbox);
    assert_eq!(role("Sent Items"), FolderRole::Sent);
    assert_eq!(role("Drafts"), FolderRole::Drafts);
    assert_eq!(role("Deleted Items"), FolderRole::Trash);
    assert_eq!(role("Junk Email"), FolderRole::Junk);
    assert_eq!(role("Archive"), FolderRole::Archive);
    assert_eq!(role("Projects"), FolderRole::Other);
    let projects = folders.iter().find(|f| f.name == "Projects").unwrap();
    let apollo = folders.iter().find(|f| f.name == "Apollo").unwrap();
    assert!(projects.has_children);
    assert_eq!(apollo.parent_id.as_ref(), Some(&projects.id));
}

#[tokio::test]
async fn a_message_reads_back_with_body_people_state_attachments_and_invitation() {
    let seed = format!(
        r#"
mailboxes:
  - email: {ADA}
    name: Ada Example
    messages:
      - from: Grace Example <grace@example.com>
        cc: Alan <alan@example.com>
        subject: Quarterly numbers
        html: "<p>The <b>Q3</b> numbers are ready.</p>"
        message_id: q3-1@example.com
        flagged: true
        categories: [Finance]
        other: true
        date: "2026-11-03T09:00:00Z"
        attachments:
          - filename: q3.csv
            mime_type: text/csv
            text: "a,b\n1,2\n"
      - from: Grace Example <grace@example.com>
        subject: Planning
        text: Let us plan.
        calendar: "BEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nUID:plan-1\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
"#
    );
    let (emulator, api) = start(&seed).await;
    let token = token(&emulator, ADA);
    let folders = folders(&api, &token).await;
    let link_id = Uuid::now_v7();

    let numbers = message_id(&emulator, ADA, "Quarterly numbers");
    let read = api
        .message(&token, link_id, &numbers, &folders)
        .await
        .unwrap()
        .unwrap();
    let message = &read.content.message;
    assert_eq!(message.subject.as_deref(), Some("Quarterly numbers"));
    assert_eq!(message.global_id.as_deref(), Some("<q3-1@example.com>"));
    assert_eq!(message.from.as_ref().unwrap().email, "grace@example.com");
    assert_eq!(
        message.from.as_ref().unwrap().name.as_deref(),
        Some("Grace Example")
    );
    assert_eq!(message.to[0].email, ADA);
    assert_eq!(message.cc[0].email, "alan@example.com");
    assert!(
        message
            .body_html_sanitized
            .as_ref()
            .unwrap()
            .contains("<b>Q3</b>")
    );
    assert!(!message.is_read && message.is_starred && !message.is_sent && !message.is_draft);
    assert_eq!(
        message.sent_at.unwrap().to_rfc3339(),
        "2026-11-03T09:00:00+00:00"
    );
    assert!(read.state.in_inbox);
    assert_eq!(read.tags, vec!["Finance".to_string()]);
    assert!(read.version.is_some());
    assert_eq!(message.attachments.len(), 1);
    assert_eq!(message.attachments[0].filename.as_deref(), Some("q3.csv"));
    assert!(read.content.calendar_parts.is_empty());

    let attachment = id(message.attachments[0].provider_id.as_ref().unwrap());
    let bytes = api.attachment(&token, &numbers, &attachment).await.unwrap();
    assert_eq!(bytes, b"a,b\n1,2\n");

    let planning = message_id(&emulator, ADA, "Planning");
    let invitation = api
        .message(&token, link_id, &planning, &folders)
        .await
        .unwrap()
        .unwrap();
    assert!(!invitation.calendar_parts_unavailable);
    assert_eq!(invitation.content.calendar_parts.len(), 1);
    let part = invitation.content.calendar_parts[0]
        .inline_data
        .as_ref()
        .unwrap();
    assert!(String::from_utf8_lossy(part).contains("UID:plan-1"));

    let source = api.mime(&token, &numbers).await.unwrap();
    let source = String::from_utf8_lossy(&source);
    assert!(source.contains("Subject: Quarterly numbers"));
    assert!(source.contains("q3.csv"));

    let missing = api
        .message(&token, link_id, &id("AAMkADmissing"), &folders)
        .await
        .unwrap();
    assert!(missing.is_none());
}

#[tokio::test]
async fn recent_inbox_and_sent_messages_are_newest_first_and_limited() {
    let seed = format!(
        r#"
mailboxes:
  - email: {ADA}
    messages:
      - {{ subject: Oldest, date: "2026-11-01T09:00:00Z" }}
      - {{ subject: Newest, date: "2026-11-03T09:00:00Z" }}
      - {{ subject: Middle, date: "2026-11-02T09:00:00Z" }}
      - {{ subject: Sent before the window, folder: sentitems, date: "2026-10-31T09:00:00Z" }}
      - {{ subject: Sent yesterday, folder: sentitems, date: "2026-11-02T10:00:00Z" }}
      - {{ subject: Sent today, folder: sentitems, date: "2026-11-03T11:00:00Z" }}
"#
    );
    let (emulator, api) = start(&seed).await;
    let token = token(&emulator, ADA);
    let folders = folders(&api, &token).await;

    let recent = api
        .recent_inbox_messages(
            &token,
            Uuid::now_v7(),
            RecentMailFolder::Inbox,
            2,
            None,
            &folders,
        )
        .await
        .unwrap();

    let subjects: Vec<_> = recent
        .iter()
        .map(|m| m.content.message.subject.clone().unwrap())
        .collect();
    assert_eq!(subjects, vec!["Newest".to_string(), "Middle".to_string()]);

    // From a start time: only what arrived since, still newest first.
    let since = "2026-11-02T09:00:00Z".parse().unwrap();
    let recent = api
        .recent_inbox_messages(
            &token,
            Uuid::now_v7(),
            RecentMailFolder::Inbox,
            10,
            Some(since),
            &folders,
        )
        .await
        .unwrap();

    let subjects: Vec<_> = recent
        .iter()
        .map(|m| m.content.message.subject.clone().unwrap())
        .collect();
    assert_eq!(subjects, vec!["Newest".to_string(), "Middle".to_string()]);

    let sent = api
        .recent_inbox_messages(
            &token,
            Uuid::now_v7(),
            RecentMailFolder::Sent,
            10,
            Some(since),
            &folders,
        )
        .await
        .unwrap();

    let subjects: Vec<_> = sent
        .iter()
        .map(|m| m.content.message.subject.as_deref().unwrap())
        .collect();
    assert_eq!(subjects, ["Sent today", "Sent yesterday"]);
    assert!(sent.iter().all(|message| message.content.message.is_sent));
}

#[tokio::test]
async fn mail_recovered_from_recoverable_items_reads_in_its_folder_again() {
    let (emulator, api) = start(&seed_with_inbox(1)).await;
    let token = token(&emulator, ADA);
    let message = message_id(&emulator, ADA, "Message 000");
    let to = |folder: &str| MessageChange {
        folder: Some(folder.into()),
        ..MessageChange::default()
    };
    emulator
        .update_message(ADA, message.as_str(), &to("recoverableitemsdeletions"))
        .unwrap();

    emulator
        .update_message(ADA, message.as_str(), &to("inbox"))
        .unwrap();

    let folders = folders(&api, &token).await;
    let read = api
        .message(&token, Uuid::now_v7(), &message, &folders)
        .await
        .unwrap()
        .expect("it is back");
    let inbox = folders
        .iter()
        .find(|folder| folder.role == FolderRole::Inbox)
        .unwrap();
    assert_eq!(read.folder_id.as_ref(), Some(&inbox.id));
    assert!(read.state.in_inbox);
}
