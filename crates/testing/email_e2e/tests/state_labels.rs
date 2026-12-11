//! Labels, stars and sender rules, and how they travel to the provider.

use email_e2e::gmail_emulator::{Fault, FaultError, Route, SeedLabel, SeedMailbox};
use email_e2e::{DEFAULT_TIMEOUT, Inbox, Mail, Provider, Report, Stack, User, eventually};
use rootcause::prelude::bail;
use serde_json::{Value, json};

/// The thread's id from its preview.
fn id_of(preview: &Value) -> String {
    preview["id"].as_str().unwrap_or_default().to_owned()
}

/// The provider label ids on the thread's first message, as Macro has them.
fn first_message_labels(thread: &Value) -> Vec<String> {
    thread["messages"][0]["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|label| label["provider_label_id"].as_str().map(str::to_owned))
        .collect()
}

/// Delivers one more mail and waits for it, so that every provider change
/// made before it has been synced.
async fn sync_barrier(inbox: &Inbox, subject: &str) -> Result<(), Report> {
    inbox.deliver(&Mail::new("Barrier <barrier@example.com>", subject, "."))?;
    inbox.wait_for_preview("all", subject).await?;
    Ok(())
}

/// An archive Macro has not yet delivered to Gmail survives a sync that
/// brings in another label change made at Gmail in the meantime.
///
/// When it fails: a thread the user marked done jumps back into the inbox
/// when anything else about it changes at Gmail while the write is pending.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_sync_keeps_an_archive_that_is_still_pending() -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    stack.gmail().add_mailbox(&SeedMailbox {
        email: ada.email().to_owned(),
        labels: vec![SeedLabel {
            id: Some("Label_1".to_owned()),
            name: "Clients".to_owned(),
        }],
        ..Default::default()
    })?;
    let inbox = ada.link_gmail().await?;
    let delivered = inbox.deliver(&Mail::new(
        "Grace <grace@example.com>",
        "Pending archive",
        "Done soon.",
    ))?;
    let thread_id = id_of(&inbox.wait_for_preview("inbox", "Pending archive").await?);

    // Gmail refuses label writes for now, so the archive stays pending.
    let fault = stack.gmail().inject_fault(Fault {
        mailbox: Some(inbox.email().to_owned()),
        route: Some(Route::MessagesModify),
        error: Some(FaultError::Unavailable),
        ..Default::default()
    });
    inbox
        .patch(
            &format!("/email/threads/{thread_id}/archived"),
            Some(&json!({ "value": true })),
        )
        .await?
        .ok()?;

    // Meanwhile the user's other mail client files the message under a label.
    stack
        .gmail()
        .modify_labels(inbox.email(), &delivered.id, &["Label_1".to_owned()], &[])?;
    let thread = inbox
        .wait_for_thread(&thread_id, "the label added at Gmail", |thread| {
            first_message_labels(thread)
                .iter()
                .any(|label| label == "Label_1")
        })
        .await?;
    assert_eq!(
        thread["inbox_visible"], false,
        "the pending archive survives the sync"
    );
    assert!(
        !first_message_labels(&thread)
            .iter()
            .any(|label| label == "INBOX"),
        "the message keeps its pending removal from the inbox"
    );
    assert!(
        !inbox
            .previews("inbox")
            .await?
            .iter()
            .any(|preview| preview["id"] == thread_id.as_str())
    );

    // Once Gmail accepts writes again the archive arrives.
    stack.gmail().remove_fault(fault);
    inbox
        .wait_for_provider_message("the message to leave Gmail's inbox", |message| {
            message.id == delivered.id && !message.in_inbox
        })
        .await?;
    let at_gmail = inbox.provider_message(&delivered.id)?;
    assert!(at_gmail.is_some_and(|message| message.labels.iter().any(|label| label == "Label_1")));

    stack.finish().await
}

/// A star removed at Gmail is removed in Macro.
///
/// When it fails: a thread unstarred in another mail client stays starred,
/// and stays in the Starred list, in Macro.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "known bug: labels-starred-removed-flag-kept"]
async fn gmail_a_star_removed_at_gmail_is_removed_in_macro() -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_gmail().await?;
    let delivered = inbox.deliver(&Mail::new(
        "Grace <grace@example.com>",
        "Starred once",
        "Keep this.",
    ))?;
    let thread_id = id_of(&inbox.wait_for_preview("inbox", "Starred once").await?);

    inbox
        .patch(
            &format!("/email/threads/{thread_id}/state"),
            Some(&json!({ "field": "starred", "value": true })),
        )
        .await?
        .ok()?;
    inbox
        .wait_for_provider_message("the star to reach Gmail", |message| {
            message.id == delivered.id && message.starred
        })
        .await?;
    inbox.wait_for_preview("starred", "Starred once").await?;

    stack
        .gmail()
        .modify_labels(inbox.email(), &delivered.id, &[], &["STARRED".to_owned()])?;
    inbox
        .wait_for_thread(&thread_id, "the star's removal to be synced", |thread| {
            !first_message_labels(thread)
                .iter()
                .any(|label| label == "STARRED")
        })
        .await?;
    sync_barrier(&inbox, "After the unstar").await?;

    let thread = inbox.thread(&thread_id).await?;
    assert_eq!(thread["messages"][0]["is_starred"], false);
    assert!(
        !inbox
            .previews("starred")
            .await?
            .iter()
            .any(|preview| preview["id"] == thread_id.as_str()),
        "the thread has left the Starred list"
    );

    stack.finish().await
}

/// A star set in Macro reaches the provider (Gmail's star, Outlook's flag)
/// and the Starred list; unstarring in Macro removes it from both.
///
/// When it fails: a star set in Macro is missing in Gmail or Outlook, or a
/// thread unstarred in Macro stays starred there.
async fn a_star_set_in_macro_reaches_the_provider(provider: Provider) -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link(provider, ada.email()).await?;
    let second = inbox.deliver(&Mail::new(
        "Alan <alan@example.com>",
        "Star in Macro",
        "Two.",
    ))?;
    let second_id = id_of(&inbox.wait_for_preview("inbox", "Star in Macro").await?);

    let set_star = async |value: bool| -> Result<(), Report> {
        inbox
            .patch(
                &format!("/email/threads/{second_id}/state"),
                Some(&json!({ "field": "starred", "value": value })),
            )
            .await?
            .ok()?;
        Ok(())
    };
    set_star(true).await?;
    inbox
        .wait_for_provider_message("the star to reach the provider", |message| {
            message.id == second.id && message.starred
        })
        .await?;
    inbox.wait_for_preview("starred", "Star in Macro").await?;
    if provider == Provider::Gmail {
        // What the open thread asks while a change is on its way: the star
        // went through, so nothing is reported as failed.
        let operations = inbox
            .get(&format!("/email/threads/{second_id}/operations"))
            .await?
            .ok()?;
        assert!(
            !operations.to_string().contains("\"failed\""),
            "{operations}"
        );
        assert!(operations.is_array(), "{operations}");
    }
    set_star(false).await?;
    inbox
        .wait_for_provider_message("the star to leave the provider", |message| {
            message.id == second.id && !message.starred
        })
        .await?;
    email_e2e::eventually(
        "the thread to leave the Starred list",
        email_e2e::DEFAULT_TIMEOUT,
        async || {
            let starred = inbox.previews("starred").await?;
            Ok(starred.is_empty().then_some(()))
        },
    )
    .await?;

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_star_set_in_macro_reaches_gmail() -> Result<(), Report> {
    a_star_set_in_macro_reaches_the_provider(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_a_star_set_in_macro_reaches_outlook() -> Result<(), Report> {
    a_star_set_in_macro_reaches_the_provider(Provider::Outlook).await
}

/// Creates a label in the inbox and returns its id.
async fn create_label(inbox: &Inbox, name: &str) -> Result<String, Report> {
    inbox
        .post("/email/labels", Some(&json!({ "label_name": name })))
        .await?
        .ok()?;
    let labels = inbox.get("/email/labels").await?.ok()?;
    let id = labels["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|label| {
            label["name"] == name && label["linkId"] == inbox.link_id().to_string().as_str()
        })
        .and_then(|label| label["id"].as_str())
        .unwrap_or_default()
        .to_owned();
    Ok(id)
}

/// Filing a thread under a label the user made puts the label on the
/// message at Gmail and the thread in that label's list.
///
/// When it fails: "move to" does nothing, files under the wrong label, or
/// the label's list stays empty.
async fn filing_under_a_label(name: &str) -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_gmail().await?;
    let delivered = inbox.deliver(&Mail::new(
        "Grace <grace@example.com>",
        "To be filed",
        "File me.",
    ))?;
    inbox.deliver(&Mail::new(
        "Alan <alan@example.com>",
        "Left alone",
        "Not me.",
    ))?;
    let thread_id = id_of(&inbox.wait_for_preview("inbox", "To be filed").await?);
    inbox.wait_for_preview("inbox", "Left alone").await?;

    let label_id = create_label(&inbox, name).await?;
    assert!(!label_id.is_empty(), "the new label is listed");
    let filed = inbox
        .patch(
            &format!("/email/threads/{thread_id}/labels"),
            Some(&json!({ "label_id": label_id, "value": true })),
        )
        .await?
        .ok()?;
    assert_eq!(filed["failed_ids"], json!([]));

    let labels = inbox.get("/email/labels").await?.ok()?;
    let provider_label = labels["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|label| label["id"] == label_id.as_str())
        .and_then(|label| label["providerLabelId"].as_str())
        .unwrap_or_default()
        .to_owned();
    assert!(!provider_label.is_empty(), "Gmail has the label");
    inbox
        .wait_for_provider_message("the label to reach Gmail", |message| {
            message.id == delivered.id && message.labels.contains(&provider_label)
        })
        .await?;

    let view = format!("user:{}", urlencoding::encode(name));
    let listed = inbox.wait_for_preview(&view, "To be filed").await?;
    assert_eq!(listed["id"], thread_id.as_str());
    assert_eq!(
        inbox.previews(&view).await?.len(),
        1,
        "only the filed thread"
    );

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_filing_under_a_label() -> Result<(), Report> {
    filing_under_a_label("clients").await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "known bug: labels-move-to-folder-wrong"]
async fn gmail_filing_under_a_label_with_capitals() -> Result<(), Report> {
    filing_under_a_label("Clients").await
}

/// A label belongs to one inbox: it cannot be put on another inbox's
/// thread, and each inbox lists only its own.
///
/// When it fails: with two inboxes, filing uses the first inbox's label on
/// the second inbox's mail, which Gmail refuses or misfiles.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_label_is_not_applied_across_inboxes() -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let first = ada.link_gmail().await?;
    let second = ada.link(Provider::Gmail, "ada.work@example.com").await?;
    let delivered = first.deliver(&Mail::new(
        "Grace <grace@example.com>",
        "In the first",
        "A.",
    ))?;
    second.deliver(&Mail::new("Alan <alan@example.com>", "In the second", "B."))?;
    let thread = first.wait_for_preview("inbox", "In the first").await?;
    let thread_id = id_of(&thread);
    let message_id = first.thread(&thread_id).await?["messages"][0]["db_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();

    let first_label = create_label(&first, "projects").await?;
    let second_label = create_label(&second, "projects").await?;
    assert_ne!(first_label, second_label, "each inbox has its own label");

    let across = second
        .patch(
            &format!("/email/threads/{thread_id}/labels"),
            Some(&json!({ "label_id": second_label, "value": true })),
        )
        .await?;
    assert_eq!(across.status, 404, "{}", across.text);
    let across = first
        .patch(
            &format!("/email/threads/{thread_id}/labels"),
            Some(&json!({ "label_id": second_label, "value": true })),
        )
        .await?;
    assert_eq!(across.status, 404, "{}", across.text);
    let across = first
        .patch(
            "/email/messages/labels",
            Some(&json!({ "message_ids": [message_id], "label_id": second_label, "value": true })),
        )
        .await?;
    assert_eq!(across.status, 400, "{}", across.text);

    // The inbox's own label works, and lands in that inbox at Gmail only.
    first
        .patch(
            &format!("/email/threads/{thread_id}/labels"),
            Some(&json!({ "label_id": first_label, "value": true })),
        )
        .await?
        .ok()?;
    first
        .wait_for_provider_message("the label to reach the first mailbox", |message| {
            message.id == delivered.id
                && message
                    .labels
                    .iter()
                    .any(|label| label.starts_with("Label_"))
        })
        .await?;
    // So does a second label of that inbox put on the one message, the way
    // an agent files a single message.
    let other_label = create_label(&first, "clients").await?;
    let filed = first
        .patch(
            "/email/messages/labels",
            Some(&json!({ "message_ids": [message_id], "label_id": other_label, "value": true })),
        )
        .await?
        .ok()?;
    assert_eq!(filed["successful_ids"], json!([message_id]), "{filed}");
    assert_eq!(filed["failed_ids"], json!([]), "{filed}");
    first
        .wait_for_provider_message("both labels on the message at Gmail", |message| {
            message.id == delivered.id
                && message
                    .labels
                    .iter()
                    .filter(|label| label.starts_with("Label_"))
                    .count()
                    == 2
        })
        .await?;
    let others = second.provider_messages()?;
    assert!(!others.is_empty(), "the second mailbox has mail");
    assert!(
        others.iter().all(|message| !message
            .labels
            .iter()
            .any(|label| label.starts_with("Label_"))),
        "no label reached the second mailbox: {others:?}"
    );

    stack.finish().await
}

/// A star set at Gmail on mail Macro already has shows in Macro.
///
/// When it fails: a thread starred in another mail client is not starred,
/// and not in the Starred list, in Macro.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "known bug: labels-starred-removed-flag-kept"]
async fn gmail_a_star_set_at_gmail_shows_in_macro() -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_gmail().await?;
    let delivered = inbox.deliver(&Mail::new(
        "Grace <grace@example.com>",
        "Star at Gmail",
        "One.",
    ))?;
    let thread_id = id_of(&inbox.wait_for_preview("inbox", "Star at Gmail").await?);

    stack
        .gmail()
        .modify_labels(inbox.email(), &delivered.id, &["STARRED".to_owned()], &[])?;
    inbox
        .wait_for_thread(&thread_id, "the star to be synced", |thread| {
            first_message_labels(thread)
                .iter()
                .any(|label| label == "STARRED")
        })
        .await?;
    sync_barrier(&inbox, "After the star").await?;

    let thread = inbox.thread(&thread_id).await?;
    assert_eq!(thread["messages"][0]["is_starred"], true);
    assert!(
        inbox
            .previews("starred")
            .await?
            .iter()
            .any(|preview| preview["id"] == thread_id.as_str()),
        "the thread is in the Starred list"
    );

    stack.finish().await
}

/// The inbox's label and sender changes Macro has accepted and the
/// provider has not yet confirmed, as the settings screen asks for them.
async fn waiting_settings_changes(inbox: &Inbox) -> Result<Vec<Value>, Report> {
    let operations = inbox.get("/email/settings/operations").await?.ok()?;
    Ok(operations.as_array().cloned().unwrap_or_default())
}

/// A label deletion the provider refuses is reported on the inbox as
/// needing attention while the label is still at the provider, and leaves
/// the report once the provider has deleted the label.
///
/// When it fails: a deletion stuck behind the provider is not reported, so
/// the label looks deleted while the mailbox still has it, or a deletion
/// that went through stays reported as waiting.
async fn a_refused_label_deletion_is_reported_until_it_goes_through(
    provider: Provider,
) -> Result<(), Report> {
    use email_e2e::{DEFAULT_TIMEOUT, eventually, outlook_emulator};

    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link(provider, ada.email()).await?;
    let label_id = create_label(&inbox, "Clients").await?;
    // Outlook gets the category after Macro has answered: only then is
    // nothing waiting.
    eventually(
        "the label to exist at the provider with nothing waiting",
        DEFAULT_TIMEOUT,
        async || {
            let at_provider = stack.provider_labels(&inbox).await?;
            let waiting = waiting_settings_changes(&inbox).await?;
            Ok(
                (at_provider.iter().any(|name| name == "Clients") && waiting.is_empty())
                    .then_some(()),
            )
        },
    )
    .await?;

    let mailbox = Some(inbox.email().to_owned());
    let fault = match provider {
        Provider::Gmail => stack.gmail().inject_fault(Fault {
            mailbox,
            route: Some(Route::LabelsDelete),
            error: Some(FaultError::RateLimit),
            retry_after_seconds: Some(1),
            ..Default::default()
        }),
        Provider::Outlook => stack.outlook().inject_fault(outlook_emulator::Fault {
            mailbox,
            route: Some(outlook_emulator::Route::CategoriesDelete),
            error: Some(outlook_emulator::FaultError::RateLimit),
            retry_after_seconds: Some(1),
            ..Default::default()
        }),
    };
    inbox
        .delete(&format!("/email/labels/{label_id}"), None)
        .await?
        .ok()?;

    let reported = eventually(
        "the refused deletion to be reported as needing attention",
        DEFAULT_TIMEOUT,
        async || {
            Ok(waiting_settings_changes(&inbox)
                .await?
                .into_iter()
                .find(|change| change["needs_attention"] == true))
        },
    )
    .await?;
    assert_eq!(reported["kind"], "delete_label", "{reported}");
    let refused = match provider {
        Provider::Gmail => stack
            .gmail()
            .requests()
            .iter()
            .any(|request| request.route == Some(Route::LabelsDelete) && request.status == 429),
        Provider::Outlook => stack.outlook().requests().iter().any(|request| {
            request.route == Some(outlook_emulator::Route::CategoriesDelete)
                && request.status == 429
        }),
    };
    assert!(refused, "the provider was never asked to delete the label");
    let at_provider = stack.provider_labels(&inbox).await?;
    assert!(
        at_provider.iter().any(|name| name == "Clients"),
        "the refused deletion removed the label: {at_provider:?}"
    );

    match provider {
        Provider::Gmail => stack.gmail().remove_fault(fault),
        Provider::Outlook => stack.outlook().remove_fault(fault),
    };
    eventually(
        "the label to be gone at the provider",
        DEFAULT_TIMEOUT,
        async || {
            Ok((!stack
                .provider_labels(&inbox)
                .await?
                .iter()
                .any(|name| name == "Clients"))
            .then_some(()))
        },
    )
    .await?;
    eventually(
        "the deletion to leave the report",
        DEFAULT_TIMEOUT,
        async || {
            Ok(waiting_settings_changes(&inbox)
                .await?
                .is_empty()
                .then_some(()))
        },
    )
    .await?;

    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_refused_label_deletion_is_reported_until_it_goes_through() -> Result<(), Report> {
    a_refused_label_deletion_is_reported_until_it_goes_through(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_a_refused_label_deletion_is_reported_until_it_goes_through() -> Result<(), Report>
{
    a_refused_label_deletion_is_reported_until_it_goes_through(Provider::Outlook).await
}

/// A label put on one message of an Outlook inbox, the way an agent files a
/// single message, shows as a category on that message at Outlook and on
/// the message in Macro.
///
/// When it fails: labelling one message of an Outlook inbox is answered as
/// done and never reaches Outlook, so the category is missing there and in
/// every other mail client.
#[tokio::test(flavor = "multi_thread")]
async fn outlook_a_label_on_one_message_reaches_outlook() -> Result<(), Report> {
    use email_e2e::{DEFAULT_TIMEOUT, eventually};

    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_outlook().await?;
    let delivered = inbox.deliver(&Mail::new(
        "Grace <grace@example.com>",
        "One message to file",
        "File me.",
    ))?;
    let thread_id = id_of(
        &inbox
            .wait_for_preview("inbox", "One message to file")
            .await?,
    );
    let message_id = inbox.thread(&thread_id).await?["messages"][0]["db_id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();

    let label_id = create_label(&inbox, "Clients").await?;
    assert!(!label_id.is_empty(), "the new label is listed");
    // Outlook gets the category after Macro has answered.
    eventually(
        "the category to exist at Outlook with nothing waiting",
        DEFAULT_TIMEOUT,
        async || {
            let at_provider = stack.provider_labels(&inbox).await?;
            let waiting = waiting_settings_changes(&inbox).await?;
            Ok(
                (at_provider.iter().any(|name| name == "Clients") && waiting.is_empty())
                    .then_some(()),
            )
        },
    )
    .await?;
    let labels = inbox.get("/email/labels").await?.ok()?;
    let provider_label = labels["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|label| label["id"] == label_id.as_str())
        .and_then(|label| label["providerLabelId"].as_str())
        .unwrap_or_default()
        .to_owned();
    assert!(!provider_label.is_empty(), "Macro knows the category");

    let filed = inbox
        .patch(
            "/email/messages/labels",
            Some(&json!({ "message_ids": [message_id], "label_id": label_id, "value": true })),
        )
        .await?
        .ok()?;
    assert_eq!(filed["successful_ids"], json!([message_id]), "{filed}");
    assert_eq!(filed["failed_ids"], json!([]), "{filed}");

    // The folder's name comes first; the categories follow it.
    inbox
        .wait_for_provider_message("the category on the message at Outlook", |message| {
            message.id == delivered.id
                && message
                    .labels
                    .iter()
                    .skip(1)
                    .any(|category| category == "Clients")
        })
        .await?;
    sync_barrier(&inbox, "After the category").await?;
    let thread = inbox.thread(&thread_id).await?;
    assert!(
        first_message_labels(&thread).contains(&provider_label),
        "the message carries the label in Macro: {thread}"
    );

    stack.finish().await
}

/// Gmail pushes sync on the labels Macro has stored, and read Gmail's
/// labels only for one Macro lacks: pushes of plain mail read none, and a
/// label made in Gmail and put on a message is read once and shows on it.
///
/// When this fails: every push reads the whole label list again, which
/// spends the mailbox's Gmail quota and holds back the owner's own changes,
/// or a label made in Gmail never shows on the mail it is on.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_pushes_read_the_labels_only_for_a_label_macro_lacks() -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_gmail().await?;
    let gmail = stack.gmail();
    let label_reads = || {
        gmail
            .requests()
            .iter()
            .filter(|request| {
                request.route == Some(Route::LabelsList)
                    && request.mailbox.as_deref() == Some(inbox.email())
            })
            .count()
    };

    // The first push may refresh the labels; the next ones in its window
    // read none.
    sync_barrier(&inbox, "First push").await?;
    let reads = label_reads();
    for subject in ["Second push", "Third push"] {
        sync_barrier(&inbox, subject).await?;
    }
    assert_eq!(label_reads(), reads, "pushes of plain mail read the labels");

    // Gmail's notification of the new label is lost, as when it lands with
    // mail in one history read: the label is read once a message gains it.
    gmail.lose_notifications(inbox.email(), true)?;
    let label = stack.make_provider_label(&inbox, "Receipts").await?;
    gmail.lose_notifications(inbox.email(), false)?;
    let delivered = inbox.deliver(&Mail::new(
        "Grace <grace@example.com>",
        "Filed later",
        "Receipt attached.",
    ))?;
    let thread_id = id_of(&inbox.wait_for_preview("inbox", "Filed later").await?);
    assert_eq!(label_reads(), reads, "a push of plain mail read the labels");

    // The owner files the message under the new label in Gmail.
    gmail.modify_labels(
        inbox.email(),
        &delivered.id,
        std::slice::from_ref(&label),
        &[],
    )?;
    let thread = inbox
        .wait_for_thread(&thread_id, "the label made in Gmail", |thread| {
            thread["messages"][0]["labels"]
                .as_array()
                .is_some_and(|labels| {
                    labels.iter().any(|carried| {
                        carried["provider_label_id"] == label.as_str()
                            && carried["name"] == "Receipts"
                    })
                })
        })
        .await?;
    assert!(first_message_labels(&thread).contains(&label));
    assert_eq!(label_reads(), reads + 1, "the new label is read once");
    stack.finish().await
}

/// The gateway paths of every message telling an open app that the inbox's
/// labels changed: one per person told.
fn catalog_push_paths(stack: &Stack, inbox: &Inbox) -> Vec<String> {
    let link_id = inbox.link_id().to_string();
    stack
        .service_requests()
        .into_iter()
        .filter(|request| request.service == "connection-gateway")
        .filter(|request| {
            request.body.as_ref().is_some_and(|body| {
                body["message_type"] == "refresh_email"
                    && body["message"]["event"] == "label_catalog_updated"
                    && body["message"]["link_id"] == link_id.as_str()
            })
        })
        .map(|request| request.path)
        .collect()
}

/// How many times the owner's open app was told the inbox's labels changed.
fn catalog_pushes(stack: &Stack, inbox: &Inbox) -> usize {
    catalog_push_paths(stack, inbox).len()
}

/// How many times `user`'s open app was told the inbox's labels changed.
fn catalog_pushes_to(stack: &Stack, inbox: &Inbox, user: &User) -> usize {
    let recipient = format!("/user/{}", urlencoding::encode(user.macro_id()));
    catalog_push_paths(stack, inbox)
        .iter()
        .filter(|path| path.ends_with(&recipient))
        .count()
}

/// Waits until the owner's open app has been told of `count` label changes.
async fn wait_for_catalog_pushes(stack: &Stack, inbox: &Inbox, count: usize) -> Result<(), Report> {
    eventually(
        "the open app to be told the labels changed",
        DEFAULT_TIMEOUT,
        async || Ok((catalog_pushes(stack, inbox) >= count).then_some(())),
    )
    .await
}

/// A label added or renamed in Gmail whose notification is lost tells the
/// owner's open app to read the labels again, once the first push of mail
/// after the window finds it; a push that changes no label tells it nothing.
///
/// When this fails: the sidebar, the Labels dialog and label suggestions keep
/// a label's old name, or miss a new one, until the page is reloaded.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_label_added_or_renamed_in_gmail_reaches_the_open_app() -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_gmail().await?;
    sync_barrier(&inbox, "Before any label").await?;
    let before = catalog_pushes(&stack, &inbox);

    stack.gmail().lose_notifications(inbox.email(), true)?;
    let label = stack.make_provider_label(&inbox, "Clients").await?;
    stack.gmail().lose_notifications(inbox.email(), false)?;
    stack.end_label_catalog_window(&inbox).await?;
    sync_barrier(&inbox, "After the new label").await?;
    wait_for_catalog_pushes(&stack, &inbox, before + 1).await?;

    stack.gmail().lose_notifications(inbox.email(), true)?;
    stack
        .gmail()
        .rename_label(inbox.email(), &label, "Customers")?;
    stack.gmail().lose_notifications(inbox.email(), false)?;
    stack.end_label_catalog_window(&inbox).await?;
    sync_barrier(&inbox, "After the rename").await?;
    wait_for_catalog_pushes(&stack, &inbox, before + 2).await?;

    stack.end_label_catalog_window(&inbox).await?;
    sync_barrier(&inbox, "Nothing renamed").await?;
    assert_eq!(
        catalog_pushes(&stack, &inbox),
        before + 2,
        "a push that changed no label told the app it did"
    );
    stack.finish().await
}

/// A label created, renamed or deleted in Gmail within five minutes of
/// Macro's last read of the labels reaches Macro and the open app with its
/// own notification: Gmail's history records no message for it, so the
/// notification reads the labels inside the window too.
///
/// When this fails: a label just made in Gmail can't be picked in Macro (an
/// Email labeled routine, the sidebar, label suggestions), a renamed one
/// keeps its old name and a deleted one stays listed, for up to five minutes
/// or until new mail arrives.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_label_changed_in_gmail_inside_the_window_reaches_the_open_app()
-> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_gmail().await?;
    let gmail = stack.gmail();
    stack.end_label_catalog_window(&inbox).await?;
    // This read of the labels starts the inbox's five-minute window.
    sync_barrier(&inbox, "Before the changes").await?;
    let pushes = catalog_pushes(&stack, &inbox);

    let notified = gmail_notifications(&stack, &inbox);
    let label = stack.make_provider_label(&inbox, "Clients").await?;
    wait_for_gmail_notification(&stack, &inbox, notified).await?;
    wait_for_catalog_pushes(&stack, &inbox, pushes + 1).await?;
    assert_eq!(stored_label_name(&inbox, &label).await?, "Clients");

    let notified = gmail_notifications(&stack, &inbox);
    gmail.rename_label(inbox.email(), &label, "Customers")?;
    wait_for_gmail_notification(&stack, &inbox, notified).await?;
    wait_for_catalog_pushes(&stack, &inbox, pushes + 2).await?;
    assert_eq!(stored_label_name(&inbox, &label).await?, "Customers");

    let notified = gmail_notifications(&stack, &inbox);
    gmail.delete_label(inbox.email(), &label)?;
    wait_for_gmail_notification(&stack, &inbox, notified).await?;
    wait_for_catalog_pushes(&stack, &inbox, pushes + 3).await?;
    assert_eq!(stored_label_name(&inbox, &label).await?, "");

    sync_barrier(&inbox, "After the changes").await?;
    assert_eq!(
        catalog_pushes(&stack, &inbox),
        pushes + 3,
        "a push of mail told the app the labels changed"
    );
    stack.finish().await
}

/// Waits until each person's open app has been told of as many label
/// changes in the inbox as `expected` says.
async fn wait_for_catalog_pushes_to(
    stack: &Stack,
    inbox: &Inbox,
    expected: &[(&User, usize)],
    change: &str,
) -> Result<(), Report> {
    eventually(
        &format!("every open app to be told of {change}"),
        DEFAULT_TIMEOUT,
        async || {
            Ok(expected
                .iter()
                .all(|(user, count)| catalog_pushes_to(stack, inbox, user) >= *count)
                .then_some(()))
        },
    )
    .await
}

/// A label created, renamed or deleted in Macro tells the open apps of the
/// inbox's owner and of everyone it is delegated to to read the labels again,
/// once per change. Gmail's own notification of the change, which reads the
/// labels, tells nobody again. Creating in Macro the name Gmail gave a stored
/// label, whose notification was lost, is told as well.
///
/// When this fails: the owner's other tabs and the delegate's tabs keep the
/// old label list (a new label missing, a renamed one under its old name, a
/// deleted one still listed) until they reload.
async fn a_label_changed_in_macro_reaches_every_open_app(provider: Provider) -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let bob = stack.user("bob").await?;
    let inbox = ada.link(provider, ada.email()).await?;
    // Ada's inbox is delegated to Bob, as a finished delegation leaves it.
    sqlx::query(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) \
         VALUES ($1, $2, $3)",
    )
    .bind(bob.macro_id())
    .bind(ada.macro_id())
    .bind(inbox.link_id())
    .execute(stack.db())
    .await?;
    if provider == Provider::Outlook {
        run_category_sync(&stack, &inbox).await?;
    }
    let vendors = if provider == Provider::Gmail {
        let notified = gmail_notifications(&stack, &inbox);
        let label = stack.make_provider_label(&inbox, "Vendors").await?;
        wait_for_gmail_notification(&stack, &inbox, notified).await?;
        Some(label)
    } else {
        None
    };
    stack.end_label_catalog_window(&inbox).await?;
    // This read of Gmail's labels starts the inbox's five-minute window.
    sync_barrier(&inbox, "Before the changes").await?;
    let (ada_told, bob_told) = (
        catalog_pushes_to(&stack, &inbox, &ada),
        catalog_pushes_to(&stack, &inbox, &bob),
    );

    let label_id = create_label(&inbox, "Clients").await?;
    let mut changes = 1;
    wait_for_catalog_pushes_to(
        &stack,
        &inbox,
        &[(&ada, ada_told + changes), (&bob, bob_told + changes)],
        "the new label",
    )
    .await?;
    let at_provider = |name: &'static str, present: bool| {
        let (stack, inbox) = (&stack, &inbox);
        async move {
            eventually(
                "the provider to have the change with nothing waiting",
                DEFAULT_TIMEOUT,
                async || {
                    let listed = stack
                        .provider_labels(inbox)
                        .await?
                        .iter()
                        .any(|n| n == name);
                    let waiting = waiting_settings_changes(inbox).await?;
                    Ok((listed == present && waiting.is_empty()).then_some(()))
                },
            )
            .await
        }
    };
    at_provider("Clients", true).await?;

    if provider == Provider::Gmail {
        inbox
            .patch(
                &format!("/email/labels/{label_id}"),
                Some(&json!({ "label_name": "Customers" })),
            )
            .await?
            .ok()?;
        changes += 1;
        wait_for_catalog_pushes_to(
            &stack,
            &inbox,
            &[(&ada, ada_told + changes), (&bob, bob_told + changes)],
            "the rename",
        )
        .await?;
        at_provider("Customers", true).await?;
    }

    if let Some(vendors) = &vendors {
        // Gmail renames a label and its notification is lost, so Macro keeps
        // the old name; creating the new name in Macro finds Gmail's label.
        stack.gmail().lose_notifications(inbox.email(), true)?;
        stack
            .gmail()
            .rename_label(inbox.email(), vendors, "Suppliers")?;
        stack.gmail().lose_notifications(inbox.email(), false)?;
        assert_eq!(stored_label_name(&inbox, vendors).await?, "Vendors");
        create_label(&inbox, "Suppliers").await?;
        changes += 1;
        wait_for_catalog_pushes_to(
            &stack,
            &inbox,
            &[(&ada, ada_told + changes), (&bob, bob_told + changes)],
            "the label created under the name Gmail gave it",
        )
        .await?;
        assert_eq!(stored_label_name(&inbox, vendors).await?, "Suppliers");
    }

    inbox
        .delete(&format!("/email/labels/{label_id}"), None)
        .await?
        .ok()?;
    changes += 1;
    wait_for_catalog_pushes_to(
        &stack,
        &inbox,
        &[(&ada, ada_told + changes), (&bob, bob_told + changes)],
        "the deletion",
    )
    .await?;
    let last_name = if provider == Provider::Gmail {
        "Customers"
    } else {
        "Clients"
    };
    at_provider(last_name, false).await?;

    sync_barrier(&inbox, "After the changes").await?;
    wait_until_label_changes_are_told(&stack, &inbox).await?;
    assert_eq!(
        (
            catalog_pushes_to(&stack, &inbox, &ada),
            catalog_pushes_to(&stack, &inbox, &bob)
        ),
        (ada_told + changes, bob_told + changes),
        "a change was told other than once"
    );
    stack.finish().await
}

#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_label_changed_in_macro_reaches_every_open_app() -> Result<(), Report> {
    a_label_changed_in_macro_reaches_every_open_app(Provider::Gmail).await
}

#[tokio::test(flavor = "multi_thread")]
async fn outlook_a_category_changed_in_macro_reaches_every_open_app() -> Result<(), Report> {
    a_label_changed_in_macro_reaches_every_open_app(Provider::Outlook).await
}

/// The name Macro has stored for the inbox's Gmail label `provider_label`.
async fn stored_label_name(inbox: &Inbox, provider_label: &str) -> Result<String, Report> {
    let labels = inbox.get("/email/labels").await?.ok()?;
    Ok(labels["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|label| {
            label["providerLabelId"] == provider_label
                && label["linkId"] == inbox.link_id().to_string().as_str()
        })
        .and_then(|label| label["name"].as_str())
        .unwrap_or_default()
        .to_owned())
}

/// Waits until Macro has handled Gmail's latest notification for the inbox:
/// a notification has been delivered since `delivered` of them, and Macro's
/// stored history cursor has reached the history id it carries.
async fn wait_for_gmail_notification(
    stack: &Stack,
    inbox: &Inbox,
    delivered: usize,
) -> Result<(), Report> {
    let history_id = eventually("Gmail to notify Macro", DEFAULT_TIMEOUT, async || {
        let deliveries: Vec<_> = stack
            .gmail()
            .push_deliveries()
            .into_iter()
            .filter(|delivery| delivery.mailbox == inbox.email())
            .collect();
        Ok((deliveries.len() > delivered)
            .then(|| deliveries.last().map(|delivery| delivery.history_id))
            .flatten())
    })
    .await?;
    eventually(
        "Macro to handle Gmail's notification",
        DEFAULT_TIMEOUT,
        async || {
            let stored: String = sqlx::query_scalar(
                "SELECT history_id FROM email_gmail_histories WHERE link_id = $1",
            )
            .bind(inbox.link_id())
            .fetch_one(stack.db())
            .await?;
            Ok((stored.parse::<u64>().unwrap_or_default() >= history_id).then_some(()))
        },
    )
    .await
}

/// How many notifications Gmail has delivered for the inbox.
fn gmail_notifications(stack: &Stack, inbox: &Inbox) -> usize {
    stack
        .gmail()
        .push_deliveries()
        .iter()
        .filter(|delivery| delivery.mailbox == inbox.email())
        .count()
}

/// A label renamed in Gmail whose notification is lost (or lands with mail
/// in one history read) waits for someone to look at the labels: a look
/// inside the inbox's five-minute window reads nothing, and the first look
/// after it reads the labels, so the new name reaches Macro and the open app
/// with no new mail; another look within the new window reads Gmail nothing.
///
/// When this fails: a label renamed in Gmail keeps its old name in Macro
/// until new mail arrives in that inbox, or every look reads Gmail's labels
/// again.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_look_after_the_window_finds_a_rename_its_notification_missed() -> Result<(), Report>
{
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_gmail().await?;
    let gmail = stack.gmail();
    let label_reads = || {
        gmail
            .requests()
            .iter()
            .filter(|request| {
                request.route == Some(Route::LabelsList)
                    && request.mailbox.as_deref() == Some(inbox.email())
            })
            .count()
    };
    let notified = gmail_notifications(&stack, &inbox);
    let label = stack.make_provider_label(&inbox, "Clients").await?;
    wait_for_gmail_notification(&stack, &inbox, notified).await?;
    stack.end_label_catalog_window(&inbox).await?;
    // This read of the labels starts the inbox's five-minute window.
    sync_barrier(&inbox, "Before the rename").await?;
    assert_eq!(stored_label_name(&inbox, &label).await?, "Clients");
    let (pushes, reads) = (catalog_pushes(&stack, &inbox), label_reads());

    gmail.lose_notifications(inbox.email(), true)?;
    gmail.rename_label(inbox.email(), &label, "Customers")?;
    gmail.lose_notifications(inbox.email(), false)?;
    let look = ada.post("/email/labels/refresh", None).await?;
    assert_eq!(look.status, 202, "{}", look.text);
    sync_barrier(&inbox, "After a look inside the window").await?;
    assert_eq!(label_reads(), reads, "a read inside the window");
    assert_eq!(stored_label_name(&inbox, &label).await?, "Clients");

    // Five minutes on, with no new mail, a look reads the rename.
    stack.end_label_catalog_window(&inbox).await?;
    let look = ada.post("/email/labels/refresh", None).await?;
    assert_eq!(look.status, 202, "{}", look.text);
    wait_for_catalog_pushes(&stack, &inbox, pushes + 1).await?;
    assert_eq!(stored_label_name(&inbox, &label).await?, "Customers");

    let look = ada.post("/email/labels/refresh", None).await?;
    assert_eq!(look.status, 202, "{}", look.text);
    sync_barrier(&inbox, "After the second look").await?;
    assert_eq!(
        label_reads(),
        reads + 1,
        "the looks read the labels other than once, after the window"
    );
    stack.finish().await
}

/// Makes the inbox's Outlook category sync due, as if its five minutes had
/// passed, and waits until it has read Outlook's categories and the open app
/// has been told of every change it stored.
async fn run_category_sync(stack: &Stack, inbox: &Inbox) -> Result<(), Report> {
    let due = sqlx::query(
        "UPDATE email_mailbox_settings_work SET next_run_at = now() \
         WHERE link_id = $1 AND kind = 'catalog'",
    )
    .bind(inbox.link_id())
    .execute(stack.db())
    .await?;
    if due.rows_affected() != 1 {
        bail!("the inbox has no Outlook category sync");
    }
    eventually(
        "Macro to read Outlook's categories",
        DEFAULT_TIMEOUT,
        async || {
            let ran: bool = sqlx::query_scalar(
                "SELECT lease_id IS NULL AND next_run_at > now() FROM email_mailbox_settings_work \
                 WHERE link_id = $1 AND kind = 'catalog'",
            )
            .bind(inbox.link_id())
            .fetch_one(stack.db())
            .await?;
            Ok(ran.then_some(()))
        },
    )
    .await?;
    wait_until_label_changes_are_told(stack, inbox).await
}

/// Waits until the open apps have been told of every label or category change
/// Macro stored for the inbox.
async fn wait_until_label_changes_are_told(stack: &Stack, inbox: &Inbox) -> Result<(), Report> {
    eventually(
        "the open apps to be told of every label change",
        DEFAULT_TIMEOUT,
        async || {
            let untold: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM email_projection_outbox \
                 WHERE link_id = $1 AND payload->>'kind' = 'label_catalog_changed'",
            )
            .bind(inbox.link_id())
            .fetch_one(stack.db())
            .await?;
            Ok((untold == 0).then_some(()))
        },
    )
    .await
}

/// A category made in Outlook tells the owner's open app to read the labels
/// again, whether Macro first finds it in the category sync or on a message
/// that carries it; a sync that finds no new category tells it nothing.
///
/// When this fails: the sidebar, the Labels dialog and label suggestions miss
/// a category made in Outlook until the page is reloaded.
#[tokio::test(flavor = "multi_thread")]
async fn outlook_a_category_made_in_outlook_reaches_the_open_app() -> Result<(), Report> {
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_outlook().await?;
    sync_barrier(&inbox, "Before any category").await?;
    run_category_sync(&stack, &inbox).await?;
    let before = catalog_pushes(&stack, &inbox);

    stack.make_provider_label(&inbox, "Clients").await?;
    run_category_sync(&stack, &inbox).await?;
    assert_eq!(
        catalog_pushes(&stack, &inbox),
        before + 1,
        "the category sync that found the new category did not tell the app"
    );

    inbox.deliver(
        &Mail::new("Grace <grace@example.com>", "Board pack", "Attached.").labeled("Board"),
    )?;
    inbox.wait_for_preview("inbox", "Board pack").await?;
    wait_until_label_changes_are_told(&stack, &inbox).await?;
    assert_eq!(
        catalog_pushes(&stack, &inbox),
        before + 2,
        "a message carrying a new category did not tell the app"
    );

    run_category_sync(&stack, &inbox).await?;
    assert_eq!(
        catalog_pushes(&stack, &inbox),
        before + 2,
        "a category sync that found nothing new told the app it did"
    );
    stack.finish().await
}

/// A label write Gmail turns away twice still reaches Gmail within seconds:
/// each retry waits a short, growing backoff, not the retry queue's
/// minute-long visibility timeout.
///
/// When this fails: an archive, read or label change on a mailbox Gmail is
/// pushing back on reaches Gmail a minute or more late for every refusal.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_a_label_write_turned_away_twice_reaches_gmail_within_seconds() -> Result<(), Report>
{
    let stack = Stack::start().await?;
    let ada = stack.user("ada").await?;
    let inbox = ada.link_gmail().await?;
    let delivered = inbox.deliver(&Mail::new(
        "Grace <grace@example.com>",
        "Archive me soon",
        "Done.",
    ))?;
    let thread_id = id_of(&inbox.wait_for_preview("inbox", "Archive me soon").await?);

    // The first try and the first retry are turned away.
    stack.gmail().inject_fault(Fault {
        mailbox: Some(inbox.email().to_owned()),
        route: Some(Route::MessagesModify),
        error: Some(FaultError::Unavailable),
        times: Some(2),
        ..Default::default()
    });
    let archived = std::time::Instant::now();
    inbox
        .patch(
            &format!("/email/threads/{thread_id}/archived"),
            Some(&json!({ "value": true })),
        )
        .await?
        .ok()?;
    inbox
        .wait_for_provider_message("the message to leave Gmail's inbox", |message| {
            message.id == delivered.id && !message.in_inbox
        })
        .await?;
    let took = archived.elapsed();
    assert!(
        took < std::time::Duration::from_secs(30),
        "the archive reached Gmail after {took:?}"
    );
    assert!(
        !inbox
            .previews("inbox")
            .await?
            .iter()
            .any(|preview| preview["id"] == thread_id.as_str()),
        "the thread is archived in Macro too"
    );

    stack.finish().await
}
