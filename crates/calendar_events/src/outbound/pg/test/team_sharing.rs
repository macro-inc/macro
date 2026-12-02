use super::*;
use crate::domain::team::{
    AvailabilityCalendar, CalendarTeamRepository, TeamCalendarCoverage, TeamCalendarSharing,
};
use crate::outbound::pg_team::PgCalendarTeamRepository;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn routine_sync_keeps_verified_coverage_without_admitting_failed_or_stale_snapshots(
    pool: PgPool,
) {
    let viewer = "macro|sync-viewer@example.com";
    let owner = "macro|sync-owner@example.com";
    insert_team(&pool, viewer, &[viewer, owner]).await;
    let link = insert_link(&pool, owner).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let (account, calendar) = provider_ids(&repo, link).await;
    repo.upsert_event_fixture(timed_upsert(
        owner,
        link,
        (account, calendar),
        "routine-sync",
        "Existing meeting",
        1,
    ))
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE calendars SET synced_at=now(),materialized_starts_at='2026-07-01',materialized_ends_at='2026-08-01',materialized_start_date='2026-07-01',materialized_end_date='2026-08-01' WHERE account_id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE calendars SET snapshot_normalization_version=1 WHERE account_id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE calendar_accounts SET sync_status='ready',last_synced_at=now() WHERE id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    let team = PgCalendarTeamRepository::new(pool.clone());
    let ready_revision = team.projection_revision(viewer).await.unwrap();

    for (case, status, stale, account_error, calendar_error, verified, expected) in [
        (
            "routine refresh",
            "syncing",
            false,
            None,
            None,
            1,
            TeamCalendarCoverage::Ready,
        ),
        (
            "stale authorization",
            "syncing",
            true,
            None,
            None,
            1,
            TeamCalendarCoverage::Unavailable,
        ),
        (
            "account failure",
            "syncing",
            false,
            Some("provider failure"),
            None,
            1,
            TeamCalendarCoverage::Unavailable,
        ),
        (
            "calendar failure",
            "syncing",
            false,
            None,
            Some("calendar failure"),
            1,
            TeamCalendarCoverage::Unavailable,
        ),
        (
            "unverified snapshot",
            "syncing",
            false,
            None,
            None,
            0,
            TeamCalendarCoverage::Unavailable,
        ),
        (
            "failed account status",
            "error",
            false,
            None,
            None,
            1,
            TeamCalendarCoverage::Unavailable,
        ),
    ] {
        sqlx::query!(
            "UPDATE calendar_accounts SET sync_status=$2,last_synced_at=CASE WHEN $3 THEN now()-interval '16 minutes' ELSE now() END,last_sync_error=$4 WHERE id=$1",
            account,
            status,
            stale,
            account_error,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            "UPDATE calendars SET last_sync_error=$2,snapshot_normalization_version=$3 WHERE id=$1",
            calendar,
            calendar_error,
            verified,
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            team.members(viewer, false, &july_2026_range())
                .await
                .unwrap()[0]
                .coverage,
            expected,
            "{case}"
        );
        let sources = team
            .sources(viewer, july_2026_range(), &[owner.to_owned()], None, 100)
            .await
            .unwrap();
        if expected == TeamCalendarCoverage::Ready {
            assert_eq!(sources.len(), 2, "{case}");
            assert_eq!(
                ready_revision,
                team.projection_revision(viewer).await.unwrap(),
                "entering a routine refresh must not invalidate an unchanged snapshot's cursor"
            );
        } else {
            assert!(sources.is_empty(), "{case}");
        }
    }

    // Exercise the real failure/retry lifecycle. A retained, recent certificate
    // must not reopen known-failed coverage merely because its retry starts.
    let grant = repo
        .apply_google_grant(
            link,
            complete_grant(),
            CalendarGrantIntent::CalendarRequested,
        )
        .await
        .unwrap();
    let job = grant
        .jobs
        .iter()
        .find(|job| job.kind == CalendarBackfillKind::GoogleCalendar)
        .unwrap();
    let key = CalendarBackfillJobKey {
        job_id: job.id,
        email_link_id: link,
    };
    let CalendarBackfillClaim::Claimed { lease_token, .. } =
        repo.claim_google_backfill(key).await.unwrap()
    else {
        panic!("the calendar job should be claimable");
    };
    repo.fail_google_backfill(
        key,
        lease_token,
        CalendarBackfillFailureDisposition::Retry,
        "provider normalization failed",
    )
    .await
    .unwrap();
    let CalendarBackfillClaim::Claimed { lease_token, .. } =
        repo.claim_google_backfill(key).await.unwrap()
    else {
        panic!("the failed calendar job should be retryable");
    };
    repo.mark_google_account_syncing(key, lease_token)
        .await
        .unwrap();
    let retry = sqlx::query!(
        "SELECT sync_status,last_sync_error,last_synced_at FROM calendar_accounts WHERE id=$1",
        account,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(retry.sync_status, "syncing");
    assert_eq!(
        retry.last_sync_error.as_deref(),
        Some("provider normalization failed")
    );
    assert!(retry.last_synced_at.is_some());
    assert_eq!(
        team.members(viewer, false, &july_2026_range())
            .await
            .unwrap()[0]
            .coverage,
        TeamCalendarCoverage::Unavailable,
        "starting a retry does not clear the previously observed failure"
    );
    assert!(
        team.sources(viewer, july_2026_range(), &[owner.to_owned()], None, 100)
            .await
            .unwrap()
            .is_empty()
    );
    repo.commit_google_calendar_sync(
        key,
        lease_token,
        account,
        GoogleCalendarSyncSnapshot {
            calendar_id: calendar,
            next_sync_token: "recovered-token".to_owned(),
            observed_provider_event_ids: None,
            materialized_range: None,
            cancelled_provider_event_ids: vec![],
        },
        0,
    )
    .await
    .unwrap();
    assert_eq!(
        team.members(viewer, false, &july_2026_range())
            .await
            .unwrap()[0]
            .coverage,
        TeamCalendarCoverage::Unavailable,
        "a recovered calendar alone does not establish whole-account success"
    );
    repo.complete_google_backfill(key, lease_token)
        .await
        .unwrap();
    assert_eq!(
        team.members(viewer, false, &july_2026_range())
            .await
            .unwrap()[0]
            .coverage,
        TeamCalendarCoverage::Ready
    );
    assert_eq!(
        team.sources(viewer, july_2026_range(), &[owner.to_owned()], None, 100)
            .await
            .unwrap()
            .len(),
        2,
        "only successful account completion restores source eligibility"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_sources_require_current_membership_and_verified_source_entitlement(pool: PgPool) {
    let viewer = "macro|team-viewer@example.com";
    let owner = "macro|team-owner@example.com";
    let outsider = "macro|outsider@example.com";
    let team_id = insert_team(&pool, viewer, &[viewer, owner]).await;
    insert_user(&pool, outsider).await;
    let link = insert_link(&pool, owner).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let (account, primary) = provider_ids(&repo, link).await;
    let secondary = repo
        .upsert_calendar_fixture(
            account,
            ProviderCalendar {
                provider_calendar_id: "subscribed".into(),
                name: "Coworker".into(),
                description: None,
                time_zone: Some("America/New_York".into()),
                color: None,
                access_role: Some("reader".into()),
                is_primary: false,
                is_selected: true,
                default_reminders: vec![],
            },
        )
        .await
        .unwrap();
    // The entity's primary content is deliberately richer than the secondary
    // copy. A source read must never attach that content to the reader source.
    let first = timed_upsert(
        owner,
        link,
        (account, primary),
        "same-meeting",
        "Primary secret",
        1,
    );
    repo.upsert_event_fixture(first).await.unwrap();
    let mut other = timed_upsert(
        owner,
        link,
        (account, secondary),
        "same-meeting",
        "Reader-visible title",
        2,
    );
    other.event.conference_url = Some("https://reader.example.com".into());
    let source = other.source.details_mut();
    source.observed_access_role = Some("reader".to_owned());
    repo.upsert_event_fixture(other).await.unwrap();
    sqlx::query!(
        "UPDATE calendars SET synced_at=now(),materialized_starts_at='2026-07-01',materialized_ends_at='2026-08-01',materialized_start_date='2026-07-01',materialized_end_date='2026-08-01' WHERE account_id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE calendar_accounts SET sync_status='ready',last_synced_at=now() WHERE id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE calendars SET snapshot_normalization_version=1 WHERE account_id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    let team = PgCalendarTeamRepository::new(pool.clone());
    assert_eq!(
        team.sharing(owner).await.unwrap(),
        TeamCalendarSharing::BusyOnly
    );
    let owners = [owner.to_owned()];
    assert_eq!(
        team.members(viewer, false, &july_2026_range())
            .await
            .unwrap()[0]
            .coverage,
        TeamCalendarCoverage::Ready
    );
    let pending_link = insert_link(&pool, owner).await;
    let pending_account = repo.upsert_google_account(pending_link).await.unwrap();
    assert_eq!(
        team.members(viewer, false, &july_2026_range())
            .await
            .unwrap()[0]
            .coverage,
        TeamCalendarCoverage::Unavailable,
        "a newly connected account without discovered calendars prevents a complete availability claim"
    );
    sqlx::query!(
        "UPDATE calendar_accounts SET sync_status='disabled' WHERE id=$1",
        pending_account
    )
    .execute(&pool)
    .await
    .unwrap();
    let rows = team
        .sources(viewer, july_2026_range(), &owners, None, 100)
        .await
        .unwrap();
    assert_eq!(rows.len(), 4, "all synced source calendars are included");
    sqlx::query!(
        "UPDATE calendars SET snapshot_normalization_version=0 WHERE account_id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        team.sources(viewer, july_2026_range(), &owners, None, 100)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        team.members(viewer, false, &july_2026_range())
            .await
            .unwrap()[0]
            .coverage,
        TeamCalendarCoverage::Unavailable
    );
    sqlx::query!(
        "UPDATE calendars SET snapshot_normalization_version=1 WHERE account_id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    let subscribed = rows
        .iter()
        .find(|row| row.calendar_id == secondary)
        .unwrap();
    assert_eq!(subscribed.event.title, "Reader-visible title");
    assert_eq!(
        subscribed.event.conference_url.as_deref(),
        Some("https://reader.example.com")
    );
    assert!(
        subscribed.contributes_to_availability,
        "a calendar the owner never chose for counts, as booking links count it"
    );
    assert!(
        team.sources(outsider, july_2026_range(), &owners, None, 100)
            .await
            .unwrap()
            .is_empty()
    );
    // A detected entitlement change hides the old source snapshot immediately.
    let initial_revision = team.projection_revision(viewer).await.unwrap();
    sqlx::query!(
        "UPDATE calendars SET access_role='freeBusyReader' WHERE id=$1",
        secondary
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        team.sources(viewer, july_2026_range(), &owners, None, 100)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_ne!(
        initial_revision,
        team.projection_revision(viewer).await.unwrap()
    );
    assert_eq!(
        team.members(viewer, false, &july_2026_range())
            .await
            .unwrap()[0]
            .coverage,
        TeamCalendarCoverage::Unavailable
    );
    team.set_sharing(owner, TeamCalendarSharing::None)
        .await
        .unwrap();
    assert!(
        team.sources(viewer, july_2026_range(), &owners, None, 100)
            .await
            .unwrap()
            .is_empty()
    );
    team.set_sharing(owner, TeamCalendarSharing::All)
        .await
        .unwrap();
    sqlx::query!("DELETE FROM team_user WHERE user_id=$1", owner)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        team.sources(viewer, july_2026_range(), &owners, None, 100)
            .await
            .unwrap()
            .is_empty(),
        "membership revocation removes every source immediately"
    );
    sqlx::query!(
        "INSERT INTO team_user(user_id,team_id,team_role) VALUES($1,$2,'member')",
        owner,
        team_id
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE calendar_accounts SET last_sync_error='provider failure' WHERE id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        team.sources(viewer, july_2026_range(), &owners, None, 100)
            .await
            .unwrap()
            .is_empty(),
        "known provider failures cannot keep resharing old snapshots"
    );
    sqlx::query!("UPDATE calendar_accounts SET last_sync_error=NULL,last_synced_at=now()-interval '16 minutes' WHERE id=$1", account).execute(&pool).await.unwrap();
    assert!(
        team.sources(viewer, july_2026_range(), &owners, None, 100)
            .await
            .unwrap()
            .is_empty(),
        "stale source authorization fails closed"
    );
    assert!(
        !team
            .set_availability_calendar(outsider, primary, true)
            .await
            .unwrap()
    );
    let visible = repo.list_visible_calendars(owner).await.unwrap();
    let contributes = |calendars: &[VisibleCalendar], id: Uuid| {
        calendars
            .iter()
            .find(|calendar| calendar.id == id)
            .unwrap()
            .contributes_to_availability
    };
    assert!(
        contributes(&visible, primary) && contributes(&visible, secondary),
        "every calendar counts until the owner turns it off"
    );
    let listed = |calendars: &[AvailabilityCalendar], id: Uuid| {
        calendars
            .iter()
            .find(|calendar| calendar.calendar_id == id)
            .unwrap()
            .contributes_to_availability
    };
    let settings = team.availability_calendars(owner).await.unwrap();
    assert!(listed(&settings, primary) && listed(&settings, secondary));
    assert!(
        team.set_availability_calendar(owner, secondary, false)
            .await
            .unwrap()
    );
    assert!(!listed(
        &team.availability_calendars(owner).await.unwrap(),
        secondary
    ));
    assert!(
        !contributes(
            &repo.list_visible_calendars(owner).await.unwrap(),
            secondary
        ),
        "the setting reaches the calendar list"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_sources_follow_direct_delegation_without_recursive_resharing(pool: PgPool) {
    let viewer = "macro|delegation-viewer@example.com";
    let sharer = "macro|delegation-sharer@example.com";
    let account_owner = "macro|delegation-owner@example.com";
    insert_team(&pool, viewer, &[viewer, sharer]).await;
    insert_user(&pool, account_owner).await;
    let link = insert_link(&pool, account_owner).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let (account, calendar) = provider_ids(&repo, link).await;
    repo.upsert_event_fixture(timed_upsert(
        account_owner,
        link,
        (account, calendar),
        "directly-delegated-meeting",
        "Visible through a direct account link",
        1,
    ))
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE calendar_accounts SET sync_status='ready',last_synced_at=now() WHERE id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!("UPDATE calendars SET synced_at=now() WHERE id=$1", calendar)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE calendars SET snapshot_normalization_version=1 WHERE account_id=$1",
        account
    )
    .execute(&pool)
    .await
    .unwrap();
    let team = PgCalendarTeamRepository::new(pool.clone());
    let owners = [sharer.to_owned()];
    assert!(
        team.sources(viewer, july_2026_range(), &owners, None, 100)
            .await
            .unwrap()
            .is_empty(),
        "team membership alone does not create access to another user's sources"
    );
    sqlx::query!(
        "INSERT INTO macro_user_links(primary_macro_id,child_macro_id,link_id) VALUES($1,$2,$3)",
        sharer,
        account_owner,
        link
    )
    .execute(&pool)
    .await
    .unwrap();
    let revision = team.projection_revision(viewer).await.unwrap();
    let rows = team
        .sources(viewer, july_2026_range(), &owners, None, 100)
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.shared_by == sharer));
    assert!(
        rows.iter().all(|row| row.contributes_to_availability),
        "a delegated inbox counts until the delegate turns it off, as booking links count it"
    );
    assert!(
        team.sources(
            viewer,
            july_2026_range(),
            &[account_owner.to_owned()],
            None,
            100,
        )
        .await
        .unwrap()
        .is_empty(),
        "a directly linked source does not add its owner to the viewer's team"
    );
    sqlx::query!(
        "DELETE FROM macro_user_links WHERE primary_macro_id=$1 AND link_id=$2",
        sharer,
        link
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_ne!(revision, team.projection_revision(viewer).await.unwrap());
    assert!(
        team.sources(viewer, july_2026_range(), &owners, None, 100)
            .await
            .unwrap()
            .is_empty(),
        "revoking the direct link removes every team projection from that link"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn crm_meeting_waits_for_source_certification_then_requires_team_details(pool: PgPool) {
    use crate::domain::team::crm::{SharedCalendarMeetingSource, SharedMeetingRead};

    let owner = "macro|crm-calendar-owner@example.com";
    let viewer = "macro|crm-calendar-viewer@example.com";
    let team_id = insert_team(&pool, viewer, &[viewer, owner]).await;
    let outsider = "macro|crm-calendar-outsider@example.com";
    let foreign_team = insert_team(&pool, outsider, &[outsider]).await;
    let link = insert_link(&pool, owner).await;
    let repo = PgCalendarRepository::new(pool.clone());
    let (account, calendar) = provider_ids(&repo, link).await;
    let meeting = timed_upsert(
        owner,
        link,
        (account, calendar),
        "crm-calendar",
        "Shared",
        1,
    );
    let event_id = meeting.event.id;
    repo.upsert_event_fixture(meeting).await.unwrap();
    let team = PgCalendarTeamRepository::new(pool.clone());
    assert_eq!(
        team.meeting_for_crm(event_id, owner, team_id)
            .await
            .unwrap(),
        SharedMeetingRead::Denied
    );
    sqlx::query("INSERT INTO calendar_team_sharing(user_id,sharing) VALUES ($1,'all')")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        team.meeting_for_crm(event_id, owner, team_id)
            .await
            .unwrap(),
        SharedMeetingRead::Pending
    );
    sqlx::query("UPDATE calendars SET synced_at=now() WHERE id=$1")
        .bind(calendar)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE calendar_accounts SET sync_status='ready',last_synced_at=now() WHERE id=$1",
    )
    .bind(account)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE calendars SET snapshot_normalization_version=1 WHERE id=$1")
        .bind(calendar)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        team.meeting_for_crm(event_id, owner, team_id)
            .await
            .unwrap(),
        SharedMeetingRead::Ready {
            meeting_uid: "crm-calendar".into(),
            attendee_emails: vec!["guest@example.com".into()],
        }
    );
    let mut activity_transaction = pool.begin().await.unwrap();
    assert!(matches!(
        team.read_shared_meeting(&mut activity_transaction, event_id, owner, team_id)
            .await
            .unwrap(),
        SharedMeetingRead::Ready { .. }
    ));
    let mut revocation = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL lock_timeout = '100ms'")
        .execute(&mut *revocation)
        .await
        .unwrap();
    let error = sqlx::query("UPDATE calendar_team_sharing SET sharing = 'none' WHERE user_id = $1")
        .bind(owner)
        .execute(&mut *revocation)
        .await
        .expect_err("source authorization must remain locked through the activity write");
    assert_eq!(
        error
            .as_database_error()
            .and_then(|error| error.code())
            .as_deref(),
        Some("55P03")
    );
    revocation.rollback().await.unwrap();
    activity_transaction.commit().await.unwrap();
    sqlx::query("UPDATE calendar_accounts SET sync_status='disabled' WHERE id=$1")
        .bind(account)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        team.meeting_for_crm(event_id, owner, team_id)
            .await
            .unwrap(),
        SharedMeetingRead::Denied
    );
    sqlx::query("UPDATE calendar_accounts SET sync_status='ready' WHERE id=$1")
        .bind(account)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        team.meeting_for_crm(event_id, owner, foreign_team)
            .await
            .unwrap(),
        SharedMeetingRead::Denied
    );
    sqlx::query("UPDATE calendar_event_sources SET provider_access_role=NULL WHERE event_id=$1")
        .bind(event_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        team.meeting_for_crm(event_id, owner, team_id)
            .await
            .unwrap(),
        SharedMeetingRead::Denied
    );
    sqlx::query("UPDATE calendar_team_sharing SET sharing='busy_only' WHERE user_id=$1")
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        team.meeting_for_crm(event_id, owner, team_id)
            .await
            .unwrap(),
        SharedMeetingRead::Denied
    );
}
