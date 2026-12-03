//! Logged emails, notes and meetings: each becomes one CRM note filed under
//! its contacts and companies, once, however often the import runs.

use import_hubspot::domain::{Activity, ActivityBody, ActivityDetail};

use super::*;
use crate::domain::ports::ImportRollout;

/// A rollout with HubSpot's logged activities on.
struct ActivitiesOn;

#[async_trait]
impl ImportRollout for ActivitiesOn {
    async fn enabled_for(&self, _: &MacroUserIdStr<'static>, source: ImportSource) -> bool {
        source.rollout_flag().is_none()
    }
    async fn hubspot_activities(&self, _: &MacroUserIdStr<'static>) -> bool {
        true
    }
}

/// One email, one note and one meeting, each filed under contact 20 and
/// deal 30 of [`portal`].
fn logged() -> Vec<Activity> {
    vec![
        Activity {
            id: id("9001"),
            detail: ActivityDetail::Email {
                subject: Some("Renewal terms".into()),
                direction: Some("EMAIL".into()),
                from: Some("owner@example.com".into()),
                to: vec!["ada@acme.example".into()],
            },
            body: Some(ActivityBody::Text("Hi Ada,\n\nTerms attached.".into())),
            occurred: Some("2026-03-04T15:00:00.000Z".into()),
            logged: Some("2026-03-04T15:02:11.000Z".into()),
            owner: Some(id("1")),
            attachments: 0,
            // Contact 23 shares 20's address: one CRM contact, one link.
            contacts: vec![id("20"), id("23")],
            companies: vec![id("10")],
            deals: vec![id("30")],
        },
        Activity {
            id: id("9101"),
            detail: ActivityDetail::Note,
            body: Some(ActivityBody::Html(
                "<p>Wants annual billing.</p><p>Call back in May.</p>".into(),
            )),
            occurred: Some("2026-02-01T10:00:00.000Z".into()),
            logged: None,
            owner: None,
            attachments: 0,
            contacts: vec![id("20")],
            companies: vec![],
            deals: vec![id("30")],
        },
        Activity {
            id: id("9201"),
            detail: ActivityDetail::Meeting {
                title: Some("Kickoff".into()),
                internal_notes: Some("<p>Budget holder was absent.</p>".into()),
                start: Some("2026-04-10T14:00:00.000Z".into()),
                end: Some("2026-04-10T14:45:00.000Z".into()),
                location: Some("Video call".into()),
                outcome: Some("COMPLETED".into()),
            },
            body: Some(ActivityBody::Html("<p>Agenda: scope and dates.</p>".into())),
            occurred: Some("2026-04-10T14:00:00.000Z".into()),
            logged: None,
            owner: None,
            attachments: 0,
            contacts: vec![id("20")],
            companies: vec![],
            deals: vec![id("30")],
        },
    ]
}

/// Plan and present a HubSpot import that reads `activities`.
async fn plan_activities(
    pool: &PgPool,
    inventory: Inventory,
    activities: Vec<Activity>,
    crm: Arc<Crm>,
    owner: &MacroUserIdStr<'static>,
) -> Planned {
    let tracker = TaskTracker::new();
    let service = service(
        pool,
        Writer::default(),
        CancellationToken::new(),
        tracker.clone(),
    )
    .with_hubspot(Arc::new(Reader(inventory, activities)))
    .with_crm_writer(crm)
    .with_import_rollout(Arc::new(ActivitiesOn));
    let planned = service
        .prepare_workspace_import(owner, ImportSource::Hubspot, None, Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(pool, &service, owner).await;
    Planned {
        service,
        tracker,
        review,
    }
}

/// Plan, present, approve and finish one import with its activities.
async fn import_activities(
    pool: &PgPool,
    inventory: Inventory,
    crm: Arc<Crm>,
    owner: &MacroUserIdStr<'static>,
) -> NotionImportReport {
    let planned = plan_activities(pool, inventory, logged(), crm, owner).await;
    finish(planned, owner, NotionWriteChoices::default()).await
}

fn note_named(crm: &Crm, name: &str) -> (Uuid, NewCrmNote) {
    let notes = crm.notes.lock().unwrap();
    notes
        .iter()
        .find(|(_, note)| note.name == name)
        .unwrap_or_else(|| panic!("no note {name} in {notes:?}"))
        .clone()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_first_approved_run_writes_three_linked_notes_and_the_second_adds_none(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-activity", team).await;
    let crm = crm_for(team, &[&owner]);
    let inventory = portal("hubspot-activity@example.com");

    let report = import_activities(&pool, inventory.clone(), crm.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.hubspot.as_ref().unwrap().activities, 3);

    let acme = crm
        .companies
        .lock()
        .unwrap()
        .iter()
        .find(|(_, name, _)| name == "Acme")
        .unwrap()
        .0;
    let ada = crm
        .contacts
        .lock()
        .unwrap()
        .iter()
        .find(|(_, contact)| contact.emails == ["ada@acme.example"])
        .unwrap()
        .0;
    assert_eq!(crm.notes.lock().unwrap().len(), 3);

    // The email: labelled, dated when it was sent, filed under its contact
    // (two HubSpot contacts on one address are one link) and its company,
    // and naming its deal and where it came from.
    let (email_id, email) = note_named(&crm, "HubSpot email: Renewal terms");
    assert_eq!(email.contacts, [ada]);
    assert_eq!(email.companies, [acme]);
    assert_eq!(
        email.occurred,
        Some("2026-03-04T15:00:00Z".parse().unwrap())
    );
    assert_eq!(
        email.markdown,
        "**HubSpot email** · 4 Mar 2026, 15:00 UTC\n\
         \n\
         - Logged by: HUBSPOT-ACTIVITY@EXAMPLE.COM\n\
         - From: owner@example.com\n\
         - To: ada@acme.example\n\
         - Direction: Sent\n\
         - Deals: [Deal 30](https://app.hubspot.com/contacts/248109388/record/0-3/30)\n\
         - Source: HubSpot email 9001, portal 248109388\n\
         \n\
         ---\n\
         \n\
         Hi Ada,\n\
         \n\
         Terms attached.\n"
    );
    // Its id is fixed by the team, the portal, the activity type and its id.
    assert_eq!(
        email_id,
        Uuid::new_v5(&team, b"hubspot:248109388:email:9001")
    );

    let (note_id, note) = note_named(&crm, "HubSpot note: Wants annual billing.");
    assert_eq!(note.contacts, [ada]);
    assert_eq!(note.companies, Vec::<Uuid>::new());
    assert_eq!(
        note.markdown,
        "**HubSpot note** · 1 Feb 2026, 10:00 UTC\n\
         \n\
         - Deals: [Deal 30](https://app.hubspot.com/contacts/248109388/record/0-3/30)\n\
         - Source: HubSpot note 9101, portal 248109388\n\
         \n\
         ---\n\
         \n\
         Wants annual billing.\n\
         \n\
         Call back in May.\n"
    );
    assert_eq!(note_id, Uuid::new_v5(&team, b"hubspot:248109388:note:9101"));

    // The meeting keeps its description and its internal notes.
    let (meeting_id, meeting) = note_named(&crm, "HubSpot meeting: Kickoff");
    assert_eq!(meeting.contacts, [ada]);
    assert_eq!(
        meeting.markdown,
        "**HubSpot meeting** · 10 Apr 2026, 14:00 UTC\n\
         \n\
         - Start: 10 Apr 2026, 14:00 UTC\n\
         - End: 10 Apr 2026, 14:45 UTC\n\
         - Location: Video call\n\
         - Outcome: completed\n\
         - Deals: [Deal 30](https://app.hubspot.com/contacts/248109388/record/0-3/30)\n\
         - Source: HubSpot meeting 9201, portal 248109388\n\
         \n\
         ---\n\
         \n\
         Agenda: scope and dates.\n\
         \n\
         ## Internal notes\n\
         \n\
         Budget holder was absent.\n"
    );
    assert_eq!(
        meeting_id,
        Uuid::new_v5(&team, b"hubspot:248109388:meeting:9201")
    );

    // Each ledger row is imported as its note.
    let repo = PgImportRepo::new(pool.clone()).for_source(ImportSource::Hubspot);
    for (key, id) in [
        ("email:9001", email_id),
        ("note:9101", note_id),
        ("meeting:9201", meeting_id),
    ] {
        let row = repo
            .get(&owner, row_id(&pool, &owner, key).await)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.status, ImportStatus::Imported, "{key}");
        assert_eq!(row.entity_id, Some(id.to_string()), "{key}");
        assert_eq!(row.entity_type.as_deref(), Some("crm_note"), "{key}");
    }
    let asked = crm.note_requests.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(asked, 3);

    // A second approved run finds every activity imported: it asks for no
    // note and makes none.
    let report = import_activities(&pool, inventory, crm.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(crm.notes.lock().unwrap().len(), 3);
    assert_eq!(
        crm.note_requests.load(std::sync::atomic::Ordering::SeqCst),
        asked
    );
    // The ledger still holds one imported row per activity.
    let rows = PgImportRepo::new(pool.clone())
        .list(&owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap();
    let activities: Vec<_> = rows
        .iter()
        .filter(|row| {
            matches!(
                row.kind,
                ImportKind::HubspotEmail | ImportKind::HubspotNote | ImportKind::HubspotMeeting
            )
        })
        .collect();
    assert_eq!(activities.len(), 3, "{activities:?}");
    assert!(
        activities
            .iter()
            .all(|row| row.status == ImportStatus::Imported),
        "{activities:?}"
    );
    // The rows keep what the write needs, but a caller of the ledger reads
    // no body or internal notes: the note is where those are read.
    let held = serde_json::to_string(&rows).unwrap();
    assert!(held.contains("Terms attached") && held.contains("Budget holder was absent"));
    let read = crate::domain::service::crm_workspace::without_note_text(rows);
    let read = serde_json::to_string(&read).unwrap();
    assert!(
        !read.contains("Terms attached") && !read.contains("Budget holder was absent"),
        "{read}"
    );
    assert!(read.contains("HubSpot email: Renewal terms"), "{read}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_note_saved_before_the_import_recorded_it_is_found_again_not_duplicated(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-activity-crash", team).await;
    let crm = crm_for(team, &[&owner]);
    // The note is saved, then the process stops before the ledger records it.
    crm.crash_after_create
        .lock()
        .unwrap()
        .insert("HubSpot note: Wants annual billing.".to_owned());
    let inventory = portal("hubspot-activity-crash@example.com");

    let report = import_activities(&pool, inventory.clone(), crm.clone(), &owner).await;
    assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
    let (saved, _) = note_named(&crm, "HubSpot note: Wants annual billing.");
    let unrecorded = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(&owner, row_id(&pool, &owner, "note:9101").await)
        .await
        .unwrap()
        .unwrap();
    assert_ne!(unrecorded.status, ImportStatus::Imported);

    let report = import_activities(&pool, inventory, crm.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    // Still one note per activity, and the row now points at the saved one.
    let notes = crm.notes.lock().unwrap().clone();
    assert_eq!(notes.len(), 3, "{notes:?}");
    let row = PgImportRepo::new(pool.clone())
        .for_source(ImportSource::Hubspot)
        .get(&owner, row_id(&pool, &owner, "note:9101").await)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.status, ImportStatus::Imported);
    assert_eq!(row.entity_id, Some(saved.to_string()));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammate_importing_the_same_portal_adds_no_second_note(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-activity-first", team).await;
    let second = teammate(&pool, "hubspot-activity-second", team).await;
    let crm = crm_for(team, &[&owner, &second]);
    let inventory = portal("hubspot-activity-first@example.com");

    import_activities(&pool, inventory.clone(), crm.clone(), &owner).await;
    let report = import_activities(&pool, inventory, crm.clone(), &second).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(crm.notes.lock().unwrap().len(), 3);
    assert_eq!(
        crm.note_requests.load(std::sync::atomic::Ordering::SeqCst),
        3
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn what_an_activity_loses_is_counted_and_named_in_its_note(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-activity-losses", team).await;
    let crm = crm_for(team, &[&owner]);
    let mut activities = logged();
    // The email has no body and two files; the meeting is also filed under a
    // contact HubSpot no longer lists.
    activities[0].body = None;
    activities[0].attachments = 2;
    activities[2].contacts.push(id("999"));
    // The note is longer than a note may be.
    activities[1].body = Some(ActivityBody::Html(format!("<p>{}</p>", "a".repeat(70_000))));
    let planned = plan_activities(
        &pool,
        portal("hubspot-activity-losses@example.com"),
        activities,
        crm.clone(),
        &owner,
    )
    .await;
    // The owner leaves contact 21 in and the note's only contact out.
    let choices = NotionWriteChoices {
        excluded: vec![
            row_id(&pool, &owner, "contact:20").await,
            row_id(&pool, &owner, "contact:23").await,
        ],
        ..NotionWriteChoices::default()
    };
    let report = finish(planned, &owner, choices).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let count = |loss: CrmLoss| {
        report
            .hubspot
            .as_ref()
            .unwrap()
            .losses
            .iter()
            .find(|counted| counted.loss == loss)
            .map_or(0, |counted| counted.count)
    };
    assert_eq!(count(CrmLoss::ActivityWithoutBody), 1);
    assert_eq!(count(CrmLoss::ActivityAttachments), 1);
    assert_eq!(count(CrmLoss::ActivityBodyShortened), 1);
    // Counted for the contact HubSpot no longer lists; one the owner left
    // out is named in the note only.
    assert_eq!(count(CrmLoss::ActivityUnresolvedLinks), 1);

    let (_, email) = note_named(&crm, "HubSpot email: Renewal terms");
    assert_eq!(email.contacts, Vec::<Uuid>::new());
    assert_eq!(email.companies.len(), 1);
    assert!(
        email
            .markdown
            .contains("- Not linked in Macro: Person 20, Person 23\n"),
        "{}",
        email.markdown
    );
    assert!(
        email
            .markdown
            .contains("- Attachments left in HubSpot: 2\n"),
        "{}",
        email.markdown
    );
    assert!(
        email
            .markdown
            .ends_with("_HubSpot returned no body for this email._\n"),
        "{}",
        email.markdown
    );
    let (_, note) = note_named(&crm, &format!("HubSpot note: {}", "a".repeat(80)));
    assert!(
        note.markdown
            .contains("- Body: shortened to fit; the full text stays in HubSpot\n"),
        "{}",
        &note.markdown[..300]
    );
    let (_, meeting) = note_named(&crm, "HubSpot meeting: Kickoff");
    assert!(
        meeting
            .markdown
            .contains("- Not linked in Macro: contact 999, Person 20\n"),
        "{}",
        meeting.markdown
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_activity_waits_for_a_contact_whose_write_failed(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-activity-waits", team).await;
    let crm = crm_for(team, &[&owner]);
    // Contact 20's create fails once: nothing filed under it may be written
    // without it.
    crm.failing_contacts
        .lock()
        .unwrap()
        .insert("Person 20".to_owned());
    let inventory = portal("hubspot-activity-waits@example.com");

    let report = import_activities(&pool, inventory.clone(), crm.clone(), &owner).await;
    assert!(!report.failures.is_empty());
    assert_eq!(crm.notes.lock().unwrap().len(), 0);

    let report = import_activities(&pool, inventory, crm.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let notes = crm.notes.lock().unwrap().clone();
    assert_eq!(notes.len(), 3);
    assert!(notes.iter().all(|(_, note)| note.contacts.len() == 1));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_the_activity_flag_a_plan_holds_records_only(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-activity-off", team).await;
    let crm = crm_for(team, &[&owner]);
    let tracker = TaskTracker::new();
    // The host's default rollout leaves flagged imports off.
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        tracker.clone(),
    )
    .with_hubspot(Arc::new(Reader(
        portal("hubspot-activity-off@example.com"),
        logged(),
    )))
    .with_crm_writer(crm.clone());

    let planned = service
        .prepare_workspace_import(&owner, ImportSource::Hubspot, None, Duration::from_secs(60))
        .await
        .unwrap();

    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    assert_eq!(planned.hubspot.unwrap().activities, 0);
    let rows = PgImportRepo::new(pool.clone())
        .list(&owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap();
    assert!(
        rows.iter().all(|row| !matches!(
            row.kind,
            ImportKind::HubspotEmail | ImportKind::HubspotNote | ImportKind::HubspotMeeting
        )),
        "{rows:?}"
    );
}
