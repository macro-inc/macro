use super::meeting_uid::exchange_uid;
use super::*;
use calendar_events_core::invitations::{
    CalendarInvitationRepository, CalendarInvitationResolver, CalendarInvitationService,
    InvitationIdentity, InvitationResolution, InvitationRevision,
};

fn revision(sequence: u32, cancelled: bool) -> InvitationRevision {
    InvitationRevision {
        sequence,
        last_modified: None,
        cancelled,
    }
}
fn identity(link: Uuid) -> InvitationIdentity {
    InvitationIdentity {
        uid: "invite-uid".into(),
        preferred_link_id: link,
        occurrence_key: None,
        unresolved_instance: false,
        revision: revision(1, false),
        series_revision: None,
        organizer_email: Some("organizer@example.com".into()),
    }
}
async fn event(pool: &PgPool, repo: &PgCalendarRepository, viewer: &str, link: Uuid) -> Uuid {
    event_with_uid(pool, repo, viewer, link, "invite-uid").await
}
async fn event_with_uid(
    pool: &PgPool,
    repo: &PgCalendarRepository,
    viewer: &str,
    link: Uuid,
    uid: &str,
) -> Uuid {
    persist_complete_grant(pool, link, 1).await;
    let provider = provider_ids(repo, link).await;
    let mut upsert = timed_upsert(viewer, link, provider, uid, "Review", 1);
    upsert.event.is_read_only = false;
    upsert.event.recurrence_lines.clear();
    upsert.occurrences.truncate(1);
    upsert.event.attendees[0].email =
        sqlx::query_scalar!("SELECT email_address FROM email_links WHERE id = $1", link)
            .fetch_one(pool)
            .await
            .unwrap();
    repo.upsert_event_fixture(upsert).await.unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn invitation_accounts_are_authorized_and_ambiguity_never_guesses(pool: PgPool) {
    let viewer = "macro|invite-reader@example.com";
    insert_user(&pool, viewer).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let a = insert_link(&pool, viewer).await;
    let b = insert_link(&pool, viewer).await;
    let event_a = event(&pool, &repo, viewer, a).await;
    event(&pool, &repo, viewer, b).await;
    let resolver = CalendarInvitationResolver::new(repo);
    let result = resolver
        .resolve(viewer, &[identity(a), identity(Uuid::nil())])
        .await
        .unwrap();
    assert!(
        matches!(&result[0], InvitationResolution::Resolved { event, can_respond: true, .. } if event.id == event_a),
        "{result:?}"
    );
    assert!(matches!(result[1], InvitationResolution::Ambiguous));
    assert!(matches!(
        resolver
            .resolve("macro|unrelated@example.com", &[identity(a)])
            .await
            .unwrap()[0],
        InvitationResolution::Disconnected
    ));
    let mut disconnected_cancel = identity(a);
    disconnected_cancel.revision.cancelled = true;
    assert!(matches!(
        resolver
            .resolve("macro|unrelated@example.com", &[disconnected_cancel])
            .await
            .unwrap()[0],
        InvitationResolution::Cancelled
    ));
    let mut ambiguous_cancel = identity(Uuid::nil());
    ambiguous_cancel.revision = revision(2, true);
    assert!(matches!(
        resolver.resolve(viewer, &[ambiguous_cancel]).await.unwrap()[0],
        InvitationResolution::Cancelled
    ));
    let mut unresolved = identity(a);
    unresolved.unresolved_instance = true;
    assert!(matches!(
        resolver.resolve(viewer, &[unresolved]).await.unwrap()[0],
        InvitationResolution::Unavailable
    ));
    let mut cancelled = identity(a);
    cancelled.revision.cancelled = true;
    assert!(matches!(
        resolver.resolve(viewer, &[cancelled]).await.unwrap()[0],
        InvitationResolution::Resolved {
            can_respond: false,
            is_stale: true,
            ..
        }
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_outlook_inbox_answers_through_its_own_copy_of_a_google_meeting(pool: PgPool) {
    let viewer = "macro|invite-outlook@example.com";
    insert_user(&pool, viewer).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let google = insert_link(&pool, viewer).await;
    let outlook = insert_link(&pool, viewer).await;
    // Exchange stores the copy it imports from the invitation under its own
    // UID, which wraps the invitation's.
    let outlook_event =
        event_with_uid(&pool, &repo, viewer, outlook, &exchange_uid("invite-uid")).await;
    let outlook_email = sqlx::query_scalar!(
        "SELECT email_address FROM email_links WHERE id = $1",
        outlook
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let resolver = CalendarInvitationResolver::new(repo.clone());
    let only_outlook = resolver
        .resolve(viewer, &[identity(outlook)])
        .await
        .unwrap();
    assert!(
        matches!(&only_outlook[0], InvitationResolution::Resolved {
            event, responding_email, can_respond: true, ..
        } if event.id == outlook_event && responding_email == &outlook_email),
        "{only_outlook:?}"
    );

    // With a Google copy on another inbox, the Outlook inbox's card still
    // answers as itself, and a card from neither inbox does not guess.
    event(&pool, &repo, viewer, google).await;
    let result = resolver
        .resolve(viewer, &[identity(outlook), identity(Uuid::nil())])
        .await
        .unwrap();
    assert!(
        matches!(&result[0], InvitationResolution::Resolved {
            event, responding_email, ..
        } if event.id == outlook_event && responding_email == &outlook_email),
        "{result:?}"
    );
    assert!(
        matches!(result[1], InvitationResolution::Ambiguous),
        "{result:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_receiving_inbox_keeps_its_copy_past_the_candidate_limit(pool: PgPool) {
    let viewer = "macro|invite-many@example.com";
    insert_user(&pool, viewer).await;
    let repo = PgCalendarRepository::new(pool.clone());
    for _ in 0..16 {
        let link = insert_link(&pool, viewer).await;
        event(&pool, &repo, viewer, link).await;
    }
    // Created last, its copy sorts after the 16 others.
    let receiving = insert_link(&pool, viewer).await;
    let received = event(&pool, &repo, viewer, receiving).await;
    let result = CalendarInvitationResolver::new(repo)
        .resolve(viewer, &[identity(receiving)])
        .await
        .unwrap();
    assert!(
        matches!(&result[0], InvitationResolution::Resolved { event, .. } if event.id == received),
        "{result:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn copies_without_the_requested_occurrence_leave_room_for_one_with_it(pool: PgPool) {
    let viewer = "macro|invite-instance@example.com";
    insert_user(&pool, viewer).await;
    let repo = PgCalendarRepository::new(pool.clone());
    for _ in 0..16 {
        let link = insert_link(&pool, viewer).await;
        event(&pool, &repo, viewer, link).await;
    }
    // Created last, and the only copy holding the second occurrence.
    let link = insert_link(&pool, viewer).await;
    persist_complete_grant(&pool, link, 1).await;
    let provider = provider_ids(&repo, link).await;
    let mut upsert = timed_upsert(viewer, link, provider, "invite-uid", "Review", 1);
    upsert.event.is_read_only = false;
    upsert.event.recurrence_lines.clear();
    upsert.occurrences.remove(0);
    upsert.occurrences.truncate(1);
    let requested = upsert.occurrences[0].occurrence_key.clone();
    let holding = repo.upsert_event_fixture(upsert).await.unwrap();
    let mut identity = identity(Uuid::nil());
    identity.occurrence_key = Some(requested.clone());
    let result = CalendarInvitationResolver::new(repo)
        .resolve(viewer, &[identity])
        .await
        .unwrap();
    assert!(
        matches!(&result[0], InvitationResolution::Resolved { event, occurrence, .. }
            if event.id == holding && occurrence.occurrence_key == requested),
        "{result:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn invitation_delegation_is_scoped_to_the_granted_inbox(pool: PgPool) {
    let viewer = "macro|invite-delegate@example.com";
    let owner = "macro|invite-owner@example.com";
    insert_user(&pool, viewer).await;
    insert_user(&pool, owner).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let delegated_link = insert_link(&pool, owner).await;
    let private_link = insert_link(&pool, owner).await;
    let delegated_event = event(&pool, &repo, owner, delegated_link).await;
    // The same owner and UID must not expose another inbox or cause ambiguity.
    event(&pool, &repo, owner, private_link).await;
    sqlx::query!(
        r#"
        INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
        VALUES ($1, $2, $3)
        "#,
        viewer,
        owner,
        delegated_link,
    )
    .execute(&pool)
    .await
    .unwrap();
    let email = sqlx::query_scalar!(
        "SELECT email_address FROM email_links WHERE id = $1",
        delegated_link
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let resolver = CalendarInvitationResolver::new(repo);
    for preferred_link in [delegated_link, Uuid::nil()] {
        let result = resolver
            .resolve(viewer, &[identity(preferred_link)])
            .await
            .unwrap();
        assert!(
            matches!(&result[0], InvitationResolution::Resolved {
                event, responding_email, can_respond: true, can_join: true, ..
            } if event.id == delegated_event && responding_email == &email),
            "{result:?}"
        );
    }
    assert!(matches!(
        resolver
            .resolve("macro|unrelated@example.com", &[identity(delegated_link)])
            .await
            .unwrap()[0],
        InvitationResolution::Disconnected
    ));

    sqlx::query!(
        "DELETE FROM macro_user_links WHERE primary_macro_id = $1 AND link_id = $2",
        viewer,
        delegated_link,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        resolver
            .resolve(viewer, &[identity(delegated_link)])
            .await
            .unwrap()[0],
        InvitationResolution::Disconnected
    ));

    // Having an active account of one's own must not bypass the revoked grant.
    let own_link = insert_link(&pool, viewer).await;
    persist_complete_grant(&pool, own_link, 1).await;
    let repo = PgCalendarRepository::new(pool.clone());
    provider_ids(&repo, own_link).await;
    let candidates = repo
        .invitation_candidates(viewer, &[identity(delegated_link)])
        .await
        .unwrap();
    assert!(candidates[0].is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn invitation_delegation_preserves_connection_and_sync_states(pool: PgPool) {
    let viewer = "macro|invite-sync-delegate@example.com";
    let owner = "macro|invite-sync-owner@example.com";
    insert_user(&pool, viewer).await;
    insert_user(&pool, owner).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let link = insert_link(&pool, owner).await;
    persist_complete_grant(&pool, link, 1).await;
    provider_ids(&repo, link).await;
    sqlx::query!(
        r#"
        INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
        VALUES ($1, $2, $3)
        "#,
        viewer,
        owner,
        link,
    )
    .execute(&pool)
    .await
    .unwrap();
    let resolver = CalendarInvitationResolver::new(repo);
    for (status, expected) in [
        ("pending", "still_syncing"),
        ("syncing", "still_syncing"),
        ("ready", "no_match"),
        ("disabled", "disconnected"),
        ("reauth_required", "disconnected"),
    ] {
        sqlx::query!(
            "UPDATE calendar_accounts SET sync_status = $1 WHERE email_link_id = $2",
            status,
            link,
        )
        .execute(&pool)
        .await
        .unwrap();
        let result = resolver.resolve(viewer, &[identity(link)]).await.unwrap();
        assert_eq!(serde_json::to_value(&result[0]).unwrap()["kind"], expected);
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn invitation_moved_instance_uses_original_key_and_instance_revision(pool: PgPool) {
    let viewer = "macro|instance-reader@example.com";
    insert_user(&pool, viewer).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let link = insert_link(&pool, viewer).await;
    persist_complete_grant(&pool, link, 1).await;
    let provider = provider_ids(&repo, link).await;
    let mut upsert = timed_upsert(viewer, link, provider, "invite-uid", "Review", 1);
    let original = upsert.occurrences[1].occurrence_key.clone();
    let original_time = EventStart::Timed(Utc.with_ymd_and_hms(2026, 7, 25, 14, 0, 0).unwrap());
    let moved = EventTime::Timed {
        starts_at: Utc.with_ymd_and_hms(2026, 7, 27, 14, 0, 0).unwrap(),
        ends_at: Utc.with_ymd_and_hms(2026, 7, 27, 15, 0, 0).unwrap(),
        time_zone: None,
    };
    upsert.overrides.push(CalendarEventOverride {
        reminders: None,
        automatic_decline: None,
        visibility: None,
        transparency: None,
        sequence: Some(8),
        source_updated_at: Some(Utc::now()),
        recurrence_id: original.clone(),
        original_time,
        time: moved.clone(),
        title: None,
        description: None,
        location: None,
        color_id: None,
        status: None,
        attendees: None,
    });
    upsert.occurrences[1].time = moved.clone();
    upsert.occurrences[1].recurrence_id = Some(original.clone());
    repo.upsert_event_fixture(upsert).await.unwrap();
    let mut request = identity(link);
    request.occurrence_key = Some(original.clone());
    request.revision.sequence = 8;
    let resolver = CalendarInvitationResolver::new(repo);
    let result = resolver.resolve(viewer, &[request.clone()]).await.unwrap();
    assert!(
        matches!(&result[0], InvitationResolution::Resolved { occurrence, event, is_stale: false, .. } if occurrence.occurrence_key == original && occurrence.time == moved && event.sequence == 8),
        "{result:?}"
    );
    request.series_revision = Some(revision(2, true));
    assert!(
        matches!(
            resolver.resolve(viewer, &[request.clone()]).await.unwrap()[0],
            InvitationResolution::Cancelled
        ),
        "a master cancellation at 2 supersedes the master at 1 even when the exception is at 8"
    );
    request.series_revision = Some(revision(3, false));
    assert!(
        matches!(
            resolver.resolve(viewer, &[request]).await.unwrap()[0],
            InvitationResolution::Resolved {
                is_stale: true,
                can_respond: false,
                can_join: false,
                ..
            }
        ),
        "a newer master request supersedes the older cancellation in the master stream"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn master_invitation_does_not_compare_revisions_with_first_exception(pool: PgPool) {
    let viewer = "macro|master-reader@example.com";
    insert_user(&pool, viewer).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let link = insert_link(&pool, viewer).await;
    persist_complete_grant(&pool, link, 1).await;
    let provider = provider_ids(&repo, link).await;
    let mut upsert = timed_upsert(viewer, link, provider, "invite-uid", "Review", 1);
    let first = &mut upsert.occurrences[0];
    first.recurrence_id = Some(first.occurrence_key.clone());
    upsert.overrides.push(CalendarEventOverride {
        reminders: None,
        automatic_decline: None,
        visibility: None,
        transparency: None,
        sequence: Some(8),
        source_updated_at: Some(Utc::now()),
        recurrence_id: first.occurrence_key.clone(),
        original_time: EventStart::Timed(Utc::now()),
        time: first.time.clone(),
        title: None,
        description: None,
        location: None,
        color_id: None,
        status: None,
        attendees: None,
    });
    // The exception is the series' only live occurrence, so the master resolves to it.
    upsert.occurrences[1].is_cancelled = true;
    repo.upsert_event_fixture(upsert).await.unwrap();
    let resolver = CalendarInvitationResolver::new(repo);
    let mut cancel = identity(link);
    cancel.revision = revision(2, true);
    let result = resolver.resolve(viewer, &[cancel.clone()]).await.unwrap();
    assert!(
        matches!(&result[0], InvitationResolution::Resolved { event, can_respond: false, can_join: false, is_stale: true, .. } if event.sequence == 8),
        "{result:?}"
    );
    cancel.revision = revision(3, false);
    let result = resolver.resolve(viewer, &[cancel]).await.unwrap();
    assert!(
        matches!(
            &result[0],
            InvitationResolution::Resolved {
                can_respond: false,
                can_join: false,
                is_stale: true,
                ..
            }
        ),
        "{result:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn master_invitation_resolves_the_current_or_next_live_occurrence(pool: PgPool) {
    use chrono::SubsecRound;
    let viewer = "macro|series-reader@example.com";
    insert_user(&pool, viewer).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let link = insert_link(&pool, viewer).await;
    persist_complete_grant(&pool, link, 1).await;
    let provider = provider_ids(&repo, link).await;
    let mut upsert = timed_upsert(viewer, link, provider, "invite-uid", "Review", 1);
    let template = upsert.occurrences[0].clone();
    let occurrence = |from_now: Duration, is_cancelled: bool| {
        let starts_at = Utc::now().trunc_subsecs(0) + from_now;
        CalendarOccurrence {
            occurrence_key: starts_at.to_rfc3339(),
            time: EventTime::Timed {
                starts_at,
                ends_at: starts_at + Duration::hours(1),
                time_zone: Some("UTC".to_string()),
            },
            is_cancelled,
            ..template.clone()
        }
    };
    upsert.occurrences = vec![
        occurrence(Duration::days(-7), true),
        occurrence(Duration::days(-2), false),
        occurrence(Duration::days(2), true),
        occurrence(Duration::days(9), false),
        occurrence(Duration::minutes(-30), false),
    ];
    let latest = upsert.occurrences[1].occurrence_key.clone();
    let upcoming = upsert.occurrences[3].occurrence_key.clone();
    let ongoing = upsert.occurrences[4].occurrence_key.clone();
    let resolver = CalendarInvitationResolver::new(PgCalendarRepository::new(pool.clone()));
    for (occurrences, expected, reason) in [
        (5, ongoing, "an occurrence in progress is the current one"),
        (4, upcoming, "a series skips cancelled and past occurrences"),
        (
            2,
            latest,
            "an ended series falls back to its latest live occurrence",
        ),
    ] {
        let mut upsert = upsert.clone();
        upsert.occurrences.truncate(occurrences);
        repo.upsert_event_fixture(upsert).await.unwrap();
        let result = resolver.resolve(viewer, &[identity(link)]).await.unwrap();
        assert!(
            matches!(&result[0], InvitationResolution::Resolved { occurrence, can_join: true, .. } if occurrence.occurrence_key == expected),
            "{reason}: {result:?}"
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn linked_inbox_reads_invitations_and_rsvp_target_agree_in_one_direction(pool: PgPool) {
    let viewer = "macro|linked-rsvp-primary@example.com";
    let child = "macro|linked-rsvp-child@example.com";
    insert_user(&pool, viewer).await;
    insert_user(&pool, child).await;
    let repo = PgCalendarRepository::new(pool.clone());

    let own_link = insert_link(&pool, viewer).await;
    let linked_link = insert_link(&pool, child).await;
    let unlinked_link = insert_link(&pool, child).await;

    let linked_event = event(&pool, &repo, child, linked_link).await;
    let own_event = event(&pool, &repo, viewer, own_link).await;
    let unlinked_event = event(&pool, &repo, child, unlinked_link).await;

    sqlx::query!(
        r#"
        INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
        VALUES ($1, $2, $3)
        "#,
        viewer,
        child,
        linked_link,
    )
    .execute(&pool)
    .await
    .unwrap();

    let linked_email = sqlx::query_scalar!(
        "SELECT email_address FROM email_links WHERE id = $1",
        linked_link
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let own_email = sqlx::query_scalar!(
        "SELECT email_address FROM email_links WHERE id = $1",
        own_link
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let unlinked_email = sqlx::query_scalar!(
        "SELECT email_address FROM email_links WHERE id = $1",
        unlinked_link
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let resolver = CalendarInvitationResolver::new(repo.clone());
    let resolved = resolver
        .resolve(viewer, &[identity(linked_link)])
        .await
        .unwrap();
    let InvitationResolution::Resolved {
        event: card_event,
        responding_email,
        can_respond,
        ..
    } = &resolved[0]
    else {
        panic!("expected resolved invitation, got {resolved:?}");
    };
    assert_eq!(card_event.id, linked_event);
    assert_eq!(responding_email, &linked_email);
    assert!(*can_respond);
    assert!(card_event.viewer_can.rsvp);
    assert!(
        card_event
            .attendees
            .iter()
            .any(|attendee| attendee.email == linked_email && attendee.is_self)
    );

    let starts_at = Utc.with_ymd_and_hms(2026, 7, 24, 0, 0, 0).unwrap();
    let ends_at = Utc.with_ymd_and_hms(2026, 7, 26, 0, 0, 0).unwrap();
    let listed = CalendarService::new(repo.clone())
        .list_occurrences(
            viewer,
            OccurrenceRange {
                starts_at,
                ends_at,
                start_date: starts_at.date_naive(),
                end_date: ends_at.date_naive(),
            },
            None,
            100,
        )
        .await
        .unwrap()
        .into_iter()
        .map(OccurrenceListing::into_occurrence_event)
        .find(|(event, _)| event.id == linked_event)
        .expect("linked copy is listed for primary user")
        .0;
    assert_eq!(listed.viewer_can.rsvp, card_event.viewer_can.rsvp);
    assert!(
        listed
            .attendees
            .iter()
            .any(|attendee| attendee.email == linked_email && attendee.is_self)
    );

    let target = repo
        .get_event_mutation_target(viewer, linked_event, None)
        .await
        .unwrap()
        .expect("primary user addresses linked copy");
    let actor = target
        .actor
        .as_ref()
        .expect("target carries acting inboxes");
    assert!(
        actor.matches(responding_email),
        "invitation's responding_email matches the linked acting inbox"
    );
    assert_eq!(
        actor
            .inbox(linked_link)
            .map(|inbox| (inbox.email.as_str(), inbox.ownership)),
        Some((
            linked_email.as_str(),
            calendar_events_core::models::InboxOwnership::Linked
        ))
    );
    assert!(
        !actor.matches(&unlinked_email),
        "an unlinked sibling inbox cannot act"
    );
    assert!(
        repo.get_event_mutation_target(viewer, unlinked_event, None)
            .await
            .unwrap()
            .is_none()
    );

    // Reverse direction: child_macro_id cannot see or act as primary_macro_id's inbox.
    assert!(
        repo.get_event_mutation_target(child, own_event, None)
            .await
            .unwrap()
            .is_none()
    );
    let child_target = repo
        .get_event_mutation_target(child, linked_event, None)
        .await
        .unwrap()
        .expect("child addresses its own copy");
    assert!(
        !child_target
            .actor
            .as_ref()
            .is_some_and(|actor| actor.matches(&own_email)),
        "child account cannot answer as primary account's inbox"
    );

    // End-to-end RSVP mutation and OpenTelemetry span verification against Postgres.
    use calendar_events_core::ics::EventSnapshot;
    use calendar_events_core::models::{
        CalendarAttendeeInput, CalendarEventDraft, CalendarEventPatch, ProviderCalendarTarget,
    };
    use calendar_events_core::mutations::{CalendarMutationServiceImpl, NoopMacroEventBroker};
    use calendar_events_core::ports::{
        CalendarAccessTokenProvider, CalendarMutationError, CalendarMutationProvider,
        CalendarMutationService, CalendarProviderError, CalendarRefreshNotifier, CalendarRsvpScope,
        CalendarTokenError, CalendarUpdateScope, ProviderImportOutcome,
        ProviderInstanceUpdateOutcome, ProviderInviteOutcome, ProviderRsvpOutcome,
        ProviderSeriesMutationOutcome,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct RecordingRsvpProvider {
        actors: Arc<Mutex<Vec<Vec<String>>>>,
    }

    impl CalendarMutationProvider for RecordingRsvpProvider {
        async fn create_event(
            &self,
            _: &str,
            _: &ProviderCalendarTarget,
            _: &CalendarEventDraft,
        ) -> Result<CalendarEventUpsert, CalendarProviderError> {
            unreachable!()
        }
        async fn update_event(
            &self,
            _: &str,
            _: &ProviderCalendarTarget,
            _: &str,
            _: &CalendarEventPatch,
        ) -> Result<Option<CalendarEventUpsert>, CalendarProviderError> {
            unreachable!()
        }
        async fn update_event_instance(
            &self,
            _: &str,
            _: &ProviderCalendarTarget,
            _: &str,
            _: &str,
            _: &CalendarEventPatch,
        ) -> Result<ProviderInstanceUpdateOutcome, CalendarProviderError> {
            unreachable!()
        }
        async fn refresh_event(
            &self,
            _: &str,
            _: &ProviderCalendarTarget,
            _: &str,
        ) -> Result<Option<CalendarEventUpsert>, CalendarProviderError> {
            unreachable!()
        }
        async fn delete_event(
            &self,
            _: &str,
            _: &ProviderCalendarTarget,
            _: &str,
        ) -> Result<(), CalendarProviderError> {
            unreachable!()
        }
        async fn delete_event_instance(
            &self,
            _: &str,
            _: &ProviderCalendarTarget,
            _: &str,
            _: &str,
        ) -> Result<ProviderSeriesMutationOutcome, CalendarProviderError> {
            unreachable!()
        }
        async fn truncate_recurring_event(
            &self,
            _: &str,
            _: &ProviderCalendarTarget,
            _: &str,
            _: &str,
        ) -> Result<ProviderSeriesMutationOutcome, CalendarProviderError> {
            unreachable!()
        }
        async fn rsvp_event(
            &self,
            _: &str,
            target: &ProviderCalendarTarget,
            _: &str,
            _: Option<&str>,
            actor: &ActorInboxes,
            response: AttendeeResponseStatus,
            _: &CalendarRsvpScope,
        ) -> Result<ProviderRsvpOutcome, CalendarProviderError> {
            let addresses: Vec<String> = actor.iter().map(str::to_string).collect();
            self.actors.lock().unwrap().push(addresses.clone());
            let mut echo = timed_upsert(
                &target.owner_id,
                target.email_link_id,
                (target.account_id, target.calendar_id),
                "invite-uid",
                "Review",
                2,
            );
            echo.event.is_read_only = false;
            echo.event.recurrence_lines.clear();
            echo.occurrences.truncate(1);
            echo.event.attendees[0].email = addresses[0].clone();
            echo.event.attendees[0].response_status = response;
            Ok(ProviderRsvpOutcome::Applied(Box::new(echo)))
        }
        async fn add_attendees(
            &self,
            _: &str,
            _: &ProviderCalendarTarget,
            _: &str,
            _: &ActorInboxes,
            _: &[CalendarAttendeeInput],
            _: &CalendarUpdateScope,
        ) -> Result<ProviderInviteOutcome, CalendarProviderError> {
            unreachable!()
        }
        async fn import_event(
            &self,
            _: &str,
            _: &ProviderCalendarTarget,
            _: &EventSnapshot,
        ) -> Result<ProviderImportOutcome, CalendarProviderError> {
            unreachable!()
        }
        async fn stop_watch_channel(
            &self,
            _: &str,
            _: Uuid,
            _: &str,
            _: &str,
        ) -> Result<(), CalendarProviderError> {
            unreachable!()
        }
    }

    #[derive(Clone)]
    struct FixedTokens;
    impl CalendarAccessTokenProvider for FixedTokens {
        async fn fetch_access_token(
            &self,
            _: &CalendarLinkTokenIdentity,
        ) -> Result<String, CalendarTokenError> {
            Ok("token".to_string())
        }
    }

    #[derive(Clone)]
    struct SilentRefresh;
    impl CalendarRefreshNotifier for SilentRefresh {
        async fn calendar_changed(&self, _: &str, _: Uuid, _: bool) {}
        async fn join_request_answered(&self, _: &str, _: Uuid) {}
    }

    let provider = RecordingRsvpProvider::default();
    let mutations = CalendarMutationServiceImpl::new(
        repo.clone(),
        provider.clone(),
        FixedTokens,
        NoopMacroEventBroker,
        SilentRefresh,
    );

    let linked_span = crate::test_spans::recorded_span("calendar.respond_to_event", async {
        let updated = mutations
            .respond_to_event(
                viewer,
                linked_event,
                None,
                AttendeeResponseStatus::Accepted,
                CalendarRsvpScope::All,
                Some(responding_email.clone()),
            )
            .await
            .unwrap();
        assert!(updated.viewer_can.rsvp);
        assert!(updated.attendees.iter().any(|attendee| {
            attendee.email == linked_email
                && attendee.is_self
                && attendee.response_status == AttendeeResponseStatus::Accepted
        }));
    })
    .await;
    assert_eq!(
        provider.actors.lock().unwrap().as_slice(),
        [vec![linked_email.clone()]]
    );
    assert_eq!(
        crate::test_spans::attribute(&linked_span, "responding_inbox"),
        "linked"
    );
    assert_eq!(
        crate::test_spans::attribute(&linked_span, "responding_link_id"),
        linked_link.to_string()
    );
    assert_eq!(
        crate::test_spans::attribute(&linked_span, "outcome"),
        "applied"
    );
    assert!(
        !linked_span
            .attributes
            .iter()
            .any(|kv| kv.value.to_string().contains('@')),
        "RSVP span attributes must carry only opaque ids and fixed labels: {:?}",
        linked_span.attributes
    );

    let refused_span = crate::test_spans::recorded_span("calendar.respond_to_event", async {
        let error = mutations
            .respond_to_event(
                viewer,
                linked_event,
                None,
                AttendeeResponseStatus::Accepted,
                CalendarRsvpScope::All,
                Some(unlinked_email.clone()),
            )
            .await
            .unwrap_err();
        assert!(matches!(error, CalendarMutationError::NotAttendee));
    })
    .await;
    assert_eq!(
        crate::test_spans::attribute(&refused_span, "outcome"),
        "not_attendee"
    );
    assert_eq!(
        provider.actors.lock().unwrap().len(),
        1,
        "refused unlinked address never reaches the provider"
    );

    let own_span = crate::test_spans::recorded_span("calendar.respond_to_event", async {
        mutations
            .respond_to_event(
                viewer,
                own_event,
                None,
                AttendeeResponseStatus::Declined,
                CalendarRsvpScope::All,
                None,
            )
            .await
            .unwrap();
    })
    .await;
    assert_eq!(
        crate::test_spans::attribute(&own_span, "responding_inbox"),
        "own"
    );
    assert_eq!(
        crate::test_spans::attribute(&own_span, "responding_link_id"),
        own_link.to_string()
    );
}
