use super::helpers::*;
use crate::companies_repo::*;
use chrono::{DateTime, Utc};
use crm_core::companies_repo::*;
use crm_core::model::CrmCompanyForSoup;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

const VIEWER: &str = "macro|viewer@example.com";
const CRM_COMPANY: &str = "crm_company";
const ALL_SORTS: [CrmCompanyListSort; 6] = [
    CrmCompanyListSort::UpdatedAt,
    CrmCompanyListSort::CreatedAt,
    CrmCompanyListSort::ViewedAt,
    CrmCompanyListSort::ViewedUpdated,
    CrmCompanyListSort::Name { ascending: true },
    CrmCompanyListSort::Name { ascending: false },
];

/// Whole hours, so the values survive `UserHistory`'s millisecond
/// timestamps and the cursor compare unchanged.
fn ts(day: u32, hour: u32) -> DateTime<Utc> {
    format!("2024-01-{day:02}T{hour:02}:00:00Z")
        .parse()
        .expect("valid RFC 3339 timestamp")
}

fn ids(page: &[CrmCompanyForSoup]) -> Vec<Uuid> {
    page.iter().map(|c| c.company.id).collect()
}

async fn insert_company_at(
    pool: &PgPool,
    team_id: Uuid,
    domain: &str,
    first_interaction: DateTime<Utc>,
    last_interaction: DateTime<Utc>,
) -> sqlx::Result<Uuid> {
    let id = insert_company(pool, team_id, true, &[domain]).await?;
    sqlx::query(
        r#"UPDATE crm_companies
           SET first_interaction = $2, last_interaction = $3
           WHERE id = $1"#,
    )
    .bind(id)
    .bind(first_interaction)
    .bind(last_interaction)
    .execute(pool)
    .await?;
    Ok(id)
}

async fn record_history(
    pool: &PgPool,
    user_id: &str,
    item_type: &str,
    item_id: Uuid,
    at: DateTime<Utc>,
) -> sqlx::Result<()> {
    sqlx::query(
        r#"INSERT INTO "UserHistory" ("userId", "itemId", "itemType", "createdAt", "updatedAt")
           VALUES ($1, $2, $3, $4, $4)"#,
    )
    .bind(user_id)
    .bind(item_id.to_string())
    .bind(item_type)
    .bind(at)
    .execute(pool)
    .await?;
    Ok(())
}

/// Pages through `VIEWER`'s list the way the soup paginator does: each
/// cursor is the last row's sort timestamp (`SoupItem::cursor_timestamp`)
/// and id.
async fn walk(
    repo: &CompaniesRepositoryImpl,
    team: &Uuid,
    sort: CrmCompanyListSort,
    limit: i64,
) -> anyhow::Result<Vec<Uuid>> {
    walk_matching(repo, team, sort, limit, None).await
}

/// [`walk`] over the companies a search matches.
async fn walk_matching(
    repo: &CompaniesRepositoryImpl,
    team: &Uuid,
    sort: CrmCompanyListSort,
    limit: i64,
    search: Option<&str>,
) -> anyhow::Result<Vec<Uuid>> {
    let mut seen = Vec::new();
    let mut cursor = None;
    for _ in 0..20 {
        let page = repo
            .list_companies_for_soup_for_viewer(
                team,
                VIEWER,
                None,
                &[],
                CrmCompanyHiddenFilter::VisibleOnly,
                search,
                sort,
                cursor,
                limit,
            )
            .await?;
        seen.extend(ids(&page));
        let Some(last) = page.last() else {
            break;
        };
        if i64::try_from(page.len())? < limit {
            break;
        }
        let last_sort_ts = match sort {
            CrmCompanyListSort::UpdatedAt | CrmCompanyListSort::Name { .. } => {
                last.company.updated_at
            }
            CrmCompanyListSort::CreatedAt => last.company.created_at,
            CrmCompanyListSort::ViewedAt => last.viewed_at.unwrap_or_default(),
            CrmCompanyListSort::ViewedUpdated => last.viewed_at.unwrap_or(last.company.updated_at),
        };
        // `SoupItem::name`: the trimmed name, else the primary domain.
        let last_name = matches!(sort, CrmCompanyListSort::Name { .. })
            .then(|| {
                last.name
                    .as_deref()
                    .map(|name| name.trim_matches(' '))
                    .filter(|name| !name.is_empty())
                    .or(last.company.domains.first().map(|d| d.domain.as_str()))
                    .map(str::to_owned)
            })
            .flatten();
        cursor = Some(CrmCompanySoupCursor {
            last_sort_ts,
            last_id: last.company.id,
            last_name,
        });
    }
    Ok(seen)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_includes_companies_without_legacy_settings(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@test.com";
    seed_team(&pool, team, owner).await?;
    // Viewing company records does not require email contribution consent.
    insert_company(&pool, team, true, &["acme.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let result = repo
        .list_companies_for_soup_for_viewer(
            &team,
            "macro|owner@test.com",
            None,
            &[],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            100,
        )
        .await?;
    assert_eq!(result.len(), 1);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_includes_companies_when_legacy_flag_off(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@test.com";
    seed_team(&pool, team, owner).await?;
    sqlx::query(r#"INSERT INTO team_crm_settings (team_id, crm_enabled) VALUES ($1, FALSE)"#)
        .bind(team)
        .execute(&pool)
        .await?;
    let viewed = insert_company(&pool, team, true, &["acme.com"]).await?;
    insert_company(&pool, team, true, &["zeta.com"]).await?;
    record_history(&pool, owner, CRM_COMPANY, viewed, ts(1, 0)).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    for sort in ALL_SORTS {
        let result = repo
            .list_companies_for_soup_for_viewer(
                &team,
                owner,
                None,
                &[],
                CrmCompanyHiddenFilter::VisibleOnly,
                None,
                sort,
                None,
                100,
            )
            .await?;
        assert_eq!(result.len(), 2, "{sort:?}");
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_excludes_hidden_rows(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@test.com";
    seed_team(&pool, team, owner).await?;
    enable_crm_for_team(&pool, team).await?;
    let visible = insert_company(&pool, team, true, &["acme.com"]).await?;
    let hidden = insert_company(&pool, team, true, &["zeta.com"]).await?;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(hidden)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let result = repo
        .list_companies_for_soup_for_viewer(
            &team,
            "macro|owner@test.com",
            None,
            &[],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            100,
        )
        .await?;
    let ids: Vec<Uuid> = result.iter().map(|c| c.company.id).collect();
    assert_eq!(ids, vec![visible], "hidden = TRUE rows must not appear");
    // The visible row must have its domains hydrated.
    assert_eq!(result[0].company.domains.len(), 1);
    assert_eq!(result[0].company.domains[0].domain, "acme.com");
    // No directory row for acme.com — both display fields should be None.
    assert_eq!(result[0].name, None);
    assert_eq!(result[0].description, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_returns_hidden_when_hidden_true(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@test.com";
    seed_team(&pool, team, owner).await?;
    enable_crm_for_team(&pool, team).await?;
    let visible = insert_company(&pool, team, true, &["acme.com"]).await?;
    let hidden = insert_company(&pool, team, true, &["zeta.com"]).await?;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(hidden)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool);

    let hidden_only = repo
        .list_companies_for_soup_for_viewer(
            &team,
            "macro|owner@test.com",
            None,
            &[],
            CrmCompanyHiddenFilter::HiddenOnly,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            100,
        )
        .await?;
    let ids: Vec<Uuid> = hidden_only.iter().map(|c| c.company.id).collect();
    assert_eq!(ids, vec![hidden], "HiddenOnly must return only hidden rows");

    let visible_only_explicit = repo
        .list_companies_for_soup_for_viewer(
            &team,
            "macro|owner@test.com",
            None,
            &[],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            100,
        )
        .await?;
    let ids: Vec<Uuid> = visible_only_explicit.iter().map(|c| c.company.id).collect();
    assert_eq!(
        ids,
        vec![visible],
        "VisibleOnly must return only visible rows",
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_hydrates_name_and_description_from_directory(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@test.com";
    seed_team(&pool, team, owner).await?;
    enable_crm_for_team(&pool, team).await?;
    insert_company(&pool, team, true, &["acme.com", "acmecorp.com"]).await?;
    // Directory row only on the primary — secondary must not be picked.
    sqlx::query(
        r#"INSERT INTO crm_domain_directory (domain, name, description)
           VALUES ($1, $2, $3)"#,
    )
    .bind("acme.com")
    .bind("Acme Inc.")
    .bind("Maker of rocket-powered roller skates.")
    .execute(&pool)
    .await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let result = repo
        .list_companies_for_soup_for_viewer(
            &team,
            "macro|owner@test.com",
            None,
            &[],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            100,
        )
        .await?;
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].name.as_deref(), Some("Acme Inc."));
    assert_eq!(
        result[0].description.as_deref(),
        Some("Maker of rocket-powered roller skates.")
    );
    // Domain order is by created_at ASC; both should be present.
    assert_eq!(result[0].company.domains.len(), 2);
    assert_eq!(result[0].company.domains[0].domain, "acme.com");
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_returns_none_for_negative_cache_directory_row(
    pool: PgPool,
) -> anyhow::Result<()> {
    // Negative-cache directory row (NULL name/description) → soup
    // surfaces as None, not Some("").
    let team = Uuid::now_v7();
    let owner = "macro|owner@test.com";
    seed_team(&pool, team, owner).await?;
    enable_crm_for_team(&pool, team).await?;
    insert_company(&pool, team, true, &["acme.com"]).await?;
    sqlx::query(
        r#"INSERT INTO crm_domain_directory (domain, name, description)
           VALUES ($1, NULL, NULL)"#,
    )
    .bind("acme.com")
    .execute(&pool)
    .await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let result = repo
        .list_companies_for_soup_for_viewer(
            &team,
            "macro|owner@test.com",
            None,
            &[],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            100,
        )
        .await?;
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].name, None);
    assert_eq!(result[0].description, None);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_filters_by_company_ids_when_non_empty(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@test.com";
    seed_team(&pool, team, owner).await?;
    enable_crm_for_team(&pool, team).await?;
    let wanted = insert_company(&pool, team, true, &["acme.com"]).await?;
    let _other = insert_company(&pool, team, true, &["zeta.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let result = repo
        .list_companies_for_soup_for_viewer(
            &team,
            "macro|owner@test.com",
            None,
            &[wanted],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            100,
        )
        .await?;
    let ids: Vec<Uuid> = result.iter().map(|c| c.company.id).collect();
    assert_eq!(ids, vec![wanted]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_does_not_leak_other_team_rows(pool: PgPool) -> anyhow::Result<()> {
    let team_a = Uuid::now_v7();
    let team_b = Uuid::now_v7();
    seed_team(&pool, team_a, "macro|a@test.com").await?;
    seed_team(&pool, team_b, "macro|b@test.com").await?;
    enable_crm_for_team(&pool, team_a).await?;
    enable_crm_for_team(&pool, team_b).await?;
    insert_company(&pool, team_a, true, &["acme.com"]).await?;
    let b_only = insert_company(&pool, team_b, true, &["zeta.com"]).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let result = repo
        .list_companies_for_soup_for_viewer(
            &team_b,
            "macro|b@test.com",
            None,
            &[],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::UpdatedAt,
            None,
            100,
        )
        .await?;
    let ids: Vec<Uuid> = result.iter().map(|c| c.company.id).collect();
    assert_eq!(ids, vec![b_only]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_paginates_past_cursor(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@test.com").await?;
    enable_crm_for_team(&pool, team).await?;

    // Five companies with strictly increasing interaction timestamps.
    // Parsed (not `now()`) so they carry no sub-microsecond precision
    // that Postgres would truncate out from under the cursor compare.
    let mut companies = Vec::new();
    for day in 1..=5 {
        let domain = format!("c{day}.com");
        let id = insert_company(&pool, team, true, &[domain.as_str()]).await?;
        let ts: chrono::DateTime<chrono::Utc> = format!("2024-01-0{day}T00:00:00Z").parse()?;
        sqlx::query(
            r#"UPDATE crm_companies
               SET first_interaction = $2, last_interaction = $2
               WHERE id = $1"#,
        )
        .bind(id)
        .bind(ts)
        .execute(&pool)
        .await?;
        companies.push(id);
    }
    // Descending by timestamp → newest (day 5) first.
    let expected: Vec<Uuid> = companies.iter().rev().copied().collect();

    let repo = CompaniesRepositoryImpl::new(pool);

    // Walk every page with limit=2, threading the keyset cursor from the
    // last row of each page — exactly how the soup paginator drives it.
    let mut seen: Vec<Uuid> = Vec::new();
    let mut cursor: Option<CrmCompanySoupCursor> = None;
    let mut first_page: Vec<Uuid> = Vec::new();
    for page_idx in 0..10 {
        let page = repo
            .list_companies_for_soup_for_viewer(
                &team,
                "macro|owner@test.com",
                None,
                &[],
                CrmCompanyHiddenFilter::VisibleOnly,
                None,
                CrmCompanyListSort::UpdatedAt,
                cursor,
                2,
            )
            .await?;
        if page.is_empty() {
            break;
        }
        let page_ids: Vec<Uuid> = page.iter().map(|c| c.company.id).collect();
        if page_idx == 0 {
            first_page = page_ids.clone();
        } else {
            // Regression: a follow-up page must not re-serve page one.
            // (The pre-fix query ignored the cursor and always did this.)
            assert_ne!(
                page_ids, first_page,
                "cursor did not advance — page {page_idx} repeated the first page"
            );
        }
        let last = page.last().unwrap();
        cursor = Some(CrmCompanySoupCursor {
            last_sort_ts: last.company.updated_at,
            last_id: last.company.id,
            last_name: None,
        });
        let exhausted = page.len() < 2;
        seen.extend(page_ids);
        if exhausted {
            break;
        }
    }

    assert_eq!(
        seen, expected,
        "pagination must yield every company exactly once in descending interaction order"
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_pagination_breaks_ties_on_id(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@test.com").await?;
    enable_crm_for_team(&pool, team).await?;

    // One newest company, then a tied pair, then two older. At limit=2
    // the tied pair straddles the page-1/page-2 boundary, so pagination
    // must lean on the `id` half of the keyset — a timestamp-only seek
    // would skip the second tied row (its ts is not `< cursor_ts`).
    let newest: chrono::DateTime<chrono::Utc> = "2024-01-05T00:00:00Z".parse()?;
    let tie: chrono::DateTime<chrono::Utc> = "2024-01-04T00:00:00Z".parse()?;
    let mid: chrono::DateTime<chrono::Utc> = "2024-01-03T00:00:00Z".parse()?;
    let oldest: chrono::DateTime<chrono::Utc> = "2024-01-02T00:00:00Z".parse()?;

    let mut want: Vec<(chrono::DateTime<chrono::Utc>, Uuid)> = Vec::new();
    for (idx, ts) in [newest, tie, tie, mid, oldest].into_iter().enumerate() {
        let domain = format!("tie{idx}.com");
        let id = insert_company(&pool, team, true, &[domain.as_str()]).await?;
        sqlx::query(
            r#"UPDATE crm_companies
               SET first_interaction = $2, last_interaction = $2
               WHERE id = $1"#,
        )
        .bind(id)
        .bind(ts)
        .execute(&pool)
        .await?;
        want.push((ts, id));
    }
    // Expected DB order: last_interaction DESC, then id DESC. Computed
    // from the ids actually generated, so it holds regardless of which
    // tied row drew the larger uuid.
    want.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let expected: Vec<Uuid> = want.iter().map(|(_, id)| *id).collect();

    let repo = CompaniesRepositoryImpl::new(pool);
    let mut seen: Vec<Uuid> = Vec::new();
    let mut cursor: Option<CrmCompanySoupCursor> = None;
    for _ in 0..10 {
        let page = repo
            .list_companies_for_soup_for_viewer(
                &team,
                "macro|owner@test.com",
                None,
                &[],
                CrmCompanyHiddenFilter::VisibleOnly,
                None,
                CrmCompanyListSort::UpdatedAt,
                cursor,
                2,
            )
            .await?;
        if page.is_empty() {
            break;
        }
        let last = page.last().unwrap();
        cursor = Some(CrmCompanySoupCursor {
            last_sort_ts: last.company.updated_at,
            last_id: last.company.id,
            last_name: None,
        });
        let exhausted = page.len() < 2;
        seen.extend(page.iter().map(|c| c.company.id));
        if exhausted {
            break;
        }
    }

    assert_eq!(
        seen, expected,
        "tied timestamps must paginate by id without skipping or repeating across the boundary"
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_created_at_orders_by_first_interaction(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;
    enable_crm_for_team(&pool, team).await?;

    // First interactions run opposite to last interactions, so a
    // last_interaction order would come out reversed. Two companies tie on
    // first_interaction to exercise the id tiebreak.
    let mut want = Vec::new();
    for (idx, first_day) in [4, 3, 3, 1].into_iter().enumerate() {
        let last_day = 10 + u32::try_from(idx)?;
        let domain = format!("created{idx}.com");
        let id = insert_company_at(&pool, team, &domain, ts(first_day, 0), ts(last_day, 0)).await?;
        want.push((ts(first_day, 0), id));
    }
    want.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let expected: Vec<Uuid> = want.iter().map(|(_, id)| *id).collect();

    let repo = CompaniesRepositoryImpl::new(pool);
    for limit in [1, 2, 100] {
        let seen = walk(&repo, &team, CrmCompanyListSort::CreatedAt, limit).await?;
        assert_eq!(seen, expected, "limit {limit}");
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_interaction_sorts_ignore_views(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;
    enable_crm_for_team(&pool, team).await?;

    // Viewed and never-viewed companies alternate under both interaction
    // sorts, one of each tie on both keys, and every view is newer than every
    // interaction, so sorting a viewed company by its view time misplaces it.
    let mut by_first = Vec::new();
    let mut by_last = Vec::new();
    for (idx, (first_day, last_day, viewed)) in [
        (1, 20, true),
        (2, 19, false),
        (3, 18, true),
        (3, 18, false),
        (5, 16, true),
        (6, 15, false),
    ]
    .into_iter()
    .enumerate()
    {
        let domain = format!("interaction{idx}.com");
        let id = insert_company_at(&pool, team, &domain, ts(first_day, 0), ts(last_day, 0)).await?;
        if viewed {
            let view_day = 25 + u32::try_from(idx)?;
            record_history(&pool, VIEWER, CRM_COMPANY, id, ts(view_day, 0)).await?;
        }
        by_first.push((ts(first_day, 0), id));
        by_last.push((ts(last_day, 0), id));
    }

    let repo = CompaniesRepositoryImpl::new(pool);
    for (sort, mut want) in [
        (CrmCompanyListSort::UpdatedAt, by_last),
        (CrmCompanyListSort::CreatedAt, by_first),
    ] {
        want.sort_by(|a, b| b.cmp(a));
        let expected: Vec<Uuid> = want.into_iter().map(|(_, id)| id).collect();
        for limit in [1, 2, 100] {
            let seen = walk(&repo, &team, sort, limit).await?;
            assert_eq!(seen, expected, "{sort:?} limit {limit}");
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_viewed_sorts_use_only_this_users_company_views(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let other_team = Uuid::now_v7();
    let other_user = "macro|other@example.com";
    seed_team(&pool, team, VIEWER).await?;
    seed_team(&pool, other_team, other_user).await?;
    enable_crm_for_team(&pool, team).await?;
    enable_crm_for_team(&pool, other_team).await?;

    let viewed_old = insert_company_at(&pool, team, "viewed-old.com", ts(1, 0), ts(1, 0)).await?;
    let viewed_new = insert_company_at(&pool, team, "viewed-new.com", ts(1, 0), ts(1, 0)).await?;
    let unviewed_a = insert_company_at(&pool, team, "unviewed-a.com", ts(6, 0), ts(6, 0)).await?;
    let unviewed_b = insert_company_at(&pool, team, "unviewed-b.com", ts(7, 0), ts(7, 0)).await?;
    let elsewhere =
        insert_company_at(&pool, other_team, "elsewhere.com", ts(9, 0), ts(9, 0)).await?;
    record_history(&pool, VIEWER, CRM_COMPANY, viewed_old, ts(2, 0)).await?;
    record_history(&pool, VIEWER, CRM_COMPANY, viewed_new, ts(3, 0)).await?;
    // None of these is this user's view of one of this team's companies.
    record_history(&pool, other_user, CRM_COMPANY, unviewed_a, ts(8, 0)).await?;
    record_history(&pool, VIEWER, "document", unviewed_b, ts(8, 0)).await?;
    record_history(&pool, VIEWER, CRM_COMPANY, elsewhere, ts(8, 0)).await?;

    let repo = CompaniesRepositoryImpl::new(pool);

    // Views newest first, then never-viewed companies by id.
    let viewed_at = repo
        .list_companies_for_soup_for_viewer(
            &team,
            VIEWER,
            None,
            &[],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::ViewedAt,
            None,
            100,
        )
        .await?;
    assert_eq!(
        ids(&viewed_at),
        [
            viewed_new,
            viewed_old,
            unviewed_a.max(unviewed_b),
            unviewed_a.min(unviewed_b)
        ]
    );
    let view_times: Vec<Option<DateTime<Utc>>> = viewed_at.iter().map(|c| c.viewed_at).collect();
    assert_eq!(view_times, [Some(ts(3, 0)), Some(ts(2, 0)), None, None]);

    let after_newest_view = repo
        .list_companies_for_soup_for_viewer(
            &team,
            VIEWER,
            None,
            &[],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::ViewedAt,
            Some(CrmCompanySoupCursor {
                last_sort_ts: ts(3, 0),
                last_id: viewed_new,
                last_name: None,
            }),
            1,
        )
        .await?;
    assert_eq!(ids(&after_newest_view), [viewed_old]);

    // Views stand in for last_interaction.
    let viewed_updated = walk(&repo, &team, CrmCompanyListSort::ViewedUpdated, 100).await?;
    assert_eq!(
        viewed_updated,
        [unviewed_b, unviewed_a, viewed_new, viewed_old]
    );

    // Every sort reports this user's view time, with or without an id list.
    let want_views = HashMap::from([
        (viewed_old, Some(ts(2, 0))),
        (viewed_new, Some(ts(3, 0))),
        (unviewed_a, None),
        (unviewed_b, None),
    ]);
    let all = [viewed_old, viewed_new, unviewed_a, unviewed_b];
    for sort in ALL_SORTS {
        for company_ids in [&[][..], &all[..]] {
            let page = repo
                .list_companies_for_soup_for_viewer(
                    &team,
                    VIEWER,
                    None,
                    company_ids,
                    CrmCompanyHiddenFilter::VisibleOnly,
                    None,
                    sort,
                    None,
                    100,
                )
                .await?;
            let got: HashMap<Uuid, Option<DateTime<Utc>>> =
                page.iter().map(|c| (c.company.id, c.viewed_at)).collect();
            assert_eq!(got, want_views, "{sort:?} ids={}", company_ids.len());
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_viewed_updated_interleaves_views_and_interactions(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;
    enable_crm_for_team(&pool, team).await?;

    let c1 = insert_company_at(&pool, team, "vu1.com", ts(1, 0), ts(1, 0)).await?;
    let c2 = insert_company_at(&pool, team, "vu2.com", ts(2, 0), ts(2, 0)).await?;
    let c3 = insert_company_at(&pool, team, "vu3.com", ts(3, 0), ts(3, 0)).await?;
    let c4 = insert_company_at(&pool, team, "vu4.com", ts(4, 0), ts(4, 0)).await?;
    // Sort keys: c1 = day 5 (view), c4 = day 4, c2 = day 2, c3 = day 1 noon
    // (a view older than its last interaction still replaces it).
    record_history(&pool, VIEWER, CRM_COMPANY, c1, ts(5, 0)).await?;
    record_history(&pool, VIEWER, CRM_COMPANY, c3, ts(1, 12)).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    for limit in [1, 2, 100] {
        let seen = walk(&repo, &team, CrmCompanyListSort::ViewedUpdated, limit).await?;
        assert_eq!(seen, [c1, c4, c2, c3], "limit {limit}");
    }

    // An explicit id list keeps each sort's order, the limit, and the cursor.
    let subset = [c3, c4, c1];
    let after_c1 = CrmCompanySoupCursor {
        last_sort_ts: ts(5, 0),
        last_id: c1,
        last_name: None,
    };
    for (sort, cursor, limit, want) in [
        (
            CrmCompanyListSort::ViewedUpdated,
            None,
            100,
            vec![c1, c4, c3],
        ),
        (CrmCompanyListSort::ViewedAt, None, 100, vec![c1, c3, c4]),
        (CrmCompanyListSort::UpdatedAt, None, 100, vec![c4, c3, c1]),
        (CrmCompanyListSort::ViewedUpdated, None, 2, vec![c1, c4]),
        (
            CrmCompanyListSort::ViewedUpdated,
            Some(after_c1),
            100,
            vec![c4, c3],
        ),
    ] {
        for request_size in [subset.len(), 500, 501] {
            let subset = subset
                .iter()
                .copied()
                .cycle()
                .take(request_size)
                .collect::<Vec<_>>();
            let page = repo
                .list_companies_for_soup_for_viewer(
                    &team,
                    VIEWER,
                    None,
                    &subset,
                    CrmCompanyHiddenFilter::VisibleOnly,
                    None,
                    sort,
                    cursor.clone(),
                    limit,
                )
                .await?;
            assert_eq!(
                ids(&page),
                want,
                "{sort:?} cursor={cursor:?} limit={limit} request_size={request_size}"
            );
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_hidden_filter_applies_to_every_sort(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;
    enable_crm_for_team(&pool, team).await?;

    // A viewed and a never-viewed company on each side of the filter.
    let mut visible = Vec::new();
    let mut hidden = Vec::new();
    for (day, hide, viewed) in [
        (1, false, true),
        (2, false, false),
        (3, true, true),
        (4, true, false),
    ] {
        let domain = format!("hidden{day}.com");
        let id = insert_company_at(&pool, team, &domain, ts(day, 0), ts(day, 0)).await?;
        if viewed {
            record_history(&pool, VIEWER, CRM_COMPANY, id, ts(day, 6)).await?;
        }
        if hide {
            sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
                .bind(id)
                .execute(&pool)
                .await?;
            hidden.push(id);
        } else {
            visible.push(id);
        }
    }
    visible.sort();
    hidden.sort();

    let repo = CompaniesRepositoryImpl::new(pool);
    for sort in ALL_SORTS {
        for (filter, want) in [
            (CrmCompanyHiddenFilter::VisibleOnly, &visible),
            (CrmCompanyHiddenFilter::HiddenOnly, &hidden),
            // Empty company_ids browse branches never leak archived rows even on IncludeHidden.
            (CrmCompanyHiddenFilter::IncludeHidden, &visible),
        ] {
            let page = repo
                .list_companies_for_soup_for_viewer(
                    &team,
                    VIEWER,
                    None,
                    &[],
                    filter,
                    None,
                    sort,
                    None,
                    100,
                )
                .await?;
            let mut got = ids(&page);
            got.sort();
            assert_eq!(&got, want, "{sort:?} hidden={filter:?}");
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_explicit_ids_preserve_set_semantics_and_visibility(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;
    let foreign_team = Uuid::now_v7();
    seed_team(&pool, foreign_team, "macro|foreign@example.com").await?;
    let visible = insert_company_at(&pool, team, "visible.example.com", ts(1, 0), ts(2, 0)).await?;
    let hidden = insert_company_at(&pool, team, "hidden.example.com", ts(2, 0), ts(3, 0)).await?;
    let foreign = insert_company_at(
        &pool,
        foreign_team,
        "foreign.example.com",
        ts(3, 0),
        ts(4, 0),
    )
    .await?;
    sqlx::query!("UPDATE crm_companies SET hidden=TRUE WHERE id=$1", hidden)
        .execute(&pool)
        .await?;
    record_history(&pool, VIEWER, CRM_COMPANY, visible, ts(4, 0)).await?;
    record_history(&pool, VIEWER, CRM_COMPANY, hidden, ts(5, 0)).await?;
    let repo = CompaniesRepositoryImpl::new(pool);
    let requested = [visible, foreign, hidden, visible, hidden, Uuid::now_v7()];
    for request_size in [requested.len(), 500, 501] {
        let requested = requested
            .iter()
            .copied()
            .cycle()
            .take(request_size)
            .collect::<Vec<_>>();
        for sort in ALL_SORTS {
            let include_hidden_expected = if request_size > 500 {
                // Both `list_companies_for_soup.sql` and `list_companies_by_name.sql`
                // keep the >500 branch active-only (`COALESCE($5, FALSE)`) so large
                // saved lists preserve the `crm_companies_team_hidden_id_idx` path
                // and enforce the `MAX_EXACT_ID_INCLUDE_HIDDEN = 500` bound in SQL.
                vec![visible]
            } else {
                vec![visible, hidden]
            };
            for (hidden_filter, mut expected) in [
                (CrmCompanyHiddenFilter::VisibleOnly, vec![visible]),
                (CrmCompanyHiddenFilter::HiddenOnly, vec![hidden]),
                (
                    CrmCompanyHiddenFilter::IncludeHidden,
                    include_hidden_expected,
                ),
            ] {
                let page = repo
                    .list_companies_for_soup_for_viewer(
                        &team,
                        VIEWER,
                        None,
                        &requested,
                        hidden_filter,
                        None,
                        sort,
                        None,
                        100,
                    )
                    .await?;
                let mut got = ids(&page);
                got.sort();
                expected.sort();
                assert_eq!(
                    got, expected,
                    "{sort:?} hidden={hidden_filter:?} request_size={request_size}"
                );
                for row in &page {
                    assert_eq!(
                        row.company.domains.len(),
                        1,
                        "duplicate IDs do not repeat domains"
                    );
                }
            }
        }
    }
    Ok(())
}

async fn set_custom_name(pool: &PgPool, company_id: Uuid, name: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE crm_companies SET custom_name = $2 WHERE id = $1")
        .bind(company_id)
        .bind(name)
        .execute(pool)
        .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn name_sort_orders_companies_by_the_name_the_list_shows(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;

    // The primary domain's directory name.
    let alpha = insert_company_at(&pool, team, "alpha.example", ts(1, 0), ts(1, 0)).await?;
    sqlx::query("INSERT INTO crm_domain_directory (domain, name) VALUES ($1, $2)")
        .bind("alpha.example")
        .bind("Alpha Corp")
        .execute(&pool)
        .await?;
    // A custom name wins over the domain.
    let beta = insert_company_at(&pool, team, "zz.example", ts(1, 0), ts(1, 0)).await?;
    set_custom_name(&pool, beta, "beta").await?;
    // No name: the primary domain, not a later one.
    let delta = insert_company_at(&pool, team, "delta.example", ts(1, 0), ts(1, 0)).await?;
    sqlx::query(
        "INSERT INTO crm_domains (company_id, team_id, domain, created_at)
         VALUES ($1, $2, $3, now() + interval '1 day')",
    )
    .bind(delta)
    .bind(team)
    .bind("aaa.example")
    .execute(&pool)
    .await?;
    // ICU's root order puts É with e; byte order would put it after z.
    let eclair = insert_company_at(&pool, team, "x1.example", ts(1, 0), ts(1, 0)).await?;
    set_custom_name(&pool, eclair, "Éclair").await?;
    // Equal names: the newest interaction first in both directions.
    let fox_old = insert_company_at(&pool, team, "x2.example", ts(2, 0), ts(2, 0)).await?;
    set_custom_name(&pool, fox_old, "Foxtrot").await?;
    let fox_new = insert_company_at(&pool, team, "x3.example", ts(3, 0), ts(3, 0)).await?;
    set_custom_name(&pool, fox_new, "FOXTROT").await?;
    // A blank name shows the domain.
    let golf = insert_company_at(&pool, team, "golf.example", ts(1, 0), ts(1, 0)).await?;
    set_custom_name(&pool, golf, "   ").await?;
    // Nothing to show: last in both directions.
    let unnamed = insert_company(&pool, team, true, &[]).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let a_to_z = [alpha, beta, delta, eclair, fox_new, fox_old, golf, unnamed];
    let z_to_a = [golf, fox_new, fox_old, eclair, delta, beta, alpha, unnamed];
    for (ascending, want) in [(true, a_to_z), (false, z_to_a)] {
        let sort = CrmCompanyListSort::Name { ascending };
        // Every page size walks the same order, none repeated or skipped.
        for limit in [1, 2, 3, 100] {
            assert_eq!(
                walk(&repo, &team, sort, limit).await?,
                want,
                "{sort:?} limit {limit}"
            );
        }

        // An explicit id list keeps the order.
        let page = repo
            .list_companies_for_soup_for_viewer(
                &team,
                VIEWER,
                None,
                &[unnamed, beta, alpha],
                CrmCompanyHiddenFilter::VisibleOnly,
                None,
                sort,
                None,
                100,
            )
            .await?;
        let subset: Vec<Uuid> = want
            .into_iter()
            .filter(|id| [unnamed, beta, alpha].contains(id))
            .collect();
        assert_eq!(ids(&page), subset, "{sort:?} explicit ids");
    }

    // Rows still carry every domain, the primary first.
    let page = repo
        .list_companies_for_soup_for_viewer(
            &team,
            VIEWER,
            None,
            &[delta],
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::Name { ascending: true },
            None,
            100,
        )
        .await?;
    let domains: Vec<&str> = page[0]
        .company
        .domains
        .iter()
        .map(|domain| domain.domain.as_str())
        .collect();
    assert_eq!(domains, ["delta.example", "aaa.example"]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn search_keeps_each_sort_and_its_paging(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;

    // Its own name.
    let labs = insert_company_at(&pool, team, "labs.example", ts(1, 0), ts(5, 0)).await?;
    set_custom_name(&pool, labs, "Acme Labs").await?;
    // No name: the primary domain the row shows.
    let tools = insert_company_at(&pool, team, "acmetools.example", ts(2, 0), ts(3, 0)).await?;
    // The domain's directory name.
    let listed = insert_company_at(&pool, team, "listed.example", ts(3, 0), ts(4, 0)).await?;
    sqlx::query("INSERT INTO crm_domain_directory (domain, name) VALUES ($1, $2)")
        .bind("listed.example")
        .bind("ACME Directory")
        .execute(&pool)
        .await?;
    // A later domain, under a name that does not match.
    let zenith = insert_company_at(&pool, team, "zenith.example", ts(4, 0), ts(2, 0)).await?;
    set_custom_name(&pool, zenith, "Zenith").await?;
    sqlx::query(
        "INSERT INTO crm_domains (company_id, team_id, domain, created_at)
         VALUES ($1, $2, $3, now() + interval '1 day')",
    )
    .bind(zenith)
    .bind(team)
    .bind("acme-zenith.example")
    .execute(&pool)
    .await?;
    // Neither matches, nor a hidden company, nor another team's.
    let bolt = insert_company_at(&pool, team, "bolt.example", ts(5, 0), ts(6, 0)).await?;
    set_custom_name(&pool, bolt, "Bolt").await?;
    let hidden = insert_company_at(&pool, team, "acme-hidden.example", ts(6, 0), ts(7, 0)).await?;
    sqlx::query("UPDATE crm_companies SET hidden = true WHERE id = $1")
        .bind(hidden)
        .execute(&pool)
        .await?;
    let other_team = Uuid::now_v7();
    seed_team(&pool, other_team, "macro|other@example.com").await?;
    insert_company_at(&pool, other_team, "acme-other.example", ts(7, 0), ts(8, 0)).await?;
    // The viewer opened two of them.
    record_history(&pool, VIEWER, CRM_COMPANY, zenith, ts(9, 0)).await?;
    record_history(&pool, VIEWER, CRM_COMPANY, tools, ts(8, 0)).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let search = Some("aCmE");
    // ICU's root order puts a space before a letter: "acme directory",
    // "acme labs", "acmetools.example", "zenith".
    let a_to_z = vec![listed, labs, tools, zenith];
    let cases = [
        (
            CrmCompanyListSort::UpdatedAt,
            vec![labs, listed, tools, zenith],
        ),
        (
            CrmCompanyListSort::CreatedAt,
            vec![zenith, listed, tools, labs],
        ),
        (CrmCompanyListSort::Name { ascending: true }, a_to_z.clone()),
        (
            CrmCompanyListSort::Name { ascending: false },
            a_to_z.iter().rev().copied().collect(),
        ),
    ];
    for (sort, want) in cases {
        for limit in [1, 2, 100] {
            assert_eq!(
                walk_matching(&repo, &team, sort, limit, search).await?,
                want,
                "{sort:?} limit {limit}"
            );
        }
    }
    // View times first; unviewed companies only on a first page, newest id first.
    let first_page = |sort| {
        repo.list_companies_for_soup_for_viewer(
            &team,
            VIEWER,
            None,
            &[],
            CrmCompanyHiddenFilter::VisibleOnly,
            search,
            sort,
            None,
            100,
        )
    };
    assert_eq!(
        ids(&first_page(CrmCompanyListSort::ViewedAt).await?),
        [zenith, tools, listed, labs]
    );
    assert_eq!(
        ids(&first_page(CrmCompanyListSort::ViewedUpdated).await?),
        [zenith, tools, labs, listed]
    );

    // An explicit list and the hidden companies are searched too.
    for sort in ALL_SORTS {
        let page = repo
            .list_companies_for_soup_for_viewer(
                &team,
                VIEWER,
                None,
                &[labs, bolt],
                CrmCompanyHiddenFilter::VisibleOnly,
                search,
                sort,
                None,
                100,
            )
            .await?;
        assert_eq!(ids(&page), [labs], "{sort:?} explicit ids");
        let page = repo
            .list_companies_for_soup_for_viewer(
                &team,
                VIEWER,
                None,
                &[],
                CrmCompanyHiddenFilter::HiddenOnly,
                search,
                sort,
                None,
                100,
            )
            .await?;
        assert_eq!(ids(&page), [hidden], "{sort:?} hidden");
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_logos_follow_the_primary_domain_in_every_list_sort(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
        team,
        VIEWER
    )
    .execute(&pool)
    .await?;

    let logo = insert_company(
        &pool,
        team,
        true,
        &["logo.example.com", "secondary.example.com"],
    )
    .await?;
    let missing = insert_company(&pool, team, true, &["missing.example.com"]).await?;
    let no_domain = insert_company(&pool, team, true, &[]).await?;
    sqlx::query!(
        "INSERT INTO crm_domain_directory (domain, icon_url) VALUES
         ('logo.example.com', 'https://example.com/primary.png'),
         ('secondary.example.com', 'https://example.com/secondary.png')"
    )
    .execute(&pool)
    .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    for sort in ALL_SORTS {
        let records = repo
            .list_companies_for_soup_for_viewer(
                &team,
                VIEWER,
                None,
                &[],
                CrmCompanyHiddenFilter::VisibleOnly,
                None,
                sort,
                None,
                100,
            )
            .await?;
        assert_eq!(records.len(), 3);
        assert_eq!(
            records
                .iter()
                .find(|c| c.company.id == logo)
                .unwrap()
                .icon_url
                .as_deref(),
            Some("https://example.com/primary.png")
        );
        for id in [missing, no_domain] {
            assert_eq!(
                records
                    .iter()
                    .find(|c| c.company.id == id)
                    .unwrap()
                    .icon_url,
                None
            );
        }
    }
    let custom = Uuid::from_u128(77);
    repo.set_company_custom_logo(&team, &logo, Some(custom), VIEWER, false)
        .await?;
    for sort in ALL_SORTS {
        let records = repo
            .list_companies_for_soup_for_viewer(
                &team,
                VIEWER,
                None,
                &[logo],
                CrmCompanyHiddenFilter::IncludeHidden,
                None,
                sort,
                None,
                100,
            )
            .await?;
        assert_eq!(records[0].custom_logo_file_id, Some(custom));
        assert!(
            records[0]
                .icon_url
                .as_ref()
                .unwrap()
                .ends_with(&format!("/file/{custom}"))
        );
    }
    let detail = repo
        .get_company_for_team_for_viewer(&team, &logo, false, false, None)
        .await?
        .unwrap();
    assert_eq!(detail.custom_logo_file_id, Some(custom));
    assert!(
        detail
            .icon_url
            .unwrap()
            .ends_with(&format!("/file/{custom}"))
    );
    repo.set_company_custom_logo(&team, &logo, None, VIEWER, false)
        .await?;
    let automatic = repo
        .get_company_for_team_for_viewer(&team, &logo, false, false, None)
        .await?
        .unwrap();
    assert_eq!(
        automatic.icon_url.as_deref(),
        Some("https://example.com/primary.png")
    );
    assert_eq!(automatic.custom_logo_file_id, None);

    // A secondary domain's logo must not fill a missing primary-domain logo.
    sqlx::query!(
        "UPDATE crm_domain_directory SET icon_url = NULL WHERE domain = 'logo.example.com'"
    )
    .execute(&pool)
    .await?;
    for sort in ALL_SORTS {
        let records = repo
            .list_companies_for_soup_for_viewer(
                &team,
                VIEWER,
                None,
                &[logo],
                CrmCompanyHiddenFilter::VisibleOnly,
                None,
                sort,
                None,
                100,
            )
            .await?;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].icon_url, None);
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn list_for_soup_explicit_ids_name_sort_pages_archived_companies_with_include_hidden(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, VIEWER).await?;

    let alpha = insert_company_at(&pool, team, "alpha.example.com", ts(1, 0), ts(3, 0)).await?;
    set_custom_name(&pool, alpha, "Alpha").await?;
    let bravo = insert_company_at(&pool, team, "bravo.example.com", ts(2, 0), ts(4, 0)).await?;
    set_custom_name(&pool, bravo, "Bravo").await?;
    let zulu_archived =
        insert_company_at(&pool, team, "zulu.example.com", ts(3, 0), ts(5, 0)).await?;
    set_custom_name(&pool, zulu_archived, "Zulu Archived").await?;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        zulu_archived
    )
    .execute(&pool)
    .await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let requested = [alpha, bravo, zulu_archived];

    // Admin exact-ID Name sort: page 1 returns Alpha + Bravo, cursor continuation
    // returns Zulu Archived on page 2.
    let page1 = repo
        .list_companies_for_soup_for_viewer(
            &team,
            VIEWER,
            None,
            &requested,
            CrmCompanyHiddenFilter::IncludeHidden,
            None,
            CrmCompanyListSort::Name { ascending: true },
            None,
            2,
        )
        .await?;
    assert_eq!(ids(&page1), vec![alpha, bravo]);
    let cursor = CrmCompanySoupCursor {
        last_sort_ts: page1[1].company.updated_at,
        last_id: page1[1].company.id,
        last_name: page1[1].name.clone(),
    };

    let page2_admin = repo
        .list_companies_for_soup_for_viewer(
            &team,
            VIEWER,
            None,
            &requested,
            CrmCompanyHiddenFilter::IncludeHidden,
            None,
            CrmCompanyListSort::Name { ascending: true },
            Some(cursor.clone()),
            2,
        )
        .await?;
    assert_eq!(ids(&page2_admin), vec![zulu_archived]);

    // Plain member (VisibleOnly) gets empty page 2 past Bravo.
    let page2_member = repo
        .list_companies_for_soup_for_viewer(
            &team,
            VIEWER,
            None,
            &requested,
            CrmCompanyHiddenFilter::VisibleOnly,
            None,
            CrmCompanyListSort::Name { ascending: true },
            Some(cursor),
            2,
        )
        .await?;
    assert!(page2_member.is_empty());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_companies_appear_only_for_their_owner_across_every_sort_history_and_explicit_batch(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|soup-owner@example.com";
    let other = "macro|soup-other@example.com";
    let admin = "macro|soup-admin@example.com";
    seed_team(&pool, team, owner).await?;
    for (member, email) in [
        (other, "soup-other@example.com"),
        (admin, "soup-admin@example.com"),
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
    }

    let team_co =
        insert_company_at(&pool, team, "team-soup.example.com", ts(1, 0), ts(3, 0)).await?;
    set_custom_name(&pool, team_co, "Alpha Team").await?;
    let owner_priv =
        insert_company_at(&pool, team, "owner-priv.example.com", ts(2, 0), ts(4, 0)).await?;
    set_custom_name(&pool, owner_priv, "Bravo Owner Private").await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(owner_priv)
        .bind(owner)
        .execute(&pool)
        .await?;
    let other_priv =
        insert_company_at(&pool, team, "other-priv.example.com", ts(3, 0), ts(5, 0)).await?;
    set_custom_name(&pool, other_priv, "Charlie Other Private").await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(other_priv)
        .bind(other)
        .execute(&pool)
        .await?;

    // Seed view history for every viewer across all three companies so the
    // UserHistory lateral branch is exercised alongside unviewed branches.
    for viewer in [owner, other, admin] {
        for (idx, cid) in [team_co, owner_priv, other_priv].into_iter().enumerate() {
            sqlx::query(
                r#"INSERT INTO "UserHistory" ("userId", "itemId", "itemType", "createdAt", "updatedAt")
                   VALUES ($1, $2, 'crm_company', $3, $3)"#,
            )
            .bind(viewer)
            .bind(cid.to_string())
            .bind(ts(6, idx as u32))
            .execute(&pool)
            .await?;
        }
    }

    let repo = CompaniesRepositoryImpl::new(pool);
    let mut large_batch = vec![team_co, owner_priv, other_priv];
    while large_batch.len() <= 501 {
        large_batch.push(Uuid::now_v7());
    }

    for sort in ALL_SORTS {
        for explicit in [
            &[][..],
            &[team_co, owner_priv, other_priv][..],
            &large_batch[..],
        ] {
            let mut owner_seen = ids(&repo
                .list_companies_for_soup_for_viewer(
                    &team,
                    owner,
                    Some(owner),
                    explicit,
                    CrmCompanyHiddenFilter::IncludeHidden,
                    None,
                    sort,
                    None,
                    100,
                )
                .await?);
            owner_seen.sort();
            let mut owner_want = vec![team_co, owner_priv];
            owner_want.sort();
            assert_eq!(
                owner_seen,
                owner_want,
                "owner {sort:?} len={}",
                explicit.len()
            );

            for (history_user, actor) in [(admin, Some(admin)), (owner, None)] {
                let seen = ids(&repo
                    .list_companies_for_soup_for_viewer(
                        &team,
                        history_user,
                        actor,
                        explicit,
                        CrmCompanyHiddenFilter::IncludeHidden,
                        None,
                        sort,
                        None,
                        100,
                    )
                    .await?);
                assert_eq!(
                    seen,
                    vec![team_co],
                    "actor={actor:?} {sort:?} len={}",
                    explicit.len()
                );
            }
        }
    }
    Ok(())
}
