//! Which threads a company's and a contact's Team email lists hold for a
//! plain member, an admin and the owner when the team has hidden some of
//! the people on them, in Gmail and Outlook inboxes
//! (`email_crm_hidden_contacts`, see its header). Each is the thread's
//! provider id less its `kappa:` prefix.

use super::*;

const TEAM_KAPPA_ID: &str = "00000000-0000-4000-8000-000000000200";
const OLGA_LINK: &str = "00000000-0000-4000-8000-000000000211";
const ARI_LINK: &str = "00000000-0000-4000-8000-000000000212";
const MIA_LINK: &str = "00000000-0000-4000-8000-000000000213";

/// The sorts a Team list reads with: `viewed_at` takes the general
/// builder, the others the Team read's streams.
const SORTS: [SimpleSortMethod; 3] = [
    SimpleSortMethod::UpdatedAt,
    SimpleSortMethod::ViewedUpdated,
    SimpleSortMethod::ViewedAt,
];

/// The threads `caller` lists in every way a Team list can be read, in
/// pages of one and of a hundred, after checking that every way lists the
/// same.
pub(super) async fn listed(
    pool: &Pool<Postgres>,
    caller_link: &str,
    caller: &str,
    filter: &Expr<EmailLiteral>,
) -> anyhow::Result<Vec<String>> {
    let caller_links = [Uuid::parse_str(caller_link)?];
    let mut names: Option<Vec<String>> = None;
    for sort in SORTS {
        for limit in [1, 100] {
            let reads = std::iter::once(None).chain(READS.iter().map(|(_, read)| Some(*read)));
            for read in reads {
                let pages = pages_sorted(
                    pool,
                    TEAM_KAPPA_ID,
                    &caller_links,
                    caller,
                    filter,
                    limit,
                    read,
                    sort,
                )
                .await?;
                let mut found: Vec<String> = pages
                    .into_iter()
                    .flatten()
                    .map(|row| {
                        row.provider_id
                            .unwrap_or_default()
                            .trim_start_matches("kappa:")
                            .to_owned()
                    })
                    .collect();
                found.sort_unstable();
                match &names {
                    Some(names) => assert_eq!(
                        &found, names,
                        "{caller} with {sort:?} in pages of {limit}, {read:?}"
                    ),
                    None => names = Some(found),
                }
            }
        }
    }
    Ok(names.unwrap_or_default())
}

/// What the owner, the admin and the plain member list on Acme's page,
/// after checking that Carol's page lists the same.
async fn lists(pool: &Pool<Postgres>) -> anyhow::Result<[Vec<String>; 3]> {
    let readers = [
        (OLGA_LINK, "macro|olga@kappa.example.com"),
        (ARI_LINK, "macro|ari@kappa.example.com"),
        (MIA_LINK, "macro|mia@kappa.example.com"),
    ];
    let mut lists: [Vec<String>; 3] = Default::default();
    for (index, (link, reader)) in readers.into_iter().enumerate() {
        let on_company = listed(pool, link, reader, &company(&["acme.example.com"])).await?;
        let on_contact = listed(pool, link, reader, &contact(&["carol@acme.example.com"])).await?;
        assert_eq!(
            on_company, on_contact,
            "{reader}'s company and contact pages"
        );
        lists[index] = on_company;
    }
    Ok(lists)
}

/// Whether the owner, the admin and the plain member list `thread`.
fn who_lists_in(lists: &[Vec<String>; 3], thread: &str) -> [bool; 3] {
    lists
        .each_ref()
        .map(|list| list.iter().any(|name| name == thread))
}

async fn who_lists(pool: &Pool<Postgres>, thread: &str) -> anyhow::Result<[bool; 3]> {
    Ok(who_lists_in(&lists(pool).await?, thread))
}

/// Owner, admin, plain member.
const OWNER_AND_ADMIN: [bool; 3] = [true, true, false];
const EVERYONE: [bool; 3] = [true, true, true];
const NOBODY: [bool; 3] = [false, false, false];

/// A plain member lists no teammate's thread copying a contact the team has
/// hidden; the owner and an admin do. When this fails a member lists
/// threads the CRM does not let them open.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn a_member_lists_no_teammate_thread_copying_a_hidden_contact(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let lists = lists(&pool).await?;
    for thread in ["hidden", "outlook_hidden"] {
        assert_eq!(who_lists_in(&lists, thread), OWNER_AND_ADMIN, "{thread}");
    }
    Ok(())
}

/// The same for a visible contact of a company the team has hidden.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn a_member_lists_no_teammate_thread_copying_a_contact_of_a_hidden_company(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let lists = lists(&pool).await?;
    for thread in ["company", "outlook_company"] {
        assert_eq!(who_lists_in(&lists, thread), OWNER_AND_ADMIN, "{thread}");
    }
    Ok(())
}

/// The same when only the owner's unsent draft copies the hidden contact:
/// the CRM's check reads drafts too.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn a_member_lists_no_teammate_thread_whose_draft_copies_a_hidden_contact(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let lists = lists(&pool).await?;
    for thread in ["draft", "outlook_draft"] {
        assert_eq!(who_lists_in(&lists, thread), OWNER_AND_ADMIN, "{thread}");
    }
    Ok(())
}

/// Nobody lists a teammate's thread copying a contact of a company whose
/// email sync is off, even at an address outside that company's domains;
/// the owner lists it only from their own inbox. When this fails a reader
/// lists a teammate's thread the CRM does not let them open.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn nobody_lists_a_teammate_thread_copying_a_contact_of_a_sync_off_company(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let lists = lists(&pool).await?;
    assert_eq!(who_lists_in(&lists, "sync_off"), [true, false, false]);
    assert_eq!(who_lists_in(&lists, "outlook_sync_off"), NOBODY);
    Ok(())
}

/// The same when a message names the hidden contact through another inbox's
/// contact row (here the reading member's own): the rule follows the address,
/// not the inbox the row belongs to.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn a_member_lists_no_teammate_thread_naming_a_hidden_contact_through_another_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    assert_eq!(who_lists(&pool, "foreign_row").await?, OWNER_AND_ADMIN);
    Ok(())
}

/// A plain member still lists the other threads, a hidden contact at their
/// own domain, and their own thread copying a hidden contact.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn a_member_still_lists_their_own_and_the_other_threads(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let lists = lists(&pool).await?;
    for thread in ["plain", "outlook_plain", "own_domain", "mine"] {
        assert_eq!(who_lists_in(&lists, thread), EVERYONE, "{thread}");
    }
    Ok(())
}

/// Only Olga lists her threads that only Kappa's own domain writes, on the
/// page of Kim, a contact at that domain, and on Acme's, which her unsent
/// reply to Carol matches; a teammate lists only the thread Carol wrote.
/// When this fails, a teammate lists threads the CRM does not let them open
/// and the whole page fails to load.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn a_teammate_lists_no_thread_only_the_teams_own_domain_writes(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let kim = contact(&["kim@kappa.example.com"]);
    assert_eq!(
        [
            listed(&pool, OLGA_LINK, "macro|olga@kappa.example.com", &kim).await?,
            listed(&pool, ARI_LINK, "macro|ari@kappa.example.com", &kim).await?,
            listed(&pool, MIA_LINK, "macro|mia@kappa.example.com", &kim).await?,
        ],
        [
            vec!["internal", "internal_draft", "own_domain"],
            vec!["own_domain"],
            vec!["own_domain"],
        ]
    );
    assert_eq!(
        who_lists(&pool, "internal_draft").await?,
        [true, false, false]
    );
    Ok(())
}

/// Every reader's whole list is the same when the owner contributes through
/// a selected policy that includes the company.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn a_selected_contribution_follows_the_same_rules(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let team = Uuid::parse_str(TEAM_KAPPA_ID)?;
    let olga = "macro|olga@kappa.example.com";
    sqlx::query!(
        r#"INSERT INTO crm_email_rule_revisions (team_id, user_id, revision, link_id, schema_version, definition)
           VALUES ($1, $2, 1, $3, 1, '{"schema_version":1,"include":[]}'::jsonb)"#,
        team,
        olga,
        Uuid::parse_str(OLGA_LINK)?,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_email_rule_domains (team_id, user_id, revision, domain) VALUES ($1, $2, 1, 'acme.example.com')",
        team,
        olga,
    )
    .execute(&pool)
    .await?;
    // Withdrawing the all-mail grant first, as its own write: a write that
    // also clears `enabled` clears the selected grant too.
    sqlx::query!(
        "UPDATE crm_email_consent SET enabled = FALSE WHERE team_id = $1 AND user_id = $2",
        team,
        olga,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_consent SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = 1 WHERE team_id = $1 AND user_id = $2",
        team,
        olga,
    )
    .execute(&pool)
    .await?;
    let lists = lists(&pool).await?;
    for (thread, expected) in [
        ("hidden", OWNER_AND_ADMIN),
        ("company", OWNER_AND_ADMIN),
        ("draft", OWNER_AND_ADMIN),
        ("sync_off", [true, false, false]),
        ("plain", EVERYONE),
        ("own_domain", EVERYONE),
        ("mine", EVERYONE),
        ("foreign_row", OWNER_AND_ADMIN),
        ("outlook_plain", EVERYONE),
        ("outlook_hidden", OWNER_AND_ADMIN),
        ("outlook_company", OWNER_AND_ADMIN),
        ("outlook_draft", OWNER_AND_ADMIN),
        ("outlook_sync_off", NOBODY),
    ] {
        assert_eq!(who_lists_in(&lists, thread), expected, "{thread}");
    }
    Ok(())
}

/// A conversation two teammates hold lists the copy the reader may open:
/// when the newer copy copies a hidden contact, in a reply or an unsent
/// draft, a plain member lists the older copy that does not, in every sort
/// and read; the owner and the admin each list their own copy. When this
/// fails a member lists a copy they cannot open, or loses the conversation.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_crm_hidden_contacts", "email_crm_hidden_contact_copies")
    )
)]
async fn a_member_lists_the_copy_of_a_conversation_they_may_open(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let copies = lists(&pool).await?.map(|list| {
        list.into_iter()
            .filter(|name| name.starts_with("copied_"))
            .collect::<Vec<_>>()
    });
    assert_eq!(
        copies,
        [
            vec!["copied_cc_olga", "copied_draft_olga"],
            vec!["copied_cc_ari", "copied_draft_ari"],
            vec!["copied_cc_ari", "copied_draft_ari"],
        ]
    );
    Ok(())
}

/// An address with no contact on a hidden company's domain (or subdomain)
/// vetoes nobody, as only the company's contacts do: every reader lists it in
/// every TeamRead stream and the general query builder.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn everyone_lists_a_teammate_thread_copying_an_untracked_address_of_a_hidden_company_domain(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    insert_untracked_thread(
        &pool,
        "untracked_hidco_domain",
        "untracked@eu.hidco.example.com",
    )
    .await?;

    assert_eq!(who_lists(&pool, "untracked_hidco_domain").await?, EVERYONE);
    Ok(())
}

/// Olga's thread `kappa:{slug}` from Carol, to Olga, copying `untracked`, an
/// address the team has no contact for.
async fn insert_untracked_thread(
    pool: &Pool<Postgres>,
    slug: &str,
    untracked: &str,
) -> anyhow::Result<()> {
    let olga_link = Uuid::parse_str(OLGA_LINK)?;
    let untracked_contact = Uuid::now_v7();
    let thread_id = Uuid::now_v7();
    let msg_id = Uuid::now_v7();
    sqlx::query("INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $2, $3)")
        .bind(untracked_contact)
        .bind(olga_link)
        .bind(untracked)
        .execute(pool)
        .await?;
    sqlx::query(
        r#"INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, latest_inbound_message_ts, latest_non_spam_message_ts)
           VALUES ($1, $2, $3, TRUE, '2026-01-09'::timestamptz, '2026-01-09'::timestamptz)"#,
    )
    .bind(thread_id)
    .bind(format!("kappa:{slug}"))
    .bind(olga_link)
    .execute(pool)
    .await?;
    let carol_ec: Uuid = sqlx::query_scalar!(
        "SELECT id FROM email_contacts WHERE link_id = $1 AND email_address = 'carol@acme.example.com'",
        olga_link,
    )
    .fetch_one(pool)
    .await?;
    let olga_ec: Uuid = sqlx::query_scalar!(
        "SELECT id FROM email_contacts WHERE link_id = $1 AND email_address = 'olga@kappa.example.com'",
        olga_link,
    )
    .fetch_one(pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO email_messages (id, thread_id, link_id, provider_id, from_contact_id, subject, is_sent, is_draft, internal_date_ts, global_id)
           VALUES ($1, $2, $3, $4, $5, $6, FALSE, FALSE, '2026-01-09'::timestamptz, $7)"#,
    )
    .bind(msg_id)
    .bind(thread_id)
    .bind(olga_link)
    .bind(format!("kappa-m:{slug}"))
    .bind(carol_ec)
    .bind(slug)
    .bind(format!("<{slug}@acme.example.com>"))
    .execute(pool)
    .await?;
    for (cid, rtype) in [(olga_ec, "TO"), (untracked_contact, "CC")] {
        sqlx::query(
            "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, $3::email_recipient_type)",
        )
        .bind(msg_id)
        .bind(cid)
        .bind(rtype)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Archiving hides a company and turns its email sync off, and the domain
/// rules then block its domains for every reader, contact or not.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn nobody_lists_a_teammate_thread_copying_an_address_at_an_archived_company_domain(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let team = Uuid::parse_str(TEAM_KAPPA_ID)?;
    let archived = Uuid::now_v7();
    sqlx::query(
        r#"INSERT INTO crm_companies (id, team_id, email_sync, hidden, first_interaction, last_interaction)
           VALUES ($1, $2, FALSE, TRUE, now(), now())"#,
    )
    .bind(archived)
    .bind(team)
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO crm_domains (company_id, domain, team_id) VALUES ($1, 'archived.example.com', $2)")
        .bind(archived)
        .bind(team)
        .execute(&pool)
        .await?;
    insert_untracked_thread(
        &pool,
        "untracked_archived_domain",
        "buyer@eu.archived.example.com",
    )
    .await?;

    assert_eq!(
        who_lists(&pool, "untracked_archived_domain").await?,
        [false; 3]
    );
    Ok(())
}

/// Carbon #2: A promoted shared inbox in `selected` mode targeting a hidden
/// company shares that hidden company's threads only while a live admin/owner
/// delegate remains attached.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn a_shared_inbox_selected_hidden_company_rule_requires_a_live_admin_delegate(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let team = Uuid::parse_str(TEAM_KAPPA_ID)?;
    let hidco = Uuid::parse_str("00000000-0000-4000-8000-000000000242")?;
    let shared_macro = "macro|deals@kappa.example.com";
    let shared_uuid = Uuid::now_v7();
    let shared_link = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, 'deals@kappa.example.com', 'kappa-deals')",
        shared_uuid,
        shared_macro,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'deals@kappa.example.com', $2)"#,
        shared_macro,
        shared_uuid,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active) VALUES ($1, $2, 'kappa-deals', 'deals@kappa.example.com', 'GMAIL', TRUE)",
        shared_link,
        shared_macro,
    )
    .execute(&pool)
    .await?;
    // Attach Ari (admin) and Otto (plain member); Olga, Ari, and Mia read as non-delegates (except Ari while attached, so test Olga + Mia!).
    for delegate in [
        "macro|ari@kappa.example.com",
        "macro|otto@kappa.example.com",
    ] {
        sqlx::query!(
            "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1, $2, $3)",
            delegate,
            shared_macro,
            shared_link,
        )
        .execute(&pool)
        .await?;
    }
    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'shared', $3, FALSE)",
        team,
        shared_macro,
        shared_link,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO crm_email_rule_revisions (team_id, user_id, owner_kind, revision, link_id, schema_version, definition)
           VALUES ($1, $2, 'shared', 1, $3, 1, '{"schema_version":1,"include":[]}'::jsonb)"#,
        team,
        shared_macro,
        shared_link,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_email_rule_companies (team_id, user_id, revision, company_id) VALUES ($1, $2, 1, $3)",
        team,
        shared_macro,
        hidco,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_consent SET consent_incarnation = $3 WHERE team_id = $1 AND link_id = $2",
        team,
        shared_link,
        Uuid::now_v7(),
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_email_consent SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = 1 WHERE team_id = $1 AND link_id = $2",
        team,
        shared_link,
    )
    .execute(&pool)
    .await?;

    let ceo_ec = Uuid::now_v7();
    let deals_ec = Uuid::now_v7();
    let thread_id = Uuid::now_v7();
    let msg_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO email_contacts (id, link_id, email_address) VALUES ($1, $3, 'ceo@hidco.example.com'), ($2, $3, 'deals@kappa.example.com')",
        ceo_ec,
        deals_ec,
        shared_link,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, latest_inbound_message_ts, latest_non_spam_message_ts)
           VALUES ($1, 'kappa:shared_hidco', $2, TRUE, '2026-01-10'::timestamptz, '2026-01-10'::timestamptz)"#,
        thread_id,
        shared_link,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, provider_id, from_contact_id, subject, is_sent, is_draft, internal_date_ts, global_id)
           VALUES ($1, $2, $3, 'kappa-m:shared_hidco', $4, 'shared hidco', FALSE, FALSE, '2026-01-10'::timestamptz, '<shared_hidco@hidco.example.com>')"#,
        msg_id,
        thread_id,
        shared_link,
        ceo_ec,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, 'TO')",
        msg_id,
        deals_ec,
    )
    .execute(&pool)
    .await?;

    let hidco_filter = company(&["hidco.example.com"]);
    // While admin Ari is a delegate: non-delegate owner Olga lists `shared_hidco`
    // alongside the fixture's existing Hidco threads.
    assert_eq!(
        listed(
            &pool,
            OLGA_LINK,
            "macro|olga@kappa.example.com",
            &hidco_filter
        )
        .await?,
        vec!["company", "outlook_company", "shared_hidco"]
    );

    // Detach Ari leaving only plain member Otto attached: shared_link loses admin
    // target visibility, so even owner Olga no longer lists `shared_hidco`.
    sqlx::query!(
        "DELETE FROM macro_user_links WHERE link_id = $1 AND primary_macro_id = 'macro|ari@kappa.example.com'",
        shared_link,
    )
    .execute(&pool)
    .await?;
    assert_eq!(
        listed(
            &pool,
            OLGA_LINK,
            "macro|olga@kappa.example.com",
            &hidco_filter
        )
        .await?,
        vec!["company", "outlook_company"]
    );
    Ok(())
}

/// CR r4852283085: Neither TeamRead stream nor the general preview builder may
/// list a purely internal thread on a contributing shared or secondary corporate
/// mailbox (e.g. `exec@kappa.example.com <-> deals@kappa.example.com`) for a
/// CRM-enabled teammate on an external login domain (`contractor@ext.example.com`)
/// who is not connected to that inbox, while an external conversation on that
/// same shared inbox remains visible.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../fixtures", scripts("email_crm_hidden_contacts"))
)]
async fn team_previews_exclude_internal_threads_on_contributing_shared_and_secondary_corporate_domains(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let team = Uuid::parse_str(TEAM_KAPPA_ID)?;

    // Add a CRM-enabled contractor teammate on `ext.example.com` with their own primary link.
    let contractor_uid = Uuid::now_v7();
    let contractor = "macro|contractor@ext.example.com";
    let contractor_link_uuid = Uuid::now_v7();
    let contractor_link_str = contractor_link_uuid.to_string();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'contractor@ext.example.com', 'contractor@ext.example.com', 'kappa-contractor')",
        contractor_uid,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'contractor@ext.example.com', $2)"#,
        contractor,
        contractor_uid,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, 'member', TRUE)",
        team,
        contractor,
    )
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
           VALUES ($1, $2, 'fa_kappa_contractor', 'contractor@ext.example.com', 'GMAIL', TRUE)"#,
    )
    .bind(contractor_link_uuid)
    .bind(contractor)
    .execute(&pool)
    .await?;

    // Enroll a promoted shared inbox `deals@kappa.example.com` delegated to admin Ari.
    let shared_uid = Uuid::now_v7();
    let shared_macro = "macro|deals-corp@kappa.example.com";
    let shared_link = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'deals-corp@kappa.example.com', 'deals-corp@kappa.example.com', 'kappa-deals-corp')",
        shared_uid,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'deals-corp@kappa.example.com', $2)"#,
        shared_macro,
        shared_uid,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro,
    )
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
           VALUES ($1, $2, 'fa_kappa_deals_corp', 'deals-corp@kappa.example.com', 'GMAIL', TRUE)"#,
    )
    .bind(shared_link)
    .bind(shared_macro)
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ('macro|ari@kappa.example.com', $1, $2)",
        shared_macro,
        shared_link,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, mode, enabled) VALUES ($1, $2, 'shared', $3, 'all', TRUE)",
        team,
        shared_macro,
        shared_link,
    )
    .execute(&pool)
    .await?;

    // Seed two threads in deals-corp@kappa.example.com touching visible contact exec@kappa.example.com:
    // 1. `internal_corp`: exec@kappa.example.com -> deals-corp@kappa.example.com (purely internal!)
    // 2. `external_corp`: exec@kappa.example.com -> deals-corp@kappa.example.com, cc carol@acme.example.com
    let exec_ec = Uuid::now_v7();
    let deals_ec = Uuid::now_v7();
    let carol_ec = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_contacts (id, link_id, email_address) VALUES
           ($1, $4, 'exec@kappa.example.com'),
           ($2, $4, 'deals-corp@kappa.example.com'),
           ($3, $4, 'carol@acme.example.com')"#,
        exec_ec,
        deals_ec,
        carol_ec,
        shared_link,
    )
    .execute(&pool)
    .await?;

    let internal_tid = Uuid::now_v7();
    let internal_mid = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, latest_inbound_message_ts, latest_non_spam_message_ts)
           VALUES ($1, 'kappa:internal_corp', $2, TRUE, '2026-01-12'::timestamptz, '2026-01-12'::timestamptz)"#,
        internal_tid,
        shared_link,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, provider_id, from_contact_id, subject, is_sent, is_draft, internal_date_ts, global_id)
           VALUES ($1, $2, $3, 'kappa-m:internal_corp', $4, 'internal_corp', FALSE, FALSE, '2026-01-12'::timestamptz, '<internal_corp@kappa.example.com>')"#,
        internal_mid,
        internal_tid,
        shared_link,
        exec_ec,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, 'TO')",
        internal_mid,
        deals_ec,
    )
    .execute(&pool)
    .await?;

    let external_tid = Uuid::now_v7();
    let external_mid = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, latest_inbound_message_ts, latest_non_spam_message_ts)
           VALUES ($1, 'kappa:external_corp', $2, TRUE, '2026-01-11'::timestamptz, '2026-01-11'::timestamptz)"#,
        external_tid,
        shared_link,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, provider_id, from_contact_id, subject, is_sent, is_draft, internal_date_ts, global_id)
           VALUES ($1, $2, $3, 'kappa-m:external_corp', $4, 'external_corp', FALSE, FALSE, '2026-01-11'::timestamptz, '<external_corp@kappa.example.com>')"#,
        external_mid,
        external_tid,
        shared_link,
        exec_ec,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type) VALUES ($1, $2, 'TO'), ($1, $3, 'CC')",
        external_mid,
        deals_ec,
        carol_ec,
    )
    .execute(&pool)
    .await?;

    let exec_filter = contact(&["exec@kappa.example.com"]);
    assert_eq!(
        listed(&pool, &contractor_link_str, contractor, &exec_filter).await?,
        vec!["external_corp"]
    );
    Ok(())
}

/// No reader lists Macro's sign-in mail on the macro.com record, from any
/// sign-in sender in any case, or a reply to it, not even its recipient: it
/// carries a code that signs them in. Other mail from that domain still lists for everyone.
/// When this fails a teammate can read a code that signs in as the
/// recipient.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_crm_hidden_contacts", "email_crm_sign_in")
    )
)]
async fn nobody_lists_macro_sign_in_mail(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let macro_com = company(&["macro.com"]);
    assert_eq!(
        [
            listed(&pool, OLGA_LINK, "macro|olga@kappa.example.com", &macro_com).await?,
            listed(&pool, ARI_LINK, "macro|ari@kappa.example.com", &macro_com).await?,
            listed(&pool, MIA_LINK, "macro|mia@kappa.example.com", &macro_com).await?,
        ],
        [vec!["macro_news"], vec!["macro_news"], vec!["macro_news"]]
    );
    Ok(())
}
