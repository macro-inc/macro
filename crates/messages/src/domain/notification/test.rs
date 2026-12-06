use super::*;
use uuid::Uuid;

fn audience() -> CommentAudience {
    CommentAudience {
        mentioned: vec!["actor".into(), "mentioned".into(), "revoked".into()],
        participants: vec!["mentioned".into(), "participant".into()],
        assignees: vec!["participant".into(), "assignee".into()],
        owners: vec!["mentioned".into(), "owner".into()],
        authorized: ["actor", "mentioned", "participant", "assignee", "owner"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
    }
}

#[test]
fn priority_deduplicates_and_excludes_actor_and_revoked_users() {
    let parent = MessageParent::parse("document", "doc").unwrap();
    let recipients = comment_recipients(&parent, "actor", true, &audience());
    assert_eq!(recipients.len(), 4);
    assert_eq!(recipients["mentioned"], CommentNotificationReason::Mention);
    assert_eq!(recipients["participant"], CommentNotificationReason::Reply);
    assert_eq!(recipients["assignee"], CommentNotificationReason::Assignee);
    assert_eq!(recipients["owner"], CommentNotificationReason::Owner);
    assert!(!recipients.contains_key("actor"));
    assert!(!recipients.contains_key("revoked"));
}

#[test]
fn roots_do_not_notify_participants() {
    let parent = MessageParent::parse("document", "doc").unwrap();
    let recipients = comment_recipients(
        &parent,
        "actor",
        false,
        &CommentAudience {
            assignees: vec![],
            ..audience()
        },
    );
    assert_eq!(recipients.len(), 2);
    assert_eq!(recipients["mentioned"], CommentNotificationReason::Mention);
    assert_eq!(recipients["owner"], CommentNotificationReason::Owner);
}

#[test]
fn channel_messages_do_not_generate_comment_notifications() {
    let parent = MessageParent::Channel(Uuid::from_u128(1));
    assert!(comment_recipients(&parent, "actor", true, &audience()).is_empty());
}

#[test]
fn initiative_recipients_follow_mentions_replies_assignments_and_live_access() {
    let recipients = comment_recipients(
        &MessageParent::Initiative(Uuid::from_u128(2)),
        "actor",
        true,
        &audience(),
    );
    assert_eq!(recipients.len(), 4);
    assert_eq!(recipients["mentioned"], CommentNotificationReason::Mention);
    assert_eq!(recipients["participant"], CommentNotificationReason::Reply);
    assert_eq!(recipients["assignee"], CommentNotificationReason::Assignee);
    assert_eq!(recipients["owner"], CommentNotificationReason::Owner);
    assert!(!recipients.contains_key("revoked"));
    assert!(!recipients.contains_key("actor"));
}

#[test]
fn agents_are_never_recipients() {
    let agent = bot_id::CODEX_BOT_ID.into_storage_id().as_ref().to_owned();
    let recipients = comment_recipients(
        &MessageParent::parse("document", "task").unwrap(),
        "actor",
        true,
        &CommentAudience {
            mentioned: vec![agent.clone()],
            participants: vec![agent.clone()],
            assignees: vec![agent.clone(), "assignee".into()],
            owners: vec![agent.clone()],
            authorized: [agent.as_str(), "assignee"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        },
    );
    assert_eq!(recipients.len(), 1);
    assert_eq!(recipients["assignee"], CommentNotificationReason::Assignee);
}
