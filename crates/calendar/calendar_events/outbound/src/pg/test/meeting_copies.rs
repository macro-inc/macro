use super::*;

pub(super) async fn link_email(pool: &PgPool, link_id: Uuid) -> String {
    sqlx::query_scalar!(
        "SELECT email_address FROM email_links WHERE id = $1",
        link_id
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// One meeting copied into each inbox it reaches: `organizer` organizes it
/// and `guest` is invited.
fn meeting_copy(
    owner_id: &str,
    link_id: Uuid,
    provider: (Uuid, Uuid),
    organizer: &str,
    guest: &str,
) -> CalendarEventUpsert {
    let mut copy = timed_upsert(
        owner_id,
        link_id,
        provider,
        "copies@example.com",
        "Weekly sync",
        1,
    );
    copy.event.organizer_email = Some(organizer.to_string());
    copy.event.attendees[0].email = guest.to_string();
    copy
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn meeting_copies_list_each_of_the_requesters_inboxes(pool: PgPool) {
    let owner_id = "macro|copies-owner@example.com";
    let other_id = "macro|copies-other@example.com";
    let organizing_link = insert_link(&pool, owner_id).await;
    let invited_link = insert_link(&pool, owner_id).await;
    let cancelled_link = insert_link(&pool, owner_id).await;
    let other_link = insert_link(&pool, other_id).await;
    let organizing_inbox = link_email(&pool, organizing_link).await;
    let invited_inbox = link_email(&pool, invited_link).await;
    let repo = PgCalendarRepository::new(pool.clone());

    let organized = meeting_copy(
        owner_id,
        organizing_link,
        provider_ids(&repo, organizing_link).await,
        &organizing_inbox,
        &invited_inbox,
    );
    let organized_id = organized.event.id;
    repo.upsert_event_fixture(organized).await.unwrap();
    let invited = meeting_copy(
        owner_id,
        invited_link,
        provider_ids(&repo, invited_link).await,
        &organizing_inbox,
        &invited_inbox,
    );
    let invited_id = invited.event.id;
    repo.upsert_event_fixture(invited).await.unwrap();
    let mut cancelled = meeting_copy(
        owner_id,
        cancelled_link,
        provider_ids(&repo, cancelled_link).await,
        &organizing_inbox,
        &invited_inbox,
    );
    cancelled.event.status = EventStatus::Cancelled;
    repo.upsert_event_fixture(cancelled).await.unwrap();
    let others = meeting_copy(
        other_id,
        other_link,
        provider_ids(&repo, other_link).await,
        &organizing_inbox,
        &invited_inbox,
    );
    let others_id = others.event.id;
    repo.upsert_event_fixture(others).await.unwrap();
    let unrelated = timed_upsert(
        owner_id,
        organizing_link,
        provider_ids(&repo, organizing_link).await,
        "unrelated@example.com",
        "Something else",
        1,
    );
    repo.upsert_event_fixture(unrelated).await.unwrap();

    let mut expected = vec![
        MeetingCopy {
            event_id: organized_id,
            inbox: organizing_inbox.clone(),
            organizes: true,
            attends: false,
        },
        MeetingCopy {
            event_id: invited_id,
            inbox: invited_inbox.clone(),
            organizes: false,
            attends: true,
        },
    ];
    expected.sort_by_key(|copy| copy.inbox.to_lowercase());
    // The cancelled copy, the other user's copy and the unrelated meeting
    // are left out, whichever copy the lookup starts from.
    assert_eq!(
        repo.meeting_copies(owner_id, invited_id).await.unwrap(),
        expected
    );
    assert_eq!(
        repo.meeting_copies(owner_id, others_id).await.unwrap(),
        expected
    );
    assert_eq!(
        repo.meeting_copies(other_id, organized_id)
            .await
            .unwrap()
            .into_iter()
            .map(|copy| copy.event_id)
            .collect::<Vec<_>>(),
        vec![others_id]
    );
    assert!(
        repo.meeting_copies(owner_id, Uuid::now_v7())
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn meeting_copies_include_linked_inboxes_in_one_direction(pool: PgPool) {
    let primary_id = "macro|copies-primary@example.com";
    let child_id = "macro|copies-child@example.com";
    let stranger_id = "macro|copies-stranger@example.com";
    insert_user(&pool, primary_id).await;
    insert_user(&pool, child_id).await;
    insert_user(&pool, stranger_id).await;

    let primary_link = insert_link(&pool, primary_id).await;
    let linked_link = insert_link(&pool, child_id).await;
    let sibling_link = insert_link(&pool, child_id).await;
    let primary_inbox = link_email(&pool, primary_link).await;
    let linked_inbox = link_email(&pool, linked_link).await;
    let sibling_inbox = link_email(&pool, sibling_link).await;

    sqlx::query!(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1, $2, $3)",
        primary_id,
        child_id,
        linked_link,
    )
    .execute(&pool)
    .await
    .unwrap();

    let repo = PgCalendarRepository::new(pool.clone());

    // Invitation sent only to the linked and unlinked-sibling addresses
    // (primary is not a guest).
    let mut linked_invite = timed_upsert(
        child_id,
        linked_link,
        provider_ids(&repo, linked_link).await,
        "linked-only@example.com",
        "Customer intro",
        1,
    );
    linked_invite.event.organizer_email = Some("organizer@example.com".to_string());
    linked_invite.event.attendees[0].email = linked_inbox.clone();
    let linked_invite_id = linked_invite.event.id;
    repo.upsert_event_fixture(linked_invite).await.unwrap();

    let mut sibling_invite = timed_upsert(
        child_id,
        sibling_link,
        provider_ids(&repo, sibling_link).await,
        "linked-only@example.com",
        "Customer intro",
        1,
    );
    sibling_invite.event.organizer_email = Some("organizer@example.com".to_string());
    sibling_invite.event.attendees[0].email = sibling_inbox;
    let sibling_invite_id = sibling_invite.event.id;
    repo.upsert_event_fixture(sibling_invite).await.unwrap();

    let expected_linked_only = vec![MeetingCopy {
        event_id: linked_invite_id,
        inbox: linked_inbox.clone(),
        organizes: false,
        attends: true,
    }];
    assert_eq!(
        repo.meeting_copies(primary_id, linked_invite_id)
            .await
            .unwrap(),
        expected_linked_only
    );
    assert_eq!(
        repo.meeting_copies(primary_id, sibling_invite_id)
            .await
            .unwrap(),
        expected_linked_only,
        "an unlinked sibling inbox of the child account stays hidden"
    );
    assert!(
        repo.meeting_copies(stranger_id, linked_invite_id)
            .await
            .unwrap()
            .is_empty(),
        "a viewer without the macro_user_links grant sees no copies"
    );

    // Meeting held in both primary (guest) and linked (organizer): linked
    // never advertises `organizes = true`, and child cannot see primary's copy.
    let primary_copy = meeting_copy(
        primary_id,
        primary_link,
        provider_ids(&repo, primary_link).await,
        &linked_inbox,
        &primary_inbox,
    );
    let primary_copy_id = primary_copy.event.id;
    repo.upsert_event_fixture(primary_copy).await.unwrap();

    let linked_organizer_copy = meeting_copy(
        child_id,
        linked_link,
        provider_ids(&repo, linked_link).await,
        &linked_inbox,
        &primary_inbox,
    );
    let linked_organizer_id = linked_organizer_copy.event.id;
    repo.upsert_event_fixture(linked_organizer_copy)
        .await
        .unwrap();

    let mut expected_both = vec![
        MeetingCopy {
            event_id: primary_copy_id,
            inbox: primary_inbox,
            organizes: false,
            attends: true,
        },
        MeetingCopy {
            event_id: linked_organizer_id,
            inbox: linked_inbox,
            organizes: false,
            attends: false,
        },
    ];
    expected_both.sort_by_key(|copy| copy.inbox.to_lowercase());
    assert_eq!(
        repo.meeting_copies(primary_id, linked_organizer_id)
            .await
            .unwrap(),
        expected_both
    );
    assert_eq!(
        repo.meeting_copies(child_id, primary_copy_id)
            .await
            .unwrap()
            .into_iter()
            .map(|copy| copy.event_id)
            .collect::<Vec<_>>(),
        vec![linked_organizer_id],
        "macro_user_links never grants reverse child -> primary access"
    );
}
