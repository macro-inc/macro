use crate::companies_repo::CompaniesRepositoryImpl;
use crm_core::{
    companies_repo::{CompaniesRepository, CrmCompanyListSort, CrmCompanySoupCursor},
    contact_listing::{
        CrmContactForSoup, CrmContactListQuery, CrmContactListScope, CrmContactListing,
    },
};
use filter_ast::Expr;
use item_filters::ast::crm_contact::CrmContactLiteral as Contact;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

const VIEWER: &str = "macro|viewer@test.com";
fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}
fn request(filter: Expr<Contact>) -> CrmContactListQuery {
    CrmContactListQuery {
        filter,
        sort: CrmCompanyListSort::UpdatedAt,
        cursor: None,
        ascending: false,
        limit: 100,
        listing: CrmContactListing::Page,
    }
}
fn ids(rows: &[CrmContactForSoup]) -> Vec<Uuid> {
    rows.iter().map(|row| row.contact.id).collect()
}
async fn list(repo: &CompaniesRepositoryImpl, filter: Expr<Contact>) -> Vec<CrmContactForSoup> {
    repo.list_contacts_for_soup(
        CrmContactListScope::Viewer(VIEWER),
        VIEWER,
        &request(filter),
    )
    .await
    .unwrap()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn combines_authorized_teams_before_collapsing_email(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool);
    let rows = list(&repo, Expr::val(Contact::Include)).await;
    assert_eq!(ids(&rows), [1009, 1011, 1005, 1004, 1010].map(id));
    assert_eq!(rows[1].team_id, id(11));
    assert_eq!(
        rows[1].company_name.as_deref().map(str::to_owned),
        Some("Company 101".to_owned())
    );
    assert!(
        list(&repo, Expr::val(Contact::TeamId(id(14))))
            .await
            .is_empty()
    );
    assert_eq!(
        ids(&list(&repo, Expr::val(Contact::TeamId(id(13)))).await),
        [id(1009)]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn filters_team_records_before_deduplication_and_preserves_exact_ids(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool);
    assert_eq!(
        ids(&list(
            &repo,
            Expr::val(Contact::Email("  pat@EXAMPLE.com ".into()))
        )
        .await),
        [id(1011)]
    );
    assert_eq!(
        ids(&list(&repo, Expr::val(Contact::TeamId(id(12)))).await),
        [id(1002), id(1005)]
    );
    assert_eq!(
        ids(&list(
            &repo,
            Expr::and(
                Expr::val(Contact::CompanyId(id(101))),
                Expr::val(Contact::Search("OLD PAT".into()))
            )
        )
        .await),
        [id(1001)]
    );
    let records = list(
        &repo,
        Expr::or(
            Expr::val(Contact::Id(id(1001))),
            Expr::val(Contact::Id(id(1002))),
        ),
    )
    .await;
    assert_eq!(ids(&records), [id(1002), id(1001)]);
    assert!(
        list(&repo, Expr::val(Contact::Search("%' OR TRUE --".into())))
            .await
            .is_empty()
    );
    assert!(
        list(&repo, Expr::val(Contact::Search("_".into())))
            .await
            .is_empty()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn hidden_access_uses_each_owning_teams_role(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool);
    assert_eq!(
        ids(&list(&repo, Expr::val(Contact::Hidden(true))).await),
        [id(1006), id(1008)]
    );
    assert_eq!(
        ids(&list(&repo, Expr::is_not(Expr::val(Contact::Hidden(false)))).await),
        [id(1006), id(1008)]
    );
    assert!(
        list(&repo, Expr::val(Contact::Id(id(1007))))
            .await
            .is_empty()
    );
    assert_eq!(
        ids(&list(&repo, Expr::val(Contact::Id(id(1006)))).await),
        [id(1006)]
    );
    let rows = repo
        .list_contacts_for_soup(
            CrmContactListScope::Team {
                team_id: id(12),
                include_hidden: false,
            },
            VIEWER,
            &request(Expr::val(Contact::Include)),
        )
        .await
        .unwrap();
    assert_eq!(ids(&rows), [id(1002), id(1005)]);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn keyset_pages_never_repeat_or_skip_deduplicated_contacts(pool: PgPool) {
    let repo = CompaniesRepositoryImpl::new(pool);
    for ascending in [false, true] {
        for sort in [
            CrmCompanyListSort::CreatedAt,
            CrmCompanyListSort::UpdatedAt,
            CrmCompanyListSort::ViewedAt,
            CrmCompanyListSort::ViewedUpdated,
        ] {
            let mut query = request(Expr::val(Contact::Include));
            query.sort = sort;
            query.ascending = ascending;
            let expected = repo
                .list_contacts_for_soup(CrmContactListScope::Viewer(VIEWER), VIEWER, &query)
                .await
                .unwrap();
            query.limit = 1;
            let mut found = Vec::new();
            for _ in 0..10 {
                let page = repo
                    .list_contacts_for_soup(CrmContactListScope::Viewer(VIEWER), VIEWER, &query)
                    .await
                    .unwrap();
                let Some(row) = page.last() else { break };
                query.cursor = Some(CrmCompanySoupCursor {
                    last_id: row.contact.id,
                    last_name: None,
                    last_sort_ts: match sort {
                        CrmCompanyListSort::CreatedAt => row.contact.first_interaction,
                        CrmCompanyListSort::UpdatedAt => row.contact.last_interaction,
                        CrmCompanyListSort::ViewedAt => row.viewed_at.unwrap_or_default(),
                        CrmCompanyListSort::ViewedUpdated => {
                            row.viewed_at.unwrap_or(row.contact.last_interaction)
                        }
                        CrmCompanyListSort::Name { .. } => {
                            unreachable!("this walk reads timestamp sorts")
                        }
                    },
                });
                found.extend(ids(&page));
            }
            assert_eq!(found, ids(&expected));
        }
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn email_less_contacts_never_collapse(pool: PgPool) {
    for contact in [id(2001), id(2002)] {
        sqlx::query(
            "INSERT INTO crm_contacts (id, company_id, email, name, first_interaction, last_interaction, manually_created)
             VALUES ($1, $2, NULL, 'Solo', now(), now(), TRUE)",
        )
        .bind(contact)
        .bind(id(101))
        .execute(&pool)
        .await
        .unwrap();
    }
    let repo = CompaniesRepositoryImpl::new(pool);
    let rows = list(&repo, Expr::val(Contact::CompanyId(id(101)))).await;
    let listed = ids(&rows);
    assert!(listed.contains(&id(2001)) && listed.contains(&id(2002)));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn negated_email_filters_keep_email_less_contacts(pool: PgPool) {
    sqlx::query(
        "INSERT INTO crm_contacts (id, company_id, email, name, first_interaction, last_interaction, manually_created)
         VALUES ($1, $2, NULL, 'Solo', now(), now(), TRUE)",
    )
    .bind(id(2001))
    .bind(id(101))
    .execute(&pool)
    .await
    .unwrap();
    let repo = CompaniesRepositoryImpl::new(pool);
    let not_email = Expr::is_not(Expr::val(Contact::Email("pat@example.com".into())));
    assert!(ids(&list(&repo, not_email).await).contains(&id(2001)));
    let not_search = Expr::is_not(Expr::val(Contact::Search("pat".into())));
    assert!(ids(&list(&repo, not_search).await).contains(&id(2001)));
    let email = Expr::val(Contact::Email("pat@example.com".into()));
    assert!(!ids(&list(&repo, email).await).contains(&id(2001)));
}

/// `SoupItem::name` for a contact: the trimmed name, else the address.
fn shown_name(row: &CrmContactForSoup) -> Option<String> {
    row.contact
        .name
        .as_deref()
        .map(|name| name.trim_matches(' '))
        .filter(|name| !name.is_empty())
        .or(row.contact.email.as_deref())
        .map(str::to_owned)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn name_sort_orders_contacts_by_the_name_the_list_shows(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    super::helpers::seed_team(&pool, team, "macro|owner@example.com").await?;
    let contact = |name: Option<&'static str>, email: Option<&'static str>, day: u32| {
        let pool = pool.clone();
        async move {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO crm_contacts (id, team_id, email, name, first_interaction, last_interaction)
                 VALUES ($1, $2, $3, $4, $5, $5)",
            )
            .bind(id)
            .bind(team)
            .bind(email)
            .bind(name)
            .bind(chrono::DateTime::<chrono::Utc>::from_timestamp(i64::from(day) * 86_400, 0))
            .execute(&pool)
            .await
            .map(|_| id)
        }
    };
    let ann = contact(Some("ann"), Some("zed@example.com"), 1).await?;
    // A blank name shows the address, as does a missing one.
    let bob = contact(Some("   "), Some("bob@example.com"), 1).await?;
    let carl = contact(None, Some("Carl@Example.com"), 1).await?;
    let dora = contact(Some("Dora"), Some("d@example.com"), 1).await?;
    // ICU's root order puts É with e; byte order would put it after z.
    let eva = contact(Some("Éva"), Some("e@example.com"), 1).await?;
    // Equal names: the newest interaction first in both directions.
    let frank_old = contact(Some("Frank"), Some("f1@example.com"), 2).await?;
    let frank_new = contact(Some("frank"), Some("f2@example.com"), 3).await?;
    // Nothing to show: last in both directions.
    let unnamed = contact(None, None, 1).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let scope = || CrmContactListScope::Team {
        team_id: team,
        include_hidden: false,
    };
    let a_to_z = [ann, bob, carl, dora, eva, frank_new, frank_old, unnamed];
    let z_to_a = [frank_new, frank_old, eva, dora, carl, bob, ann, unnamed];
    for (ascending, want) in [(true, a_to_z), (false, z_to_a)] {
        let mut query = request(Expr::val(Contact::Include));
        query.sort = CrmCompanyListSort::Name { ascending };
        assert_eq!(
            ids(&repo.list_contacts_for_soup(scope(), VIEWER, &query).await?),
            want,
            "ascending={ascending}"
        );

        // Every page size walks the same order, none repeated or skipped.
        for limit in [1, 2, 3] {
            query.limit = limit;
            query.cursor = None;
            let mut found = Vec::new();
            for _ in 0..10 {
                let page = repo.list_contacts_for_soup(scope(), VIEWER, &query).await?;
                let Some(row) = page.last() else { break };
                query.cursor = Some(CrmCompanySoupCursor {
                    last_sort_ts: row.contact.last_interaction,
                    last_id: row.contact.id,
                    last_name: shown_name(row),
                });
                found.extend(ids(&page));
            }
            assert_eq!(found, want, "ascending={ascending} limit={limit}");
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_contacts_and_private_parents_are_owner_only_and_do_not_shadow_team_duplicates(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|contact-soup-owner@example.com";
    let other = "macro|contact-soup-other@example.com";
    let admin = "macro|contact-soup-admin@example.com";
    super::helpers::seed_team(&pool, team, owner).await?;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, 'member', TRUE)")
        .bind(team)
        .bind(owner)
        .execute(&pool)
        .await?;
    for (member, email, role) in [
        (other, "contact-soup-other@example.com", "member"),
        (admin, "contact-soup-admin@example.com", "owner"),
    ] {
        let uid = Uuid::now_v7();
        sqlx::query("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $4)")
            .bind(uid)
            .bind(member)
            .bind(email)
            .bind(format!("cus_{uid}"))
            .execute(&pool)
            .await?;
        sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#)
            .bind(member)
            .bind(email)
            .bind(uid)
            .execute(&pool)
            .await?;
        sqlx::query("INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, $3::team_role, TRUE)")
            .bind(team)
            .bind(member)
            .bind(role)
            .execute(&pool)
            .await?;
    }

    let team_co = super::helpers::insert_company(&pool, team, true, &["team.example.com"]).await?;
    let owner_priv_co =
        super::helpers::insert_company(&pool, team, true, &["owner-priv.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(owner_priv_co)
        .bind(owner)
        .execute(&pool)
        .await?;
    let other_priv_co =
        super::helpers::insert_company(&pool, team, true, &["other-priv.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(other_priv_co)
        .bind(other)
        .execute(&pool)
        .await?;

    let insert_contact = |company_id: Option<Uuid>,
                          email: &'static str,
                          visibility: &'static str,
                          user_id: Option<&'static str>,
                          day: i64| {
        let pool = pool.clone();
        async move {
            let id = Uuid::now_v7();
            let at = chrono::DateTime::<chrono::Utc>::from_timestamp(day * 86_400, 0).unwrap();
            sqlx::query(
                "INSERT INTO crm_contacts (id, team_id, company_id, email, name, visibility, user_id, first_interaction, last_interaction)
                 VALUES ($1, $2, $3, $4, $4, $5, $6, $7, $7)",
            )
            .bind(id)
            .bind(team)
            .bind(company_id)
            .bind(email)
            .bind(visibility)
            .bind(user_id)
            .bind(at)
            .execute(&pool)
            .await?;
            Ok::<_, sqlx::Error>(id)
        }
    };

    let team_dup_older = insert_contact(Some(team_co), "dup@example.com", "team", None, 1).await?;
    let other_priv_dup_newer = insert_contact(
        Some(other_priv_co),
        "dup@example.com",
        "private",
        Some(other),
        5,
    )
    .await?;
    let owner_priv =
        insert_contact(None, "owner-only@example.com", "private", Some(owner), 3).await?;
    let owner_inherited = insert_contact(
        Some(owner_priv_co),
        "child@owner-priv.example.com",
        "team",
        None,
        4,
    )
    .await?;
    let other_inherited = insert_contact(
        Some(other_priv_co),
        "child@other-priv.example.com",
        "team",
        None,
        2,
    )
    .await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let browse = request(Expr::val(Contact::Include));

    // Owner sees their own private/inherited contacts AND the older Team duplicate
    // (never shadowed by another member's newer private contact at dup@example.com).
    let mut owner_ids = ids(&repo
        .list_contacts_for_soup(CrmContactListScope::Viewer(owner), owner, &browse)
        .await?);
    owner_ids.sort();
    let mut owner_want = vec![team_dup_older, owner_priv, owner_inherited];
    owner_want.sort();
    assert_eq!(owner_ids, owner_want);

    // Other member's newer private duplicate wins dedup for them, without seeing owner's.
    let mut other_ids = ids(&repo
        .list_contacts_for_soup(CrmContactListScope::Viewer(other), other, &browse)
        .await?);
    other_ids.sort();
    let mut other_want = vec![other_priv_dup_newer, other_inherited];
    other_want.sort();
    assert_eq!(other_ids, other_want);

    // Admin and Team-scoped bot see only Team-visible contacts, even on explicit-ID hydration.
    let all_explicit = Expr::or(
        Expr::or(
            Expr::val(Contact::Id(team_dup_older)),
            Expr::val(Contact::Id(other_priv_dup_newer)),
        ),
        Expr::or(
            Expr::val(Contact::Id(owner_priv)),
            Expr::or(
                Expr::val(Contact::Id(owner_inherited)),
                Expr::val(Contact::Id(other_inherited)),
            ),
        ),
    );
    for scope in [
        CrmContactListScope::Viewer(admin),
        CrmContactListScope::Team {
            team_id: team,
            include_hidden: true,
        },
    ] {
        assert_eq!(
            ids(&repo.list_contacts_for_soup(scope, admin, &browse).await?),
            vec![team_dup_older]
        );
        assert_eq!(
            ids(&repo
                .list_contacts_for_soup(scope, admin, &request(all_explicit.clone()))
                .await?),
            vec![team_dup_older]
        );
    }
    Ok(())
}

/// A sync membership listing reads the records a page reads, in the same
/// order and with the same cursor, without what only the list shows.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("fixtures/contact_listing.sql")
)]
async fn a_membership_listing_reads_the_pages_records_without_list_fields(pool: PgPool) {
    sqlx::query!(
        "INSERT INTO crm_contact_phones (contact_id, phone, source) VALUES ($1, '+12025550100', 'manual')",
        id(1011)
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = CompaniesRepositoryImpl::new(pool);
    let kept = |row: &CrmContactForSoup| {
        (
            row.contact.id,
            row.contact.company_id,
            row.team_id,
            row.contact.hidden,
            row.private,
            row.contact.first_interaction,
            row.contact.last_interaction,
            row.contact.created_at,
            row.contact.updated_at,
            row.viewed_at,
        )
    };
    let mut page_lists_fields = false;
    for ascending in [false, true] {
        for sort in [
            CrmCompanyListSort::CreatedAt,
            CrmCompanyListSort::UpdatedAt,
            CrmCompanyListSort::ViewedAt,
            CrmCompanyListSort::ViewedUpdated,
        ] {
            let mut query = request(Expr::val(Contact::Include));
            query.sort = sort;
            query.ascending = ascending;
            let page = repo
                .list_contacts_for_soup(CrmContactListScope::Viewer(VIEWER), VIEWER, &query)
                .await
                .unwrap();
            query.listing = CrmContactListing::SyncMembership;
            let membership = repo
                .list_contacts_for_soup(CrmContactListScope::Viewer(VIEWER), VIEWER, &query)
                .await
                .unwrap();
            assert_eq!(
                membership.iter().map(kept).collect::<Vec<_>>(),
                page.iter().map(kept).collect::<Vec<_>>(),
                "{sort:?} ascending {ascending}"
            );
            assert!(membership.iter().all(|row| {
                row.company_name.is_none()
                    && row.contact.emails.is_empty()
                    && row.contact.phones.is_empty()
                    && row.contact.company_domain_emails.is_empty()
            }));
            page_lists_fields |= page.iter().any(|row| {
                row.company_name.is_some()
                    && !row.contact.emails.is_empty()
                    && !row.contact.phones.is_empty()
            });

            query.limit = 2;
            let mut walked = Vec::new();
            for _ in 0..10 {
                let chunk = repo
                    .list_contacts_for_soup(CrmContactListScope::Viewer(VIEWER), VIEWER, &query)
                    .await
                    .unwrap();
                let Some(row) = chunk.last() else { break };
                query.cursor = Some(CrmCompanySoupCursor {
                    last_id: row.contact.id,
                    last_name: None,
                    last_sort_ts: match sort {
                        CrmCompanyListSort::CreatedAt => row.contact.first_interaction,
                        CrmCompanyListSort::UpdatedAt => row.contact.last_interaction,
                        CrmCompanyListSort::ViewedAt => row.viewed_at.unwrap_or_default(),
                        CrmCompanyListSort::ViewedUpdated => {
                            row.viewed_at.unwrap_or(row.contact.last_interaction)
                        }
                        CrmCompanyListSort::Name { .. } => {
                            unreachable!("this walk reads timestamp sorts")
                        }
                    },
                });
                walked.extend(ids(&chunk));
            }
            assert_eq!(walked, ids(&page), "{sort:?} ascending {ascending}");
        }
    }
    assert!(
        page_lists_fields,
        "the fixture shows no list fields to leave out"
    );
}
