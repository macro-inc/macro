//! An import check decides its entity as the interactive check does, and
//! reports the membership it read beside it: who left a team, or lost CRM
//! access in it, is told apart from who cannot see the entity.

use super::*;
use entity_access_core::models::ImportMembership;

const READERS: [&str; 5] = [
    TEAM_MEMBER,
    TEAM_ADMIN,
    TEAM_OWNER,
    TEAM_BETA_OWNER,
    USER_WITHOUT_TEAM,
];
const CHANNEL: Uuid = Uuid::from_u128(0xc3000000_0000_0000_0000_000000000001);

fn team(id: &str) -> Uuid {
    Uuid::parse_str(id).unwrap()
}

/// Each reader's membership in the `user_team` fixture, with the member's
/// CRM access as given.
fn expected_membership(reader: &str, member_crm_access: bool) -> Option<ImportMembership> {
    let (team_id, team_role, crm_allowed) = match reader {
        TEAM_MEMBER => (TEAM_ALPHA, TeamRole::Member, member_crm_access),
        TEAM_ADMIN => (TEAM_ALPHA, TeamRole::Admin, true),
        TEAM_OWNER => (TEAM_ALPHA, TeamRole::Owner, true),
        TEAM_BETA_OWNER => (TEAM_BETA, TeamRole::Owner, true),
        _ => return None,
    };
    Some(ImportMembership {
        team_id: team(team_id),
        team_role,
        crm_allowed,
    })
}

async fn pipeline_grant(
    pool: &PgPool,
    pipeline: Uuid,
    source: &str,
    source_type: &str,
    level: &str,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           VALUES ($1, 'crm_pipeline', $2, $3::text::entity_access_source_type, $4::text::"AccessLevel")"#,
        pipeline,
        source,
        source_type,
        level,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Compare every reader's import answers with the interactive checks.
async fn assert_matches_interactive(
    repo: &PgAccessRepository,
    pipelines: &[Uuid],
    companies: &[Uuid],
    contacts: &[Uuid],
    member_crm_access: bool,
) -> anyhow::Result<()> {
    for reader in READERS {
        let user = user_id(reader);
        let membership = expected_membership(reader, member_crm_access);
        for pipeline in pipelines {
            let import = repo.get_import_pipeline_access(*pipeline, &user).await?;
            let interactive = repo
                .get_pipeline_access(&pipeline.to_string(), Some(&user))
                .await?;
            assert_eq!(
                import.access, interactive,
                "{reader} on pipeline {pipeline}"
            );
            assert_eq!(import.membership, membership, "{reader}");
        }
        for company in companies {
            let import = repo.get_import_crm_company_access(*company, &user).await?;
            let interactive = repo
                .get_crm_company_access(&company.to_string(), Some(&user))
                .await?;
            assert_eq!(import.access, interactive, "{reader} on company {company}");
            assert_eq!(import.membership, membership, "{reader}");
        }
        for contact in contacts {
            let import = repo.get_import_crm_contact_access(*contact, &user).await?;
            let interactive = repo
                .get_crm_contact_access(&contact.to_string(), Some(&user))
                .await?;
            assert_eq!(import.access, interactive, "{reader} on contact {contact}");
            assert_eq!(import.membership, membership, "{reader}");
        }
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("user_team"))
)]
async fn import_checks_decide_entities_as_the_interactive_checks(
    pool: PgPool,
) -> anyhow::Result<()> {
    let shared_with_team = Uuid::now_v7();
    let owned_by_member = Uuid::now_v7();
    let in_channel = Uuid::now_v7();
    let other_team = Uuid::now_v7();
    pipeline_grant(&pool, shared_with_team, TEAM_ALPHA, "team", "edit").await?;
    pipeline_grant(&pool, owned_by_member, TEAM_MEMBER, "user", "owner").await?;
    pipeline_grant(&pool, owned_by_member, TEAM_ALPHA, "team", "view").await?;
    pipeline_grant(&pool, in_channel, &CHANNEL.to_string(), "channel", "edit").await?;
    pipeline_grant(&pool, other_team, TEAM_BETA, "team", "edit").await?;
    sqlx::query!(
        "INSERT INTO comms_channels (id, channel_type, owner_id) VALUES ($1, 'private', $2)",
        CHANNEL,
        TEAM_ADMIN,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO comms_channel_participants (channel_id, role, user_id) VALUES ($1, 'member', $2), ($1, 'member', $3)",
        CHANNEL,
        TEAM_MEMBER,
        TEAM_BETA_OWNER,
    )
    .execute(&pool)
    .await?;
    let visible = insert_crm_company(&pool, TEAM_ALPHA, false).await?;
    let hidden = insert_crm_company(&pool, TEAM_ALPHA, true).await?;
    let beta = insert_crm_company(&pool, TEAM_BETA, false).await?;
    let companies = [visible, hidden, beta, Uuid::now_v7()];
    let contacts = [
        insert_crm_contact(&pool, visible, false).await?,
        insert_crm_contact(&pool, visible, true).await?,
        insert_crm_contact(&pool, hidden, false).await?,
        insert_crm_contact(&pool, beta, false).await?,
        Uuid::now_v7(),
    ];
    let pipelines = [
        shared_with_team,
        owned_by_member,
        in_channel,
        other_team,
        Uuid::now_v7(),
    ];
    let repo = PgAccessRepository::new(pool.clone());

    assert_matches_interactive(&repo, &pipelines, &companies, &contacts, true).await?;
    // The member keeps the team, without CRM access: their team grants and
    // records go, their own and channel grants stay.
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE user_id = $1",
        TEAM_MEMBER
    )
    .execute(&pool)
    .await?;
    assert_matches_interactive(&repo, &pipelines, &companies, &contacts, false).await?;

    let member = user_id(TEAM_MEMBER);
    assert_eq!(
        repo.get_import_pipeline_access(owned_by_member, &member)
            .await?
            .access,
        Some(AccessLevel::Owner)
    );
    assert_eq!(
        repo.get_import_pipeline_access(shared_with_team, &member)
            .await?
            .access,
        None
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("user_team"))
)]
async fn a_member_who_left_is_reported_beside_grants_that_outlive_the_team(
    pool: PgPool,
) -> anyhow::Result<()> {
    let pipeline = Uuid::now_v7();
    pipeline_grant(&pool, pipeline, TEAM_MEMBER, "user", "owner").await?;
    let company = insert_crm_company(&pool, TEAM_ALPHA, false).await?;
    let contact = insert_crm_contact(&pool, company, false).await?;
    sqlx::query!("DELETE FROM team_user WHERE user_id = $1", TEAM_MEMBER)
        .execute(&pool)
        .await?;
    let repo = PgAccessRepository::new(pool);
    let member = user_id(TEAM_MEMBER);

    // Their own grant on the pipeline survives; the import still sees that
    // they are in no team.
    let pipeline = repo.get_import_pipeline_access(pipeline, &member).await?;
    assert_eq!(pipeline.membership, None);
    assert_eq!(pipeline.access, Some(AccessLevel::Owner));
    let company = repo.get_import_crm_company_access(company, &member).await?;
    assert_eq!(company.membership, None);
    assert_eq!(company.access, None);
    let contact = repo.get_import_crm_contact_access(contact, &member).await?;
    assert_eq!(contact.membership, None);
    assert_eq!(contact.access, None);
    Ok(())
}
