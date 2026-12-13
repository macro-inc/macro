use super::helpers::*;
use crate::companies_repo::*;
use crm_core::companies_repo::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

async fn add_address(pool: &PgPool, contact_id: Uuid, email: &str) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO crm_contact_emails (contact_id, email) VALUES ($1, $2)")
        .bind(contact_id)
        .bind(email)
        .execute(pool)
        .await?;
    Ok(())
}

async fn unfiled_contact(pool: &PgPool, team_id: Uuid, email: &str) -> sqlx::Result<Uuid> {
    let contact_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_contacts (id, team_id, email, first_interaction, last_interaction)
         VALUES ($1, $2, $3, now(), now())",
    )
    .bind(contact_id)
    .bind(team_id)
    .bind(email)
    .execute(pool)
    .await?;
    Ok(contact_id)
}

async fn set_last_interaction(pool: &PgPool, contact_id: Uuid, days_ago: i32) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE crm_contacts SET last_interaction = now() - make_interval(days => $2) WHERE id = $1",
    )
    .bind(contact_id)
    .bind(days_ago)
    .execute(pool)
    .await?;
    Ok(())
}

async fn sharing(
    repo: &CompaniesRepositoryImpl,
    team_id: Uuid,
    contact_id: Uuid,
    actor: Option<&str>,
) -> anyhow::Result<Vec<Uuid>> {
    Ok(repo
        .list_contacts_sharing_addresses_for_viewer(&team_id, &contact_id, 50, actor)
        .await?
        .into_iter()
        .map(|contact| contact.id)
        .collect())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn people_holding_any_of_a_persons_addresses_are_listed_most_recent_first(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    seed_team(&pool, team_id, "macro|owner@example.com").await?;
    let acme = insert_company(&pool, team_id, true, &["acme.example.com"]).await?;
    let beta = insert_company(&pool, team_id, true, &["beta.example.com"]).await?;
    let pat = insert_contact(&pool, acme, "pat@acme.example.com").await?;
    add_address(&pool, pat, "pat@home.example.com").await?;
    let same_primary = insert_contact(&pool, beta, "pat@acme.example.com").await?;
    let same_further = unfiled_contact(&pool, team_id, "pat@home.example.com").await?;
    let other = insert_contact(&pool, acme, "lee@acme.example.com").await?;
    let as_further = unfiled_contact(&pool, team_id, "patrick@else.example.com").await?;
    add_address(&pool, as_further, "pat@acme.example.com").await?;
    set_last_interaction(&pool, same_primary, 3).await?;
    set_last_interaction(&pool, same_further, 1).await?;
    set_last_interaction(&pool, as_further, 5).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    assert_eq!(
        sharing(&repo, team_id, pat, None).await?,
        vec![same_further, same_primary, as_further],
        "a primary or further address counts; the person themselves and people with none of theirs don't"
    );
    let named: Vec<(Uuid, Option<String>, Option<String>, Vec<String>)> = repo
        .list_contacts_sharing_addresses_for_viewer(&team_id, &pat, 50, None)
        .await?
        .into_iter()
        .map(|contact| {
            (
                contact.id,
                contact.email,
                contact.company_name,
                contact.shared_addresses,
            )
        })
        .collect();
    assert_eq!(
        named,
        vec![
            (
                same_further,
                Some("pat@home.example.com".into()),
                None,
                vec!["pat@home.example.com".into()]
            ),
            (
                same_primary,
                Some("pat@acme.example.com".into()),
                Some("beta.example.com".into()),
                vec!["pat@acme.example.com".into()]
            ),
            (
                as_further,
                Some("patrick@else.example.com".into()),
                None,
                vec!["pat@acme.example.com".into()]
            ),
        ],
        "rows carry what tells two holders of one address apart, and the address they share"
    );
    assert_eq!(
        sharing(&repo, team_id, same_primary, None).await?,
        vec![pat, as_further]
    );
    assert!(sharing(&repo, team_id, other, None).await?.is_empty());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn people_sharing_an_address_leave_out_archives_private_records_and_other_teams(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    let other_team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let teammate = "macro|teammate@example.com";
    seed_team(&pool, team_id, owner).await?;
    seed_team(&pool, other_team, "macro|elsewhere@example.com").await?;
    let acme = insert_company(&pool, team_id, true, &["acme.example.com"]).await?;
    let archived_company = insert_company(&pool, team_id, true, &["gone.example.com"]).await?;
    let private_company = insert_company(&pool, team_id, true, &["mine.example.com"]).await?;
    let elsewhere = insert_company(&pool, other_team, true, &["acme.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(archived_company)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(private_company)
        .bind(owner)
        .execute(&pool)
        .await?;

    let address = "sam@acme.example.com";
    let sam = insert_contact(&pool, acme, address).await?;
    let second = insert_company(&pool, team_id, true, &["second.example.com"]).await?;
    let third = insert_company(&pool, team_id, true, &["third.example.com"]).await?;
    let archived = insert_contact(&pool, second, address).await?;
    sqlx::query("UPDATE crm_contacts SET hidden = TRUE WHERE id = $1")
        .bind(archived)
        .execute(&pool)
        .await?;
    insert_contact(&pool, archived_company, address).await?;
    let private = insert_contact(&pool, third, address).await?;
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(private)
        .bind(owner)
        .execute(&pool)
        .await?;
    let under_private_company = insert_contact(&pool, private_company, address).await?;
    insert_contact(&pool, elsewhere, address).await?;

    let repo = CompaniesRepositoryImpl::new(pool);
    let mut owners = sharing(&repo, team_id, sam, Some(owner)).await?;
    owners.sort();
    let mut expected = vec![private, under_private_company];
    expected.sort();
    assert_eq!(owners, expected, "the owner sees their private records");
    for viewer in [Some(teammate), None] {
        assert!(
            sharing(&repo, team_id, sam, viewer).await?.is_empty(),
            "viewer={viewer:?}"
        );
    }
    assert!(
        sharing(&repo, other_team, sam, Some(owner))
            .await?
            .is_empty(),
        "another team's id never reaches this team's people"
    );
    Ok(())
}
