use attention_feed_core::test_support::*;
use entity_kind::Entity;
use notification_core::models::NotificationState;
use serde_json::{Value, json};

use super::*;
use crate::models::InboxScope;

mod chat;

const CHANNEL: u128 = 0xC0;
const ROOT: u128 = 0x7A;
const DOC: u128 = 0xD0;
const SESSION: u128 = 0x5E;

fn group(entity_type: EntityType, id: u128) -> FeedKey {
    FeedKey::new(entity(entity_type, id))
}

fn channel_rows(notifications: &[FeedNotification]) -> Vec<InboxRow> {
    rows(
        &group(EntityType::Channel, CHANNEL),
        notifications,
        None,
        &viewer_id(),
        at(59),
    )
}

fn rows_of(group: &FeedKey, notifications: &[FeedNotification]) -> Vec<InboxRow> {
    rows(group, notifications, None, &viewer_id(), at(59))
}

/// `(row type, shown ids, hidden ids)` per row.
fn shape(rows: &[InboxRow]) -> Vec<(InboxRowType, Vec<Uuid>, Vec<Uuid>)> {
    rows.iter()
        .map(|row| (row.row_type, ids(&row.notifications), ids(&row.hidden)))
        .collect()
}

fn document_mention(
    id: u128,
    message: u128,
    thread: Option<u128>,
    owner: &str,
    minute: u32,
) -> FeedNotification {
    let mut content = json!({
        "documentName": "Plan",
        "owner": owner,
        "messageId": uuid(message),
        "messageContent": "see doc",
        "channelType": "public",
    });
    if let Some(thread) = thread {
        content["threadId"] = json!(uuid(thread));
    }
    notification(
        id,
        entity(EntityType::Channel, CHANNEL),
        "document_mention",
        content,
        minute,
        NotificationState::Unseen,
    )
}

#[test]
fn a_top_level_message_that_mentions_you_is_one_mention_row() {
    // The mention and the document chip in the same message are one row on
    // the message's thread.
    let listed = channel_rows(&[
        channel_mention(1, CHANNEL, ROOT, None, 1),
        document_mention(2, ROOT, None, "macro|other@example.com", 1),
    ]);
    assert_eq!(
        shape(&listed),
        vec![(InboxRowType::ChannelMention, vec![uuid(1)], vec![uuid(2)])]
    );
    assert_eq!(listed[0].thread_id, Some(uuid(ROOT).to_string()));
}

#[test]
fn replies_join_the_mention_row_which_keeps_its_id() {
    let mention = channel_mention(1, CHANNEL, ROOT, None, 1);
    let reply = channel_reply(2, CHANNEL, ROOT, 0x101, 2);

    let alone = channel_rows(std::slice::from_ref(&mention));
    let with_reply = channel_rows(&[mention.clone(), reply]);
    assert_eq!(
        shape(&with_reply),
        vec![(InboxRowType::ChannelMention, vec![uuid(2), uuid(1)], vec![])]
    );
    assert_eq!(alone[0].id, with_reply[0].id);
    assert_eq!(
        alone[0].id.id(),
        format!("channel:{}#thread:{}", uuid(CHANNEL), uuid(ROOT))
    );

    // Once the mention is done the replies are a thread row with the same id.
    let reply_only = channel_rows(&[channel_reply(2, CHANNEL, ROOT, 0x101, 2)]);
    assert_eq!(reply_only[0].row_type, InboxRowType::ChannelThread);
    assert_eq!(reply_only[0].id, alone[0].id);
}

#[test]
fn a_channel_splits_into_its_top_level_row_and_thread_rows() {
    let listed = channel_rows(&[
        channel_send(1, CHANNEL, 0x100, 1),
        channel_reaction(2, CHANNEL, 0x101, None, 2),
        channel_invite(3, CHANNEL, 3),
        // A plain chip in a top-level message rides with that message.
        channel_send(4, CHANNEL, 0x102, 4),
        document_mention(5, 0x102, None, "macro|other@example.com", 4),
        // Reactions inside a thread belong to the thread.
        channel_reaction(6, CHANNEL, 0x103, Some(ROOT), 5),
    ]);
    assert_eq!(
        shape(&listed),
        vec![
            (InboxRowType::ChannelThread, vec![uuid(6)], vec![]),
            (
                InboxRowType::ChannelMessages,
                vec![uuid(4), uuid(3), uuid(2), uuid(1)],
                vec![uuid(5)]
            ),
        ]
    );
    assert_eq!(
        listed[1].id.id(),
        format!("channel:{}#top_level", uuid(CHANNEL))
    );
    assert_eq!(listed[1].thread_id, None);
}

#[test]
fn every_channel_notification_has_one_home() {
    let notifications = vec![
        channel_send(1, CHANNEL, ROOT, 1),
        channel_reply(2, CHANNEL, ROOT, 0x101, 2),
        channel_mention(3, CHANNEL, 0x102, Some(ROOT), 3),
        document_mention(4, 0x102, Some(ROOT), USER, 3),
        channel_reaction(5, CHANNEL, 0x103, None, 4),
        channel_mention(6, CHANNEL, 0x104, None, 5),
        channel_send(7, CHANNEL, 0x105, 6),
    ];
    let listed = channel_rows(&notifications);
    let mut homed: Vec<Uuid> = listed
        .iter()
        .flat_map(|row| row.all_notifications().map(|n| n.notification_id))
        .collect();
    homed.sort();
    let mut all = ids(&notifications);
    all.sort();
    assert_eq!(homed, all);
}

#[test]
fn a_root_message_moves_into_its_active_thread() {
    assert_eq!(
        shape(&channel_rows(&[
            channel_send(1, CHANNEL, ROOT, 1),
            channel_reply(2, CHANNEL, ROOT, 0x101, 2),
        ])),
        vec![(InboxRowType::ChannelThread, vec![uuid(2), uuid(1)], vec![])]
    );
}

#[test]
fn a_mention_in_a_reply_is_a_thread_row() {
    assert_eq!(
        shape(&channel_rows(&[
            channel_mention(1, CHANNEL, 0x101, Some(ROOT), 1),
            document_mention(2, 0x101, Some(ROOT), USER, 1),
        ])),
        vec![(InboxRowType::ChannelThread, vec![uuid(1)], vec![uuid(2)])]
    );
}

fn scope(row_types: &[InboxRowType]) -> InboxScope {
    InboxScope {
        row_types: row_types.to_vec(),
        unread_only: false,
    }
}

/// How many of `rows` each scope lists.
fn listed_in(rows: &[InboxRow], scopes: &[&[InboxRowType]]) -> Vec<usize> {
    scopes
        .iter()
        .map(|row_types| {
            let scope = scope(row_types);
            rows.iter().filter(|row| scope.admits(row)).count()
        })
        .collect()
}

const MENTIONS: &[InboxRowType] = &[
    InboxRowType::ChannelMention,
    InboxRowType::DiscussionMention,
];
const REPLIES: &[InboxRowType] = &[InboxRowType::ChannelThread, InboxRowType::DiscussionThread];
const COMMENTS: &[InboxRowType] = &[InboxRowType::DiscussionMessages];
const MENTIONS_AND_REPLIES: &[InboxRowType] = &[
    InboxRowType::ChannelMention,
    InboxRowType::DiscussionMention,
    InboxRowType::ChannelThread,
    InboxRowType::DiscussionThread,
];

#[test]
fn a_reply_that_mentions_you_is_listed_under_mentions_and_replies() {
    let listed = channel_rows(&[
        channel_reply(1, CHANNEL, ROOT, 0x100, 1),
        channel_mention(2, CHANNEL, 0x101, Some(ROOT), 2),
    ]);
    assert_eq!(listed[0].row_type, InboxRowType::ChannelThread);
    assert_eq!(listed[0].also_listed_as, vec![InboxRowType::ChannelMention]);
    assert_eq!(
        listed_in(&listed, &[MENTIONS, REPLIES, MENTIONS_AND_REPLIES, &[]]),
        vec![1, 1, 1, 1]
    );
}

#[test]
fn a_thread_without_mentions_is_not_listed_under_mentions() {
    let listed = channel_rows(&[channel_reply(1, CHANNEL, ROOT, 0x100, 1)]);
    assert!(listed[0].also_listed_as.is_empty());
    assert_eq!(listed_in(&listed, &[MENTIONS, REPLIES]), vec![0, 1]);

    // A reply that names one of your documents mentions the document, not you.
    let document = channel_rows(&[document_mention(1, 0x100, Some(ROOT), USER, 1)]);
    assert_eq!(document[0].row_type, InboxRowType::ChannelThread);
    assert!(document[0].also_listed_as.is_empty());
}

#[test]
fn a_mention_with_replies_is_listed_under_replies_too() {
    let listed = channel_rows(&[
        channel_mention(1, CHANNEL, ROOT, None, 1),
        channel_reply(2, CHANNEL, ROOT, 0x101, 2),
    ]);
    assert_eq!(listed[0].row_type, InboxRowType::ChannelMention);
    assert_eq!(listed[0].also_listed_as, vec![InboxRowType::ChannelThread]);
    assert_eq!(
        listed_in(&listed, &[MENTIONS, REPLIES, MENTIONS_AND_REPLIES]),
        vec![1, 1, 1]
    );

    // A reaction to the mention is not a reply.
    let reacted = channel_rows(&[
        channel_mention(1, CHANNEL, ROOT, None, 1),
        channel_reaction(2, CHANNEL, ROOT, None, 2),
    ]);
    assert!(reacted[0].also_listed_as.is_empty());
    assert_eq!(listed_in(&reacted, &[MENTIONS, REPLIES]), vec![1, 0]);
}

#[test]
fn comments_that_mention_you_are_listed_under_comments_too() {
    let doc = group(EntityType::Document, DOC);
    let listed = rows_of(
        &doc,
        &[
            doc_comment_mention(1, DOC, 0xA0, 0xA0, 1),
            doc_reply(2, DOC, 0xA1, 0xA0, 2),
        ],
    );
    assert_eq!(listed[0].row_type, InboxRowType::DiscussionMention);
    assert_eq!(
        listed[0].also_listed_as,
        vec![InboxRowType::DiscussionMessages]
    );
    assert_eq!(listed_in(&listed, &[MENTIONS, COMMENTS]), vec![1, 1]);
}

#[test]
fn document_mentions_show_only_your_documents() {
    assert_eq!(
        shape(&channel_rows(&[
            document_mention(1, 0x100, None, USER, 1),
            document_mention(2, 0x101, None, "macro|other@example.com", 2),
        ])),
        vec![(InboxRowType::ChannelMessages, vec![uuid(1)], vec![uuid(2)])]
    );
}

#[test]
fn calls_alone_list_nothing() {
    let call = notification(
        1,
        entity(EntityType::Channel, CHANNEL),
        "call_started",
        json!({ "callId": uuid(0x99), "channelType": "public" }),
        1,
        NotificationState::Unseen,
    );
    assert!(channel_rows(&[call]).is_empty());
}

#[test]
fn an_entitys_comments_stack_on_one_row() {
    let doc = group(EntityType::Document, DOC);
    let listed = rows_of(
        &doc,
        &[
            // Thread B: a reply to a thread you are in.
            doc_reply(3, DOC, 0xB1, 0xB0, 3),
            // Threads C and D: lone root comments.
            doc_comment(4, DOC, 0xC0, 0xC0, 4),
            doc_comment(5, DOC, 0xD0, 0xD0, 5),
        ],
    );
    assert_eq!(
        shape(&listed),
        vec![(
            InboxRowType::DiscussionMessages,
            vec![uuid(5), uuid(4), uuid(3)],
            vec![]
        )]
    );
    assert_eq!(
        listed[0].id.id(),
        format!("document:{}#top_level", uuid(DOC))
    );
    assert_eq!(listed[0].thread_id, None);
}

#[test]
fn a_mention_makes_an_entitys_comments_a_mention_row_with_the_same_id() {
    let doc = group(EntityType::Document, DOC);
    let comments = [
        doc_comment_mention(1, DOC, 0xA0, 0xA0, 1),
        doc_reply(2, DOC, 0xA1, 0xA0, 2),
        doc_comment(4, DOC, 0xC0, 0xC0, 4),
        // A mention in a reply shadows the same comment's plain notification.
        doc_comment(6, DOC, 0xB2, 0xB0, 6),
        doc_comment_mention(7, DOC, 0xB2, 0xB0, 6),
    ];
    let listed = rows_of(&doc, &comments);
    assert_eq!(
        shape(&listed),
        vec![(
            InboxRowType::DiscussionMention,
            vec![uuid(7), uuid(4), uuid(2), uuid(1)],
            vec![uuid(6)]
        )]
    );

    let without_mentions = rows_of(&doc, &[doc_comment(4, DOC, 0xC0, 0xC0, 4)]);
    assert_eq!(
        without_mentions[0].row_type,
        InboxRowType::DiscussionMessages
    );
    assert_eq!(without_mentions[0].id, listed[0].id);
}

#[test]
fn a_lone_reaction_stays_on_the_channels_row() {
    assert_eq!(
        shape(&channel_rows(&[
            channel_send(1, CHANNEL, 0x100, 1),
            channel_reaction(2, CHANNEL, ROOT, None, 2),
        ])),
        vec![(
            InboxRowType::ChannelMessages,
            vec![uuid(2), uuid(1)],
            vec![]
        )]
    );
}

#[test]
fn reactions_to_one_top_level_message_stack_on_it() {
    let listed = channel_rows(&[
        channel_send(1, CHANNEL, 0x100, 1),
        channel_reaction(2, CHANNEL, ROOT, None, 2),
        channel_reaction(3, CHANNEL, ROOT, None, 3),
    ]);
    assert_eq!(
        shape(&listed),
        vec![
            (InboxRowType::ChannelThread, vec![uuid(3), uuid(2)], vec![]),
            (InboxRowType::ChannelMessages, vec![uuid(1)], vec![]),
        ]
    );
    assert_eq!(listed[0].thread_id, Some(uuid(ROOT).to_string()));
}

#[test]
fn a_reaction_joins_its_messages_replies() {
    let listed = channel_rows(&[
        channel_send(1, CHANNEL, ROOT, 1),
        channel_reply(2, CHANNEL, ROOT, 0x101, 2),
        channel_reaction(3, CHANNEL, ROOT, None, 3),
    ]);
    assert_eq!(
        shape(&listed),
        vec![(
            InboxRowType::ChannelThread,
            vec![uuid(3), uuid(2), uuid(1)],
            vec![]
        )]
    );
}

#[test]
fn a_reaction_joins_the_mention_it_reacts_to() {
    let mention = channel_mention(1, CHANNEL, ROOT, None, 1);
    let alone = channel_rows(std::slice::from_ref(&mention));
    let listed = channel_rows(&[mention, channel_reaction(2, CHANNEL, ROOT, None, 2)]);
    assert_eq!(
        shape(&listed),
        vec![(InboxRowType::ChannelMention, vec![uuid(2), uuid(1)], vec![])]
    );
    assert_eq!(listed[0].id, alone[0].id);
}

fn project_discussion(
    id: u128,
    reason: &str,
    message: u128,
    thread: u128,
    minute: u32,
) -> FeedNotification {
    notification(
        id,
        entity(EntityType::Initiative, 0x1A),
        "initiative_discussion",
        json!({
            "projectName": "Launch",
            "owner": USER,
            "reason": reason,
            "messageId": uuid(message),
            "threadId": uuid(thread),
            "text": "hello",
        }),
        minute,
        NotificationState::Unseen,
    )
}

#[test]
fn project_discussions_stack_on_one_row() {
    let project = group(EntityType::Initiative, 0x1A);
    assert_eq!(
        shape(&rows_of(
            &project,
            &[
                project_discussion(1, "mention", 0xA0, 0xA0, 1),
                project_discussion(2, "owner", 0xB0, 0xB0, 2),
                project_discussion(3, "reply", 0xC1, 0xC0, 3),
            ],
        )),
        vec![(
            InboxRowType::DiscussionMention,
            vec![uuid(3), uuid(2), uuid(1)],
            vec![]
        )]
    );
    assert_eq!(
        shape(&rows_of(
            &project,
            &[
                project_discussion(2, "owner", 0xB0, 0xB0, 2),
                project_discussion(3, "reply", 0xC1, 0xC0, 3),
            ],
        )),
        vec![(
            InboxRowType::DiscussionMessages,
            vec![uuid(3), uuid(2)],
            vec![]
        )]
    );
}

fn access_requested(id: u128, request: u128, minute: u32) -> FeedNotification {
    notification(
        id,
        entity(EntityType::Document, DOC),
        "entity_access_requested",
        json!({
            "requestId": uuid(request),
            "revision": 1,
            "entityName": "Plan",
            "accessLevel": "edit",
        }),
        minute,
        NotificationState::Unseen,
    )
}

#[test]
fn each_access_request_and_task_is_its_own_row() {
    let task = notification(
        3,
        entity(EntityType::Document, DOC),
        "task_assigned",
        json!({ "taskId": uuid(DOC), "taskName": "Ship", "assignedBy": "macro|other@example.com" }),
        3,
        NotificationState::Seen,
    );
    let listed = rows_of(
        &group(EntityType::Document, DOC),
        &[
            access_requested(1, 0xE1, 1),
            access_requested(2, 0xE2, 2),
            task,
        ],
    );
    assert_eq!(
        listed.iter().map(|row| row.row_type).collect::<Vec<_>>(),
        vec![
            InboxRowType::Task,
            InboxRowType::AccessRequested,
            InboxRowType::AccessRequested,
        ]
    );
    assert!(!listed[0].unseen, "a seen assignment is read");
    assert_eq!(
        listed[1].id.id(),
        format!("document:{}#access_requested:{}", uuid(DOC), uuid(0xE2))
    );
}

const TEAM: u128 = 0x7E;

#[test]
fn a_team_holds_one_row_per_password_request_and_none_for_invites() {
    let request = |id: u128, request: u128, minute: u32| {
        notification(
            id,
            entity(EntityType::Team, TEAM),
            "password_access_requested",
            json!({
                "requestId": uuid(request),
                "teamId": uuid(TEAM),
                "itemId": uuid(0x1E),
                "itemName": "Deploy key",
            }),
            minute,
            NotificationState::Unseen,
        )
    };
    let invite = notification(
        3,
        entity(EntityType::Team, TEAM),
        "invite_to_team",
        json!({
            "teamName": "Team",
            "teamId": uuid(TEAM),
            "teamInviteId": uuid(0x1A),
            "invitedBy": "macro|other@example.com",
        }),
        3,
        NotificationState::Unseen,
    );
    let team = group(EntityType::Team, TEAM);
    let listed = rows_of(
        &team,
        &[request(1, 0xA1, 1), request(2, 0xA2, 2), invite.clone()],
    );
    assert_eq!(
        shape(&listed),
        vec![
            (InboxRowType::PasswordAccessRequested, vec![uuid(2)], vec![]),
            (InboxRowType::PasswordAccessRequested, vec![uuid(1)], vec![]),
        ]
    );
    assert!(
        rows_of(&team, &[invite]).is_empty(),
        "an invite alone lists nothing"
    );
}

#[test]
fn a_team_stacks_its_crm_email_sharing_notices_on_one_row_beside_its_requests() {
    let sharing = |id: u128, minute: u32| {
        notification(
            id,
            entity(EntityType::Team, TEAM),
            "crm_email_sharing_changed",
            json!({ "teamId": uuid(TEAM), "reason": "companies_merged" }),
            minute,
            NotificationState::Unseen,
        )
    };
    let request = notification(
        3,
        entity(EntityType::Team, TEAM),
        "password_access_requested",
        json!({
            "requestId": uuid(0xA1),
            "teamId": uuid(TEAM),
            "itemId": uuid(0x1E),
            "itemName": "Deploy key",
        }),
        3,
        NotificationState::Unseen,
    );
    let team = group(EntityType::Team, TEAM);
    let listed = rows_of(&team, &[sharing(1, 1), sharing(2, 2), request]);
    assert_eq!(
        shape(&listed),
        vec![
            (InboxRowType::PasswordAccessRequested, vec![uuid(3)], vec![]),
            (
                InboxRowType::CrmEmailSharingChanged,
                vec![uuid(2), uuid(1)],
                vec![]
            ),
        ]
    );
    assert_eq!(
        listed[1].actions,
        vec![action(InboxRowActionKind::Open, None, None)]
    );
    assert_eq!(listed[1].also_listed_as, vec![InboxRowType::Email]);
}

fn calendar_reminder(id: u128, ends_minute: u32) -> FeedNotification {
    notification(
        id,
        entity(EntityType::CalendarEvent, 0xCA),
        "calendar_event_reminder",
        json!({
            "eventId": uuid(0xCA),
            "occurrenceKey": format!("o{id}"),
            "title": "Standup",
            "startsAt": at(ends_minute - 1),
            "endsAt": at(ends_minute),
            "minutesBefore": 10,
        }),
        1,
        NotificationState::Unseen,
    )
}

#[test]
fn reminders_for_ended_events_are_hidden() {
    let event = group(EntityType::CalendarEvent, 0xCA);
    let upcoming = calendar_reminder(1, 30);
    let ended = calendar_reminder(2, 20);

    let listed = rows(
        &event,
        &[upcoming.clone(), ended.clone()],
        None,
        &viewer_id(),
        at(25),
    );
    assert_eq!(
        shape(&listed),
        vec![(InboxRowType::CalendarEvent, vec![uuid(1)], vec![uuid(2)])]
    );
    assert!(rows(&event, &[ended], None, &viewer_id(), at(25)).is_empty());
}

#[test]
fn email_rows_follow_the_mailbox_read_state() {
    let thread = group(EntityType::EmailThread, 0xE0);
    let email = new_email(1, 0xE0, 1, NotificationState::Unseen);
    let mailbox = |is_read| {
        Some(MailFacts {
            inbox_visible: true,
            is_read,
        })
    };
    let unread = rows(
        &thread,
        std::slice::from_ref(&email),
        mailbox(false),
        &viewer_id(),
        at(59),
    );
    let read = rows(&thread, &[email], mailbox(true), &viewer_id(), at(59));
    assert_eq!(unread[0].row_type, InboxRowType::Email);
    assert_eq!(
        unread[0].id.id(),
        format!("email_thread:{}#email", uuid(0xE0))
    );
    assert!(unread[0].unseen);
    assert!(
        !read[0].unseen,
        "an unseen new-email notification follows the read mailbox"
    );
}

fn session_ref() -> Value {
    json!({
        "sessionId": uuid(SESSION),
        "sessionName": "Inbox triage",
        "botId": uuid(0xB07),
        "botName": "Scout",
    })
}

fn agent_notification(id: u128, tag: &str, extra: Value, minute: u32) -> FeedNotification {
    let mut content = session_ref();
    for (key, value) in extra.as_object().unwrap() {
        content[key] = value.clone();
    }
    notification(
        id,
        entity(EntityType::AgentSession, SESSION),
        tag,
        content,
        minute,
        NotificationState::Unseen,
    )
}

fn settled(id: u128, minute: u32) -> FeedNotification {
    agent_notification(
        id,
        "agent_session_settled",
        json!({ "turn": id, "stopReason": "end_turn" }),
        minute,
    )
}

fn waiting(id: u128, minute: u32) -> FeedNotification {
    agent_notification(
        id,
        "agent_session_waiting_for_input",
        json!({ "turn": id, "question": "Which account?" }),
        minute,
    )
}

fn agent() -> Option<InboxActor> {
    Some(InboxActor::Agent {
        bot_id: uuid(0xB07),
        name: "Scout".to_string(),
    })
}

fn action(kind: InboxRowActionKind, target: Option<u128>, url: Option<&str>) -> InboxRowAction {
    InboxRowAction {
        kind,
        target_id: target.map(|target| uuid(target).to_string()),
        url: url.map(str::to_string),
    }
}

#[test]
fn an_agent_waiting_for_the_viewer_offers_an_answer() {
    let session = group(EntityType::AgentSession, SESSION);
    let listed = rows_of(&session, &[settled(1, 1), waiting(2, 2)]);
    assert_eq!(
        shape(&listed),
        vec![(InboxRowType::Agent, vec![uuid(2), uuid(1)], vec![])]
    );
    assert_eq!(
        listed[0].id.id(),
        format!("agent_session:{}#agent", uuid(SESSION))
    );
    assert_eq!(listed[0].actor, agent());
    assert_eq!(
        listed[0].actions,
        vec![action(InboxRowActionKind::Answer, None, None)]
    );

    // Once the agent finished again, there is nothing to answer.
    let finished = rows_of(&session, &[waiting(2, 2), settled(3, 3)]);
    assert_eq!(finished[0].actor, agent());
    assert!(finished[0].actions.is_empty());
}

#[test]
fn a_ping_after_a_question_leaves_it_to_answer() {
    let session = group(EntityType::AgentSession, SESSION);
    let pinged = entity(EntityType::AgentSession, SESSION);
    let listed = rows_of(&session, &[waiting(2, 2), ping(3, pinged, None, 3)]);
    assert_eq!(
        listed[0].actions,
        vec![action(InboxRowActionKind::Answer, None, None)]
    );
}

#[test]
fn requests_offer_their_answers_on_the_request() {
    let listed = rows_of(
        &group(EntityType::Document, DOC),
        &[access_requested(1, 0xE1, 1)],
    );
    assert_eq!(
        listed[0].actions,
        vec![
            action(InboxRowActionKind::Approve, Some(0xE1), None),
            action(InboxRowActionKind::Deny, Some(0xE1), None),
        ]
    );

    let join = notification(
        2,
        entity(EntityType::CalendarEvent, 0xCA),
        "calendar_event_join_request",
        json!({ "requestId": uuid(0xF2), "eventId": uuid(0xCA), "title": "Standup" }),
        2,
        NotificationState::Unseen,
    );
    let listed = rows_of(&group(EntityType::CalendarEvent, 0xCA), &[join]);
    assert_eq!(listed[0].row_type, InboxRowType::CalendarJoinRequest);
    assert_eq!(
        listed[0].actions,
        vec![
            action(InboxRowActionKind::Accept, Some(0xF2), None),
            action(InboxRowActionKind::Decline, Some(0xF2), None),
        ]
    );
}

#[test]
fn rows_say_who_they_are_from() {
    let mut mention = channel_mention(1, CHANNEL, ROOT, None, 1);
    std::sync::Arc::make_mut(&mut mention).sender_id =
        Some(MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap());
    assert_eq!(
        channel_rows(&[mention])[0].actor,
        Some(InboxActor::User(
            MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap()
        ))
    );

    let event = group(EntityType::CalendarEvent, 0xCA);
    assert_eq!(
        rows(
            &event,
            &[calendar_reminder(1, 30)],
            None,
            &viewer_id(),
            at(25)
        )[0]
        .actor,
        Some(InboxActor::Macro)
    );

    // Mail from outside Macro has no actor.
    let thread = group(EntityType::EmailThread, 0xE0);
    assert_eq!(
        rows_of(&thread, &[new_email(1, 0xE0, 1, NotificationState::Unseen)])[0].actor,
        None
    );
}

#[test]
fn a_requested_review_offers_the_pull_request() {
    const URL: &str = "https://github.com/macro-inc/macro/pull/1";
    let requested = notification(
        1,
        entity(EntityType::ForeignEntity, 0xF0),
        "github_review_requested",
        json!({
            "foreignEntityId": uuid(0xF0),
            "githubKey": "macro-inc/macro#1",
            "owner": "macro-inc",
            "repo": "macro",
            "number": 1,
            "url": URL,
            "displayName": "macro-inc/macro#1",
            "title": "Fix the inbox",
        }),
        1,
        NotificationState::Unseen,
    );
    let listed = rows_of(&group(EntityType::ForeignEntity, 0xF0), &[requested]);
    assert_eq!(listed[0].row_type, InboxRowType::PullRequest);
    assert_eq!(
        listed[0].actions,
        vec![action(InboxRowActionKind::Review, None, Some(URL))]
    );
    assert_eq!(
        listed[0].actor, None,
        "GitHub users are not Macro principals"
    );
}

fn pull_request_notification(id: u128, tag: &str, extra: Value, minute: u32) -> FeedNotification {
    let mut content = json!({
        "foreignEntityId": uuid(0xF0),
        "githubKey": "macro-inc/macro#1",
        "owner": "macro-inc",
        "repo": "macro",
        "number": 1,
        "url": "https://github.com/macro-inc/macro/pull/1",
        "displayName": "macro-inc/macro#1",
        "title": "Fix the inbox",
    });
    for (key, value) in extra.as_object().unwrap() {
        content[key] = value.clone();
    }
    notification(
        id,
        entity(EntityType::ForeignEntity, 0xF0),
        tag,
        content,
        minute,
        NotificationState::Unseen,
    )
}

fn pull_request_mention(id: u128, minute: u32) -> FeedNotification {
    pull_request_notification(
        id,
        "github_pr_mention",
        json!({ "location": "comment", "textSnippet": "can you take a look?" }),
        minute,
    )
}

fn session_mention(id: u128, minute: u32) -> FeedNotification {
    agent_notification(
        id,
        "agent_session_mentioned",
        json!({ "mentionedBy": "macro|colleague@example.com", "actionId": uuid(0xAC) }),
        minute,
    )
}

const PULL_REQUESTS: &[InboxRowType] = &[InboxRowType::PullRequest];
const AGENTS: &[InboxRowType] = &[InboxRowType::Agent];

#[test]
fn a_pull_request_that_mentions_you_is_listed_under_mentions_too() {
    let pull_request = group(EntityType::ForeignEntity, 0xF0);
    let requested = pull_request_notification(1, "github_review_requested", json!({}), 1);

    let listed = rows_of(
        &pull_request,
        &[requested.clone(), pull_request_mention(2, 2)],
    );
    assert_eq!(listed[0].row_type, InboxRowType::PullRequest);
    assert_eq!(
        listed[0].also_listed_as,
        vec![InboxRowType::DiscussionMention]
    );
    assert_eq!(
        listed_in(&listed, &[MENTIONS, PULL_REQUESTS, COMMENTS]),
        vec![1, 1, 0]
    );

    let without_mention = rows_of(&pull_request, &[requested]);
    assert!(without_mention[0].also_listed_as.is_empty());
    assert_eq!(listed_in(&without_mention, &[MENTIONS]), vec![0]);
}

#[test]
fn an_agent_session_that_mentions_you_is_listed_under_mentions_too() {
    let session = group(EntityType::AgentSession, SESSION);

    let listed = rows_of(&session, &[settled(1, 1), session_mention(2, 2)]);
    assert_eq!(listed[0].row_type, InboxRowType::Agent);
    assert_eq!(
        listed[0].also_listed_as,
        vec![InboxRowType::DiscussionMention]
    );
    assert_eq!(
        listed_in(&listed, &[MENTIONS, AGENTS, COMMENTS]),
        vec![1, 1, 0]
    );

    let without_mention = rows_of(&session, &[settled(1, 1), waiting(2, 2)]);
    assert!(without_mention[0].also_listed_as.is_empty());
    assert_eq!(listed_in(&without_mention, &[MENTIONS]), vec![0]);
}

/// A ping from the agent Scout, filed under `entity`.
fn ping(
    id: u128,
    entity: Entity<'static>,
    message: Option<Value>,
    minute: u32,
) -> FeedNotification {
    let mut content = json!({
        "body": "Deploy finished",
        "agent": { "id": uuid(0xB07), "name": "Scout" },
    });
    if let Some(message) = message {
        content["message"] = message;
    }
    notification(
        id,
        entity,
        "ping",
        content,
        minute,
        NotificationState::Unseen,
    )
}

#[test]
fn a_ping_joins_its_entitys_comments_from_its_agent_or_its_sender() {
    let document = group(EntityType::Document, DOC);
    let listed = rows_of(
        &document,
        &[
            doc_comment(1, DOC, 0x200, 0x200, 1),
            ping(2, entity(EntityType::Document, DOC), None, 2),
        ],
    );
    assert_eq!(
        shape(&listed),
        vec![(
            InboxRowType::DiscussionMessages,
            vec![uuid(2), uuid(1)],
            vec![]
        )]
    );
    assert_eq!(
        listed[0].id.id(),
        format!("document:{}#top_level", uuid(DOC))
    );
    assert_eq!(listed[0].actor, agent());
    assert!(listed[0].unseen);

    let mut from_script = notification(
        3,
        entity(EntityType::Document, DOC),
        "ping",
        json!({ "body": "Invoice sent" }),
        3,
        NotificationState::Unseen,
    );
    std::sync::Arc::make_mut(&mut from_script).sender_id =
        Some(MacroUserIdStr::parse_from_str("macro|sender@example.com").unwrap());
    let listed = rows_of(&document, &[from_script]);
    assert_eq!(listed[0].row_type, InboxRowType::DiscussionMessages);
    assert_eq!(
        listed[0].actor,
        Some(InboxActor::User(
            MacroUserIdStr::parse_from_str("macro|sender@example.com").unwrap()
        ))
    );
}

#[test]
fn a_ping_on_a_task_leaves_its_assignment_a_row_of_its_own() {
    let task = notification(
        1,
        entity(EntityType::Document, DOC),
        "task_assigned",
        json!({ "taskId": uuid(DOC), "taskName": "Ship", "assignedBy": "macro|other@example.com" }),
        1,
        NotificationState::Unseen,
    );
    let listed = rows_of(
        &group(EntityType::Document, DOC),
        &[task, ping(2, entity(EntityType::Document, DOC), None, 2)],
    );
    assert_eq!(
        shape(&listed),
        vec![
            (InboxRowType::DiscussionMessages, vec![uuid(2)], vec![]),
            (InboxRowType::Task, vec![uuid(1)], vec![]),
        ]
    );
}

#[test]
fn a_ping_joins_the_comments_of_a_folder_project_or_crm_record() {
    for (entity_type, name) in [
        (EntityType::Project, "project"),
        (EntityType::Initiative, "initiative"),
        (EntityType::CrmCompany, "crm_company"),
        (EntityType::CrmContact, "crm_contact"),
    ] {
        let listed = rows_of(
            &group(entity_type, 0x90),
            &[ping(1, entity(entity_type, 0x90), None, 1)],
        );
        assert_eq!(
            shape(&listed),
            vec![(InboxRowType::DiscussionMessages, vec![uuid(1)], vec![])],
            "{name}"
        );
        assert_eq!(
            listed[0].id.id(),
            format!("{name}:{}#top_level", uuid(0x90))
        );
    }

    let project = group(EntityType::Initiative, 0x1A);
    let listed = rows_of(
        &project,
        &[
            project_discussion(1, "owner", 0x300, 0x300, 1),
            ping(2, entity(EntityType::Initiative, 0x1A), None, 2),
        ],
    );
    assert_eq!(
        shape(&listed),
        vec![(
            InboxRowType::DiscussionMessages,
            vec![uuid(2), uuid(1)],
            vec![]
        )]
    );
}

#[test]
fn a_ping_joins_the_email_event_and_agent_rows() {
    let thread = group(EntityType::EmailThread, 0xE0);
    let listed = rows(
        &thread,
        &[
            new_email(1, 0xE0, 1, NotificationState::Unseen),
            ping(2, entity(EntityType::EmailThread, 0xE0), None, 2),
        ],
        Some(MailFacts {
            inbox_visible: true,
            is_read: true,
        }),
        &viewer_id(),
        at(59),
    );
    assert_eq!(
        shape(&listed),
        vec![(InboxRowType::Email, vec![uuid(2), uuid(1)], vec![])]
    );
    assert!(
        listed[0].unseen,
        "an unseen ping keeps read mail's row unread"
    );
    let seen = rows(
        &thread,
        &[with_state(
            &ping(2, entity(EntityType::EmailThread, 0xE0), None, 2),
            NotificationState::Seen,
        )],
        Some(MailFacts {
            inbox_visible: true,
            is_read: true,
        }),
        &viewer_id(),
        at(59),
    );
    assert!(!seen[0].unseen);

    let event = group(EntityType::CalendarEvent, 0xCA);
    let listed = rows(
        &event,
        &[
            calendar_reminder(1, 30),
            ping(2, entity(EntityType::CalendarEvent, 0xCA), None, 2),
        ],
        None,
        &viewer_id(),
        at(25),
    );
    assert_eq!(
        shape(&listed),
        vec![(InboxRowType::CalendarEvent, vec![uuid(2), uuid(1)], vec![])]
    );

    let session = group(EntityType::AgentSession, SESSION);
    let listed = rows_of(
        &session,
        &[
            settled(1, 1),
            ping(2, entity(EntityType::AgentSession, SESSION), None, 2),
        ],
    );
    assert_eq!(
        shape(&listed),
        vec![(InboxRowType::Agent, vec![uuid(2), uuid(1)], vec![])]
    );

    let chat = group(EntityType::Chat, 0xC4);
    let listed = rows_of(&chat, &[ping(1, entity(EntityType::Chat, 0xC4), None, 1)]);
    assert_eq!(
        shape(&listed),
        vec![(InboxRowType::Agent, vec![uuid(1)], vec![])]
    );
}

#[test]
fn a_ping_on_a_channel_joins_its_top_level_row_and_counts_as_unread() {
    let channel = entity(EntityType::Channel, CHANNEL);
    let listed = channel_rows(&[
        channel_send(1, CHANNEL, 0x100, 1),
        ping(2, channel.clone(), None, 2),
    ]);
    assert_eq!(
        shape(&listed),
        vec![(
            InboxRowType::ChannelMessages,
            vec![uuid(2), uuid(1)],
            vec![]
        )]
    );
    assert_eq!(listed[0].actor, agent());

    // A ping is shown and unread by itself, unlike a call starting.
    let alone = channel_rows(&[ping(2, channel, None, 2)]);
    assert_eq!(
        shape(&alone),
        vec![(InboxRowType::ChannelMessages, vec![uuid(2)], vec![])]
    );
    assert!(alone[0].unseen);
}

#[test]
fn a_ping_on_a_message_joins_that_messages_thread() {
    let channel = entity(EntityType::Channel, CHANNEL);
    let on_root = ping(
        2,
        channel.clone(),
        Some(json!({ "messageId": uuid(ROOT) })),
        2,
    );

    // The message it is about comes off the channel's row to stack with it.
    let listed = channel_rows(&[
        channel_send(1, CHANNEL, ROOT, 1),
        on_root.clone(),
        channel_send(3, CHANNEL, 0x100, 3),
    ]);
    assert_eq!(
        shape(&listed),
        vec![
            (InboxRowType::ChannelMessages, vec![uuid(3)], vec![]),
            (InboxRowType::ChannelThread, vec![uuid(2), uuid(1)], vec![]),
        ]
    );
    assert_eq!(
        listed[1].id.id(),
        format!("channel:{}#thread:{}", uuid(CHANNEL), uuid(ROOT))
    );
    assert_eq!(listed[1].thread_id, Some(uuid(ROOT).to_string()));

    // A ping on a reply joins the thread the reply is in.
    let on_reply = ping(
        4,
        channel,
        Some(json!({ "messageId": uuid(0x101), "threadId": uuid(ROOT) })),
        4,
    );
    let listed = channel_rows(&[channel_reply(1, CHANNEL, ROOT, 0x101, 1), on_root, on_reply]);
    assert_eq!(
        shape(&listed),
        vec![(
            InboxRowType::ChannelThread,
            vec![uuid(4), uuid(2), uuid(1)],
            vec![]
        )]
    );

    // A done of the ping takes nothing else with it.
    assert_eq!(speaks_for(&listed[0], uuid(2), &viewer_id()), vec![uuid(2)]);
}

#[test]
fn each_removal_of_runtime_access_is_its_own_row_that_opens() {
    let removed = |id: u128, minute: u32| {
        notification(
            id,
            entity(EntityType::Harness, 0xAB),
            "runtime_access_removed",
            json!({
                "runtimeName": "Studio Mac",
                "agents": [{ "botId": uuid(0xB0), "name": "Scout" }],
            }),
            minute,
            NotificationState::Unseen,
        )
    };
    let listed = rows_of(
        &group(EntityType::Harness, 0xAB),
        &[removed(1, 1), removed(2, 2)],
    );
    assert_eq!(
        shape(&listed),
        vec![
            (InboxRowType::AccessRemoved, vec![uuid(2)], vec![]),
            (InboxRowType::AccessRemoved, vec![uuid(1)], vec![]),
        ]
    );
    assert_eq!(
        listed[0].actions,
        vec![action(InboxRowActionKind::Open, None, None)]
    );
}

fn account_manager_notice(id: u128, grant: u128, stage: &str, minute: u32) -> FeedNotification {
    notification(
        id,
        entity(EntityType::User, 0xA6),
        "account_manager_notice",
        json!({ "grantId": uuid(grant), "stage": stage, "managerName": "Scout" }),
        minute,
        NotificationState::Unseen,
    )
}

#[test]
fn account_manager_notices_stack_on_one_row_per_grant() {
    let notifications = [
        account_manager_notice(1, 0x61, "approved", 1),
        account_manager_notice(2, 0x61, "claimed", 2),
        account_manager_notice(3, 0x62, "approved", 3),
    ];

    let rows = rows_of(&group(EntityType::User, 0xA6), &notifications);

    let mut shape = shape(&rows);
    shape.sort_by_key(|(_, shown, _)| shown.len());
    assert_eq!(
        shape,
        [
            (InboxRowType::AccountManagerNotice, vec![uuid(3)], vec![]),
            (
                InboxRowType::AccountManagerNotice,
                vec![uuid(2), uuid(1)],
                vec![]
            ),
        ]
    );
    assert!(rows.iter().all(|row| {
        row.actions
            .iter()
            .any(|action| action.kind == InboxRowActionKind::Open)
    }));
}

#[test]
fn an_account_manager_notice_in_a_dm_keeps_its_own_row() {
    let notice = notification(
        9,
        entity(EntityType::Channel, CHANNEL),
        "account_manager_notice",
        json!({ "grantId": uuid(0x61), "stage": "claimed" }),
        5,
        NotificationState::Unseen,
    );

    let rows = channel_rows(&[notice]);

    assert_eq!(
        shape(&rows),
        [(InboxRowType::AccountManagerNotice, vec![uuid(9)], vec![])]
    );
}
