//! The batched thread check gives every (viewer, thread) pair the answer the
//! one-thread check gives it. The fixture holds threads for each way that
//! check grants or refuses access, read by viewers in each role.

use super::*;
use crate::pg_access_repo::{PgAccessRepository, queries::get_user_source_ids};
use entity_access_core::{
    models::{EntityPermission, EntityType, ViewAccessLevel},
    ports::EntityAccessService,
    service::EntityAccessServiceImpl,
};
// Ordered maps, so a failed comparison lists threads in order.
use std::collections::BTreeMap;

const ADMIN: &str = "macro|admin@corp.test";
const LEAD: &str = "macro|lead@corp.test";
const NO_CRM: &str = "macro|nocrm@corp.test";
const MATE: &str = "macro|mate@corp.test";
const DELEGATE: &str = "macro|delegate@corp.test";
const STRANGER: &str = "macro|stranger@else.test";
const OUTSIDER: &str = "macro|outsider@else.test";

/// Every viewer the fixture distinguishes: the mailbox owner, its delegate,
/// a member, an admin, the team owner, a member without CRM access, a
/// teammate whose own mailbox withdrew consent, a member of another team, and
/// someone on no team.
const VIEWERS: [&str; 10] = [
    OWNER, DELEGATE, REQUESTER, ADMIN, LEAD, NO_CRM, MATE, STRANGER, OTHER, OUTSIDER,
];

/// Thread ids by what they hold, for the pinned answers below.
struct Fixture {
    crm_ok: Uuid,
    sign_in: Uuid,
    hidden_contact: Uuid,
    hidden_company: Uuid,
    sync_off: Uuid,
    internal_with_outside_draft: Uuid,
    public_link: Uuid,
    team_link: Uuid,
    direct_edit: Uuid,
    team_grant: Uuid,
    revoked: Uuid,
    in_project: Uuid,
    public_edit_on_hidden: Uuid,
    /// Every thread, out of order, with a repeated id and an id with no row.
    requested: Vec<Uuid>,
}

async fn insert_grant(pool: &PgPool, thread_id: Uuid, source_id: &str, source_type: &str) {
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'email_thread', $2, $3::text::entity_access_source_type, 'view')"#,
        thread_id,
        source_id,
        source_type,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn seed(pool: &PgPool) -> Fixture {
    for (user_id, email) in [
        (OWNER, "owner@corp.test"),
        (REQUESTER, "requester@corp.test"),
        (ADMIN, "admin@corp.test"),
        (LEAD, "lead@corp.test"),
        (NO_CRM, "nocrm@corp.test"),
        (MATE, "mate@corp.test"),
        (DELEGATE, "delegate@corp.test"),
        (STRANGER, "stranger@else.test"),
        (OTHER, "other@corp.test"),
        (OUTSIDER, "outsider@else.test"),
    ] {
        insert_user(pool, user_id, email).await;
    }

    // The CRM team. OWNER's mailbox consents; MATE's consent is withdrawn.
    let team = Uuid::new_v4();
    insert_team(pool, team, LEAD, false).await;
    add_team_member(pool, team, OWNER).await;
    add_team_member(pool, team, REQUESTER).await;
    add_team_user(pool, team, ADMIN, "admin").await;
    add_team_user(pool, team, LEAD, "owner").await;
    add_team_member(pool, team, NO_CRM).await;
    add_team_member(pool, team, MATE).await;
    sqlx::query!(
        "UPDATE team_user SET crm_access = FALSE WHERE team_id = $1 AND user_id = $2",
        team,
        NO_CRM
    )
    .execute(pool)
    .await
    .unwrap();
    consent_to_email(pool, team, OWNER).await;
    consent_to_email(pool, team, MATE).await;
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = FALSE WHERE team_id = $1 AND user_id = $2",
        team,
        MATE
    )
    .execute(pool)
    .await
    .unwrap();

    // A second team: STRANGER's mailbox, read by OTHER.
    let other_team = Uuid::new_v4();
    insert_team(pool, other_team, STRANGER, false).await;
    add_team_member(pool, other_team, STRANGER).await;
    add_team_member(pool, other_team, OTHER).await;

    // OWNER's inbox is delegated to DELEGATE.
    let owner_link = create_primary_link(pool, OWNER).await;
    insert_delegation(pool, DELEGATE, OWNER, owner_link).await;

    // CRM records: visible, hidden contact, hidden company, email sync off,
    // a hidden contact without a company, and blocked domains.
    let acme = insert_crm_company(pool, team, true, false).await;
    insert_crm_contact(pool, acme, "pat@acme.example.com", false).await;
    insert_crm_contact(pool, acme, "dave@acme.example.com", true).await;
    let hidden = insert_crm_company(pool, team, true, true).await;
    insert_crm_contact(pool, hidden, "erin@hidden.example.com", false).await;
    let quiet = insert_crm_company(pool, team, false, false).await;
    insert_crm_contact(pool, quiet, "sam@quiet.example.com", false).await;
    insert_crm_contact(pool, quiet, "una@elsewhere.example.com", false).await;
    insert_companyless_contact(pool, team, "fay@solo.example.com", true).await;
    sqlx::query!(
        "INSERT INTO crm_blocked_domains (team_id, domain) VALUES ($1, 'blocked.example.com')",
        team
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_personal_email_blocklist (team_id, user_id, domain) VALUES ($1, $2, 'personal.example.com')",
        team,
        OWNER
    )
    .execute(pool)
    .await
    .unwrap();

    let crm_ok = create_thread(pool, OWNER, "pat@acme.example.com", &[]).await;
    // Macro's sign-in mail to OWNER.
    let sign_in = create_thread(
        pool,
        OWNER,
        SIGN_IN_SENDERS[0],
        &[("owner@corp.test", "TO")],
    )
    .await;
    let mixed_case = create_thread(pool, OWNER, "Pat@ACME.example.com", &[]).await;
    let hidden_contact = create_thread(
        pool,
        OWNER,
        "pat@acme.example.com",
        &[("dave@acme.example.com", "CC")],
    )
    .await;
    let hidden_company = create_thread(pool, OWNER, "erin@hidden.example.com", &[]).await;
    let companyless_hidden = create_thread(pool, OWNER, "fay@solo.example.com", &[]).await;

    // A draft that copies a hidden contact, and a thread with only a draft.
    let (_, draft_copies_hidden) = create_link_and_thread(pool, OWNER).await;
    add_message(
        pool,
        owner_link,
        draft_copies_hidden,
        "pat@acme.example.com",
        &[],
    )
    .await;
    add_draft(
        pool,
        owner_link,
        draft_copies_hidden,
        "dave@acme.example.com",
    )
    .await;
    let (_, draft_only) = create_link_and_thread(pool, OWNER).await;
    add_draft(pool, owner_link, draft_only, "pat@acme.example.com").await;

    let sync_off = create_thread(pool, OWNER, "sam@quiet.example.com", &[]).await;
    let sync_off_contact_off_domain =
        create_thread(pool, OWNER, "una@elsewhere.example.com", &[]).await;
    let team_blocked = create_thread(
        pool,
        OWNER,
        "pat@acme.example.com",
        &[("bob@blocked.example.com", "BCC")],
    )
    .await;
    let personal_blocked = create_thread(pool, OWNER, "cat@personal.example.com", &[]).await;
    let internal = create_thread(
        pool,
        OWNER,
        "owner@corp.test",
        &[("requester@corp.test", "TO")],
    )
    .await;
    // An internal thread whose only outside address is on an unsent reply.
    let internal_with_outside_draft = create_thread(
        pool,
        OWNER,
        "owner@corp.test",
        &[("requester@corp.test", "TO")],
    )
    .await;
    add_draft(
        pool,
        owner_link,
        internal_with_outside_draft,
        "pat@acme.example.com",
    )
    .await;
    let excluded = create_thread(pool, OWNER, "pat@acme.example.com", &[]).await;
    sqlx::query!(
        "INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id) VALUES ($1, $2, $3, $4)",
        team,
        OWNER,
        owner_link,
        excluded
    )
    .execute(pool)
    .await
    .unwrap();
    let consent_withdrawn = create_thread(pool, MATE, "pat@acme.example.com", &[]).await;
    let outsider_owned = create_thread(pool, OUTSIDER, "pat@acme.example.com", &[]).await;

    // Shares on STRANGER's threads.
    let public_link = create_thread(pool, STRANGER, "zed@vendor.example.com", &[]).await;
    insert_thread_share_permission(
        pool,
        public_link,
        STRANGER,
        Some("PUBLIC"),
        Some(AccessLevel::View),
    )
    .await;
    let team_link = create_thread(pool, STRANGER, "zed@vendor.example.com", &[]).await;
    insert_thread_share_permission(
        pool,
        team_link,
        STRANGER,
        Some("TEAM"),
        Some(AccessLevel::Comment),
    )
    .await;
    let direct_edit = create_thread(pool, STRANGER, "zed@vendor.example.com", &[]).await;
    insert_entity_access(pool, direct_edit, REQUESTER, AccessLevel::Edit).await;
    let team_grant = create_thread(pool, STRANGER, "zed@vendor.example.com", &[]).await;
    insert_grant(pool, team_grant, &team.to_string(), "team").await;
    let revoked = create_thread(pool, STRANGER, "zed@vendor.example.com", &[]).await;
    insert_entity_access(pool, revoked, REQUESTER, AccessLevel::Edit).await;
    sqlx::query!(
        "DELETE FROM entity_access WHERE entity_id = $1 AND entity_type = 'email_thread'",
        revoked
    )
    .execute(pool)
    .await
    .unwrap();
    insert_thread_share_permission(pool, revoked, STRANGER, None, None).await;
    let in_project = create_thread(pool, STRANGER, "zed@vendor.example.com", &[]).await;
    let project_id = Uuid::new_v4();
    sqlx::query!(
        r#"INSERT INTO "Project" (id, name, "userId") VALUES ($1, 'Shared', $2)"#,
        project_id.to_string(),
        STRANGER
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE email_threads SET project_id = $1 WHERE id = $2",
        project_id.to_string(),
        in_project
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'project', $2, 'user', 'view')"#,
        project_id,
        REQUESTER
    )
    .execute(pool)
    .await
    .unwrap();

    // Shares on OWNER's threads, alongside the CRM rule.
    let owner_team_link = create_thread(pool, OWNER, "pat@acme.example.com", &[]).await;
    insert_thread_share_permission(
        pool,
        owner_team_link,
        OWNER,
        Some("TEAM"),
        Some(AccessLevel::View),
    )
    .await;
    let public_edit_on_hidden = create_thread(
        pool,
        OWNER,
        "pat@acme.example.com",
        &[("dave@acme.example.com", "TO")],
    )
    .await;
    insert_thread_share_permission(
        pool,
        public_edit_on_hidden,
        OWNER,
        Some("PUBLIC"),
        Some(AccessLevel::Edit),
    )
    .await;

    let mut requested = vec![
        public_edit_on_hidden,
        owner_team_link,
        in_project,
        revoked,
        team_grant,
        direct_edit,
        team_link,
        public_link,
        outsider_owned,
        consent_withdrawn,
        excluded,
        internal_with_outside_draft,
        internal,
        personal_blocked,
        team_blocked,
        sync_off_contact_off_domain,
        sync_off,
        draft_only,
        draft_copies_hidden,
        companyless_hidden,
        hidden_company,
        hidden_contact,
        mixed_case,
        sign_in,
        crm_ok,
        Uuid::new_v4(),
    ];
    requested.push(crm_ok);
    requested.push(hidden_contact);

    Fixture {
        crm_ok,
        sign_in,
        hidden_contact,
        hidden_company,
        sync_off,
        internal_with_outside_draft,
        public_link,
        team_link,
        direct_edit,
        team_grant,
        revoked,
        in_project,
        public_edit_on_hidden,
        requested,
    }
}

async fn one_at_a_time(
    pool: &PgPool,
    ids: &[Uuid],
    viewer: &str,
) -> anyhow::Result<BTreeMap<Uuid, AccessLevel>> {
    let viewer = user(viewer);
    let source_ids = get_user_source_ids(pool, Some(&viewer)).await?;
    let mut levels = BTreeMap::new();
    for id in ids {
        if let Some(level) = get_thread_access(pool, id, &source_ids, Some(&viewer)).await? {
            levels.insert(*id, level);
        }
    }
    Ok(levels)
}

async fn batched(
    pool: &PgPool,
    ids: &[Uuid],
    viewer: &str,
) -> anyhow::Result<BTreeMap<Uuid, AccessLevel>> {
    let viewer = user(viewer);
    let source_ids = get_user_source_ids(pool, Some(&viewer)).await?;
    answered(get_threads_access(pool, ids, &source_ids, &viewer).await)
}

/// The levels of a batch in which nothing failed.
fn answered(access: EmailThreadsAccess) -> anyhow::Result<BTreeMap<Uuid, AccessLevel>> {
    anyhow::ensure!(
        access.failed.is_empty(),
        "failed threads: {:?}",
        access.failed
    );
    Ok(access.levels.into_iter().collect())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn batch_matches_one_at_a_time_for_every_viewer(pool: PgPool) -> anyhow::Result<()> {
    let fixture = seed(&pool).await;
    for viewer in VIEWERS {
        let expected = one_at_a_time(&pool, &fixture.requested, viewer).await?;
        let batched = batched(&pool, &fixture.requested, viewer).await?;
        assert_eq!(batched, expected, "viewer {viewer}");
    }
    assert!(batched(&pool, &[], REQUESTER).await?.is_empty());
    Ok(())
}

/// With no source ids the single-thread check reads public links only; so
/// does the batch.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn batch_without_source_ids_reads_public_links_only(pool: PgPool) -> anyhow::Result<()> {
    let fixture = seed(&pool).await;
    let no_sources = SourceIds(vec![]);
    for viewer in VIEWERS {
        let viewer = user(viewer);
        let mut expected = BTreeMap::new();
        for id in &fixture.requested {
            if let Some(level) = get_thread_access(&pool, id, &no_sources, Some(&viewer)).await? {
                expected.insert(*id, level);
            }
        }
        let batched =
            answered(get_threads_access(&pool, &fixture.requested, &no_sources, &viewer).await)?;
        assert_eq!(batched, expected, "viewer {}", viewer.as_ref());
    }
    Ok(())
}

/// Pins what a member and an admin get from each source, so the comparison
/// above is never between two empty answers.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn batch_reaches_every_source(pool: PgPool) -> anyhow::Result<()> {
    let f = seed(&pool).await;

    let member = batched(&pool, &f.requested, REQUESTER).await?;
    assert_eq!(member.get(&f.crm_ok), Some(&AccessLevel::Comment));
    assert_eq!(member.get(&f.sign_in), None);
    assert_eq!(member.get(&f.hidden_contact), None);
    assert_eq!(member.get(&f.hidden_company), None);
    assert_eq!(member.get(&f.sync_off), None);
    assert_eq!(member.get(&f.internal_with_outside_draft), None);
    assert_eq!(member.get(&f.public_link), Some(&AccessLevel::View));
    assert_eq!(member.get(&f.team_link), None);
    assert_eq!(member.get(&f.direct_edit), Some(&AccessLevel::Edit));
    assert_eq!(member.get(&f.team_grant), Some(&AccessLevel::View));
    assert_eq!(member.get(&f.revoked), None);
    assert_eq!(member.get(&f.in_project), Some(&AccessLevel::View));
    assert_eq!(
        member.get(&f.public_edit_on_hidden),
        Some(&AccessLevel::Edit)
    );

    let admin = batched(&pool, &f.requested, ADMIN).await?;
    assert_eq!(admin.get(&f.sign_in), None);
    assert_eq!(admin.get(&f.hidden_contact), Some(&AccessLevel::Comment));
    assert_eq!(admin.get(&f.hidden_company), Some(&AccessLevel::Comment));
    assert_eq!(admin.get(&f.sync_off), None);
    assert_eq!(admin.get(&f.internal_with_outside_draft), None);

    let delegate = batched(&pool, &f.requested, DELEGATE).await?;
    assert_eq!(delegate.get(&f.hidden_contact), Some(&AccessLevel::Owner));
    assert_eq!(delegate.get(&f.sign_in), Some(&AccessLevel::Owner));

    let other = batched(&pool, &f.requested, OTHER).await?;
    assert_eq!(other.get(&f.team_link), Some(&AccessLevel::Comment));
    Ok(())
}

/// The service's batched receipts are the receipts it hands out one thread
/// at a time, through the real adapter.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn batched_receipts_match_single_receipts(pool: PgPool) -> anyhow::Result<()> {
    let fixture = seed(&pool).await;
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool));
    let mut ids: Vec<String> = fixture.requested.iter().map(Uuid::to_string).collect();
    ids.push(fixture.crm_ok.to_string().to_uppercase());
    ids.push("not-a-thread".to_string());

    for viewer in VIEWERS {
        let viewer = user(viewer);
        let mut expected = BTreeMap::new();
        for id in &ids {
            let receipt = service
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &viewer,
                    None,
                    id,
                    EntityType::EmailThread,
                )
                .await;
            expected.insert(id.clone(), granted_level(receipt));
        }
        let batched: BTreeMap<_, _> = service
            .generate_email_thread_view_access_receipts(&viewer, None, &ids)
            .await
            .into_iter()
            .map(|(id, receipt)| (id, granted_level(receipt)))
            .collect();
        assert_eq!(batched, expected, "viewer {}", viewer.as_ref());
    }
    Ok(())
}

/// A receipt as the level it grants, or whether it was refused or rejected.
fn granted_level(
    receipt: Result<
        entity_access_core::models::EntityAccessReceipt<ViewAccessLevel>,
        entity_access_core::models::AccessError,
    >,
) -> Result<AccessLevel, &'static str> {
    match receipt {
        Ok(receipt) => match receipt.entity_permission() {
            EntityPermission::AccessLevel { access_level } => Ok(*access_level),
            _ => Err("not an access level"),
        },
        Err(entity_access_core::models::AccessError::Unauthorized) => Err("unauthorized"),
        Err(entity_access_core::models::AccessError::BadRequest(_)) => Err("bad request"),
        Err(_) => Err("other error"),
    }
}

/// The ids split into at most the asked number of chunks, each id in exactly
/// one, with chunk sizes no more than one apart.
#[test]
fn ids_split_into_even_chunks() {
    let ids: Vec<Uuid> = (0..20u128).map(Uuid::from_u128).collect();
    for len in 0..=ids.len() {
        for parts in 1..=9 {
            let chunks = split_evenly(&ids[..len], parts);
            assert_eq!(chunks.len(), parts.min(len), "{len} ids, {parts} parts");
            assert_eq!(chunks.concat(), ids[..len], "{len} ids, {parts} parts");
            let sizes = chunks.iter().map(|chunk| chunk.len());
            let spread = sizes.clone().max().unwrap_or(0) - sizes.min().unwrap_or(0);
            assert!(
                spread <= 1,
                "{len} ids, {parts} parts: sizes {spread} apart"
            );
        }
    }
}

/// Splitting the CRM statement keeps every answer, for each chunk count and
/// every prefix of the requested ids: one id, chunks exactly full, a full
/// chunk plus one, and every length between.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn chunked_batch_matches_one_at_a_time_at_every_boundary(pool: PgPool) -> anyhow::Result<()> {
    let fixture = seed(&pool).await;
    for viewer in VIEWERS {
        let expected = one_at_a_time(&pool, &fixture.requested, viewer).await?;
        let user = user(viewer);
        let source_ids = get_user_source_ids(&pool, Some(&user)).await?;
        for chunks in [1, 2, 3, 4, 8] {
            for len in 1..=fixture.requested.len() {
                let ids = &fixture.requested[..len];
                let batched = answered(
                    threads_access_in_chunks(&pool, ids, &source_ids, &user, chunks).await?,
                )?;
                let wanted: BTreeMap<_, _> = expected
                    .iter()
                    .filter(|(id, _)| ids.contains(id))
                    .map(|(id, level)| (*id, *level))
                    .collect();
                assert_eq!(
                    batched, wanted,
                    "viewer {viewer}, {chunks} chunks, {len} ids"
                );
            }
        }
    }
    Ok(())
}

/// A list longer than one check keeps every answer, with the owned thread
/// in one check and the others spread over the rest, and repeated ids
/// answered once.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_list_split_into_checks_matches_one_at_a_time(pool: PgPool) -> anyhow::Result<()> {
    let (_, _, ids, expected, _) = mixed_list(&pool).await?;
    let viewer = user(REQUESTER);
    let source_ids = get_user_source_ids(&pool, Some(&viewer)).await?;
    for check_len in [1, 2, 3, ids.len() - 1, ids.len()] {
        let access =
            threads_access_in_checks(&pool, &ids, &source_ids, &viewer, check_len, CRM_CHUNKS)
                .await;
        assert_eq!(answered(access)?, expected, "checks of {check_len}");
    }
    Ok(())
}

/// The fixture plus a thread `REQUESTER` owns, read as `REQUESTER`: an owned
/// thread, CRM answers and share answers in one list. Returns the ids, the
/// one-thread answers, and the ids left for the share and CRM statements in
/// the order the batch splits them.
async fn mixed_list(
    pool: &PgPool,
) -> anyhow::Result<(
    Fixture,
    Uuid,
    Vec<Uuid>,
    BTreeMap<Uuid, AccessLevel>,
    Vec<Uuid>,
)> {
    let fixture = seed(pool).await;
    let mine = create_thread(pool, REQUESTER, "zed@vendor.example.com", &[]).await;
    let mut ids = vec![mine];
    ids.extend(&fixture.requested);
    let expected = one_at_a_time(pool, &ids, REQUESTER).await?;
    let mut seen = HashSet::new();
    let remaining = ids
        .iter()
        .copied()
        .filter(|id| *id != mine && seen.insert(*id))
        .collect();
    Ok((fixture, mine, ids, expected, remaining))
}

/// Makes the CRM check raise `error_code` for `thread`, and only for it.
async fn fail_crm_check(pool: &PgPool, thread: Uuid, error_code: &str) -> anyhow::Result<()> {
    sqlx::query!(
        "ALTER FUNCTION crm_email_thread_allowed(UUID, UUID, team_role) RENAME TO crm_email_thread_allowed_real"
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"
        CREATE FUNCTION crm_email_thread_allowed(crm_team UUID, email_thread UUID, reader_role team_role)
        RETURNS BOOLEAN LANGUAGE plpgsql STABLE AS $$
        DECLARE
            error_code TEXT;
        BEGIN
            SELECT substring(provider_id FROM '^test-failing-crm-check:(.*)$')
            INTO error_code
            FROM email_threads
            WHERE id = email_thread;
            IF error_code IS NOT NULL THEN
                RAISE EXCEPTION 'CRM check failed for this thread' USING ERRCODE = error_code;
            END IF;
            RETURN crm_email_thread_allowed_real(crm_team, email_thread, reader_role);
        END
        $$
        "#
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "UPDATE email_threads SET provider_id = 'test-failing-crm-check:' || $2::text WHERE id = $1",
        thread,
        error_code
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// With `crm_ok`'s CRM check raising `error_code`: that chunk's threads fail
/// with `failure`, and the owned thread and every other answer stay.
async fn assert_failed_crm_chunk(
    pool: PgPool,
    error_code: &str,
    failure: CheckFailure,
) -> anyhow::Result<()> {
    let (fixture, mine, ids, expected, remaining) = mixed_list(&pool).await?;
    assert_eq!(expected.get(&mine), Some(&AccessLevel::Owner));
    assert_eq!(expected.get(&fixture.crm_ok), Some(&AccessLevel::Comment));
    fail_crm_check(&pool, fixture.crm_ok, error_code).await?;

    let viewer = user(REQUESTER);
    let source_ids = get_user_source_ids(&pool, Some(&viewer)).await?;
    let access = threads_access_in_chunks(&pool, &ids, &source_ids, &viewer, CRM_CHUNKS).await?;

    let failing: BTreeMap<Uuid, CheckFailure> = split_evenly(&remaining, CRM_CHUNKS)
        .into_iter()
        .find(|chunk| chunk.contains(&fixture.crm_ok))
        .map(|chunk| chunk.iter().map(|id| (*id, failure)).collect())
        .unwrap_or_default();
    assert!(failing.contains_key(&fixture.crm_ok));
    assert!(failing.len() < remaining.len(), "other chunks answer");
    assert_eq!(
        access.failed.into_iter().collect::<BTreeMap<_, _>>(),
        failing
    );
    let wanted: BTreeMap<_, _> = expected
        .into_iter()
        .filter(|(id, _)| !failing.contains_key(id))
        .collect();
    assert!(wanted.len() > 1, "answers outside the owned thread");
    assert_eq!(
        access.levels.into_iter().collect::<BTreeMap<_, _>>(),
        wanted
    );
    Ok(())
}

/// One CRM chunk failing keeps the owned thread and every other chunk's
/// answers, and refuses only that chunk's threads.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_crm_chunk_refuses_only_its_threads(pool: PgPool) -> anyhow::Result<()> {
    // `raise_exception`: a failure a retry cannot fix.
    assert_failed_crm_chunk(pool, "P0001", CheckFailure::Internal).await
}

/// A CRM chunk that fails transiently refuses its threads as unavailable, so
/// callers that retry an outage still can.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_transiently_failed_crm_chunk_stays_retryable(pool: PgPool) -> anyhow::Result<()> {
    // `serialization_failure`, which the adapter classifies as transient.
    assert_failed_crm_chunk(pool, "40001", CheckFailure::Unavailable).await
}

/// A failed share statement keeps the owned thread and refuses every other
/// thread, CRM answers included: the share statement covers all of them.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_share_statement_refuses_only_the_threads_it_covered(
    pool: PgPool,
) -> anyhow::Result<()> {
    let (_, mine, ids, _, remaining) = mixed_list(&pool).await?;

    // Only the share statement reads this table.
    sqlx::query!(r#"ALTER TABLE "EmailThreadPermission" RENAME TO email_thread_permission_away"#)
        .execute(&pool)
        .await?;

    let viewer = user(REQUESTER);
    let source_ids = get_user_source_ids(&pool, Some(&viewer)).await?;
    let access = threads_access_in_chunks(&pool, &ids, &source_ids, &viewer, CRM_CHUNKS).await?;

    // A missing relation is not transient.
    assert_eq!(
        access.failed,
        remaining
            .into_iter()
            .map(|id| (id, CheckFailure::Internal))
            .collect::<HashMap<_, _>>()
    );
    assert_eq!(access.levels, HashMap::from([(mine, AccessLevel::Owner)]));
    Ok(())
}
