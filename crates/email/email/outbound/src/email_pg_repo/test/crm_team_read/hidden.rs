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
