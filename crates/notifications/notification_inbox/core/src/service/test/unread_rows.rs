use std::collections::HashMap;

use super::*;

/// Every key the harness's source and notifications know, as the keys that
/// may hold an unread row, with one that is in no feed.
fn may_be_unread(harness: &Harness) {
    let mut keys: Vec<Entity<'static>> = harness
        .source
        .items
        .lock()
        .unwrap()
        .iter()
        .map(|candidate| candidate.key.clone())
        .collect();
    keys.push(entity(EntityType::Document, 0xDEAD));
    *harness.source.unread.lock().unwrap() = keys;
}

/// The kinds of the rows an unread page of the whole inbox lists.
async fn listed_unread(harness: &Harness) -> HashMap<InboxRowType, u32> {
    let page = harness
        .service
        .page(viewer(), unread_query(50, None))
        .await
        .unwrap();
    assert!(page.next.is_none(), "one page holds the test's inbox");
    let mut counts = HashMap::new();
    for row in page.entries.iter().flat_map(|entry| &entry.rows) {
        *counts.entry(row.row_type).or_default() += 1;
    }
    counts
}

#[tokio::test]
async fn unread_rows_are_the_rows_an_unread_inbox_lists() {
    for harness in [inbox(), mostly_read()] {
        may_be_unread(&harness);
        let unread = harness.service.unread_rows(viewer()).await.unwrap();

        assert_eq!(unread.counts(), listed_unread(&harness).await);
        assert!(unread.more.is_empty());
    }
}

#[tokio::test]
async fn unread_rows_follow_each_rows_own_rule() {
    let harness = mostly_read();
    may_be_unread(&harness);
    let unread = harness.service.unread_rows(viewer()).await.unwrap();

    // The channel's thread and the document's task were read; mail follows
    // its thread's read state, not its notification's.
    assert_eq!(
        unread.counts(),
        HashMap::from([(InboxRowType::ChannelMessages, 1), (InboxRowType::Email, 1),])
    );
    assert_eq!(
        unread.chat_counts(),
        HashMap::from([(InboxRowType::ChannelMessages, 1)])
    );
}

/// Channels numbered from zero, each holding `notify`'s notification on it.
fn channels(
    count: u128,
    notify: impl Fn(u128, u128) -> FeedNotification,
) -> (Vec<Candidate<&'static str>>, Vec<FeedNotification>) {
    let candidates = (0..count)
        .map(|i| {
            candidate(
                "channel",
                entity(EntityType::Channel, 0x3000 + i),
                Some(5),
                None,
            )
        })
        .collect();
    let notifications = (0..count).map(|i| notify(0x4000 + i, 0x3000 + i)).collect();
    (candidates, notifications)
}

#[tokio::test]
async fn a_thread_reply_is_unread_in_the_inbox_and_not_in_chat() {
    let (candidates, notifications) =
        channels(1, |id, channel| channel_reply(id, channel, ROOT, 0x101, 5));
    let harness = harness(candidates, notifications);
    may_be_unread(&harness);
    let unread = harness.service.unread_rows(viewer()).await.unwrap();

    assert_eq!(
        unread.counts(),
        HashMap::from([(InboxRowType::ChannelThread, 1)])
    );
    assert_eq!(unread.chat_counts(), HashMap::new());
}

#[tokio::test]
async fn a_recount_takes_a_read_message_out_of_chat_and_leaves_its_replies_unread() {
    let harness = harness(
        vec![candidate("channel", channel().into_entity(), Some(9), None)],
        vec![
            channel_send(1, CHANNEL, ROOT, 2),
            channel_reply(2, CHANNEL, ROOT, 0x101, 3),
        ],
    );
    may_be_unread(&harness);
    let unread = harness.service.unread_rows(viewer()).await.unwrap();
    assert_eq!(
        unread.chat_counts(),
        HashMap::from([(InboxRowType::ChannelThread, 1)])
    );

    harness
        .notifications
        .by_entity
        .lock()
        .unwrap()
        .get_mut(channel().entity())
        .unwrap()
        .iter_mut()
        .filter(|notification| notification.notification_id == uuid(1))
        .for_each(|notification| {
            std::sync::Arc::make_mut(notification).state = NotificationState::Seen;
        });
    let unread = harness
        .service
        .recount_unread_rows(viewer(), unread, vec![channel()])
        .await
        .unwrap();

    assert_eq!(
        unread.counts(),
        HashMap::from([(InboxRowType::ChannelThread, 1)])
    );
    assert_eq!(unread.chat_counts(), HashMap::new());
}

#[tokio::test]
async fn unread_replies_never_stop_counting_before_a_message_chat_shows() {
    let (candidates, notifications) = channels(250, |id, channel| {
        if channel == 0x3000 + 249 {
            channel_send(id, channel, 0x100, 5)
        } else {
            channel_reply(id, channel, ROOT, 0x101, 5)
        }
    });
    let harness = harness(candidates, notifications);
    may_be_unread(&harness);
    let unread = harness.service.unread_rows(viewer()).await.unwrap();

    assert_eq!(
        unread.chat_counts(),
        HashMap::from([(InboxRowType::ChannelMessages, 1)])
    );
    assert!(!unread.more.contains(&EntityType::Channel));
}

#[tokio::test]
async fn counting_channels_stops_once_chat_shows_enough_of_them() {
    let (candidates, notifications) =
        channels(250, |id, channel| channel_send(id, channel, 0x100, 5));
    let harness = harness(candidates, notifications);
    may_be_unread(&harness);
    let unread = harness.service.unread_rows(viewer()).await.unwrap();

    assert_eq!(
        unread.chat_counts(),
        HashMap::from([(InboxRowType::ChannelMessages, 100)])
    );
    assert!(unread.more.contains(&EntityType::Channel));
}

#[tokio::test]
async fn an_inbox_with_nothing_unseen_reads_no_group() {
    let harness = inbox();
    let unread = harness.service.unread_rows(viewer()).await.unwrap();

    assert_eq!(unread, UnreadRows::default());
    assert!(harness.source.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_recount_reads_only_the_groups_that_changed() {
    let harness = inbox();
    may_be_unread(&harness);
    let unread = harness.service.unread_rows(viewer()).await.unwrap();
    assert_eq!(
        unread.counts(),
        HashMap::from([
            (InboxRowType::ChannelMessages, 1),
            (InboxRowType::ChannelMention, 1),
            (InboxRowType::Email, 1),
        ])
    );
    harness.source.requests.lock().unwrap().clear();

    harness
        .service
        .mark_seen(
            viewer(),
            InboxScope::default(),
            vec![row(&channel(), &thread_slot())],
        )
        .await
        .unwrap();
    harness.source.requests.lock().unwrap().clear();
    let unread = harness
        .service
        .recount_unread_rows(viewer(), unread, vec![channel()])
        .await
        .unwrap();

    assert_eq!(
        unread.counts(),
        HashMap::from([(InboxRowType::ChannelMessages, 1), (InboxRowType::Email, 1),])
    );
    let requests = harness.source.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].only, Some(vec![channel().into_entity()]));
    assert_eq!(*harness.source.unread_reads.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_recount_adds_a_group_that_became_unread_and_drops_one_that_is_gone() {
    let harness = mostly_read();
    may_be_unread(&harness);
    let unread = harness.service.unread_rows(viewer()).await.unwrap();
    let doc = key(entity(EntityType::Document, DOC));

    harness
        .notifications
        .by_entity
        .lock()
        .unwrap()
        .get_mut(doc.entity())
        .unwrap()
        .push(notification(
            8,
            entity(EntityType::Document, DOC),
            "task_assigned",
            json!({ "taskId": "task-2", "assignedBy": "macro|other@example.com", "taskName": "Next" }),
            11,
            NotificationState::Unseen,
        ));
    harness
        .source
        .items
        .lock()
        .unwrap()
        .retain(|candidate| candidate.key != channel().into_entity());
    let unread = harness
        .service
        .recount_unread_rows(viewer(), unread, vec![doc, channel()])
        .await
        .unwrap();

    assert_eq!(
        unread.counts(),
        HashMap::from([(InboxRowType::Task, 1), (InboxRowType::Email, 1)])
    );
}

#[tokio::test]
async fn counting_stops_once_an_entity_type_holds_enough_unread_rows() {
    let harness = many_documents(250);
    may_be_unread(&harness);
    let unread = harness.service.unread_rows(viewer()).await.unwrap();

    assert_eq!(unread.counts(), HashMap::from([(InboxRowType::Task, 100)]));
    assert!(unread.more.contains(&EntityType::Document));
    let read: usize = harness
        .source
        .requests
        .lock()
        .unwrap()
        .iter()
        .map(|request| request.only.as_ref().map_or(0, Vec::len))
        .sum();
    assert_eq!(read, 100, "the other 150 documents were never read");
}

#[tokio::test]
async fn a_count_that_falls_back_under_enough_counts_everything_again() {
    let harness = many_documents(250);
    may_be_unread(&harness);
    let unread = harness.service.unread_rows(viewer()).await.unwrap();
    let counted = unread
        .groups
        .keys()
        .next()
        .cloned()
        .expect("a counted document");

    // The viewer reads one of the counted documents.
    harness
        .notifications
        .by_entity
        .lock()
        .unwrap()
        .get_mut(counted.entity())
        .unwrap()
        .iter_mut()
        .for_each(|notification| {
            std::sync::Arc::make_mut(notification).state = NotificationState::Seen;
        });
    harness
        .source
        .unread
        .lock()
        .unwrap()
        .retain(|key| key != counted.entity());
    let unread = harness
        .service
        .recount_unread_rows(viewer(), unread, vec![counted.clone()])
        .await
        .unwrap();

    assert_eq!(
        unread.counts(),
        HashMap::from([(InboxRowType::Task, 100)]),
        "documents left unread before now make up the count"
    );
    assert!(!unread.groups.contains_key(&counted));
    assert_eq!(*harness.source.unread_reads.lock().unwrap(), 2);
}

#[tokio::test]
async fn team_joins_stack_and_a_new_join_reopens_the_completed_row() {
    let team_id = 0x7EA;
    let team = entity(EntityType::Team, team_id);
    let joined = |id: u128, minute| {
        notification(
            id,
            team.clone(),
            "team_member_joined",
            json!({
                "teamId": uuid(team_id),
                "teamName": "Engineering",
                "memberId": format!("macro|member-{id}@example.com"),
                "memberName": null,
                "joinMethod": "inviteAccepted",
            }),
            minute,
            NotificationState::Unseen,
        )
    };
    let harness = harness(
        vec![candidate("team", team.clone(), Some(54), None)],
        (1..=54).map(|id| joined(u128::from(id), id)).collect(),
    );
    let scope = InboxScope {
        row_types: vec![InboxRowType::TeamMemberJoined],
        ..Default::default()
    };
    let page = harness
        .service
        .page(viewer(), query(scope.row_types.clone()))
        .await
        .unwrap();
    assert_eq!(page.entries.len(), 1);
    let [stack] = page.entries[0].rows.as_slice() else {
        panic!("a team's joins should make one row");
    };
    assert_eq!(stack.notifications.len(), 54);
    assert_eq!(stack.notifications[0].notification_id, uuid(54));

    let single = harness
        .service
        .mark_notification_done(viewer(), scope.clone(), stack.id.clone(), uuid(53))
        .await
        .unwrap();
    assert_eq!(single.receipt.notification_ids, vec![uuid(53)]);

    let done = harness
        .service
        .mark_done(
            viewer(),
            vec![InboxRowTarget {
                id: stack.id.clone(),
                revision: Some(stack.revision()),
            }],
        )
        .await
        .unwrap();
    assert_eq!(done.receipt.notification_ids.len(), 53);
    assert!(
        harness
            .service
            .page(viewer(), query(scope.row_types.clone()))
            .await
            .unwrap()
            .entries
            .is_empty()
    );

    harness
        .notifications
        .by_entity
        .lock()
        .unwrap()
        .get_mut(&team)
        .unwrap()
        .push(joined(55, 55));
    let changes = harness
        .service
        .recompute(viewer(), scope, vec![key(team)])
        .await
        .unwrap();
    let [InboxChange::Upserted(entry)] = changes.as_slice() else {
        panic!("the new join should restore the team entry");
    };
    assert_eq!(entry.rows.len(), 1);
    assert_eq!(entry.rows[0].id, stack.id);
    assert!(entry.rows[0].unseen);
    assert_eq!(ids(&entry.rows[0].notifications), vec![uuid(55)]);
}
