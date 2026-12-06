use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

const FIXTURE: &str = r#"
    INSERT INTO public."Organization" ("id", "name", "status")
    VALUES (1, 'Outside Org', 'PILOT');

    INSERT INTO public.macro_user ("id", "username", "email", "stripe_customer_id")
    VALUES ('a1000000-0000-4000-8000-000000000001', 'alice@example.com', 'alice@example.com', 's1'),
           ('a2000000-0000-4000-8000-000000000002', 'bob@example.com', 'bob@example.com', 's2'),
           ('a3000000-0000-4000-8000-000000000003', 'carol@example.com', 'carol@example.com', 's3'),
           ('a4000000-0000-4000-8000-000000000004', 'dave@example.com', 'dave@example.com', 's4'),
           ('a5000000-0000-4000-8000-000000000005', 'erin@example.com', 'erin@example.com', 's5'),
           ('a6000000-0000-4000-8000-000000000006', 'frank@example.com', 'frank@example.com', 's6'),
           ('a7000000-0000-4000-8000-000000000007', 'gina@example.com', 'gina@example.com', 's7'),
           ('a8000000-0000-4000-8000-000000000008', 'hank@example.com', 'hank@example.com', 's8'),
           ('a9000000-0000-4000-8000-000000000009', 'ivy@example.com', 'ivy@example.com', 's9');

    INSERT INTO public."User" ("id", "email", "stripeCustomerId", "organizationId", "isAgent", "deactivatedAt", "macro_user_id")
    VALUES ('macro|alice@example.com', 'alice@example.com', 's1', 1, FALSE, NULL, 'a1000000-0000-4000-8000-000000000001'),
           ('macro|bob@example.com', 'bob@example.com', 's2', 1, FALSE, NULL, 'a2000000-0000-4000-8000-000000000002'),
           ('macro|carol@example.com', 'carol@example.com', 's3', NULL, FALSE, NULL, 'a3000000-0000-4000-8000-000000000003'),
           ('macro|dave@example.com', 'dave@example.com', 's4', NULL, TRUE, NULL, 'a4000000-0000-4000-8000-000000000004'),
           ('macro|erin@example.com', 'erin@example.com', 's5', NULL, FALSE, '2026-01-01 00:00:00+00', 'a5000000-0000-4000-8000-000000000005'),
           ('macro|frank@example.com', 'frank@example.com', 's6', NULL, FALSE, NULL, 'a6000000-0000-4000-8000-000000000006'),
           ('macro|gina@example.com', 'gina@example.com', 's7', NULL, FALSE, NULL, 'a7000000-0000-4000-8000-000000000007'),
           ('macro|hank@example.com', 'hank@example.com', 's8', NULL, FALSE, NULL, 'a8000000-0000-4000-8000-000000000008'),
           ('macro|ivy@example.com', 'ivy@example.com', 's9', NULL, FALSE, NULL, 'a9000000-0000-4000-8000-000000000009');

    INSERT INTO public.team ("id", "name", "owner_id")
    VALUES ('eeeeeeee-0000-4000-8000-000000000001', 'Acme Core', 'macro|alice@example.com');

    INSERT INTO public.team_user ("user_id", "team_id", "team_role")
    VALUES ('macro|alice@example.com', 'eeeeeeee-0000-4000-8000-000000000001', 'owner'),
           ('macro|bob@example.com', 'eeeeeeee-0000-4000-8000-000000000001', 'member');

    INSERT INTO public.comms_channels ("id", "channel_type", "name", "owner_id")
    VALUES ('cccccccc-0000-4000-8000-000000000001', 'private', 'with-alice', 'macro|alice@example.com'),
           ('cccccccc-0000-4000-8000-000000000002', 'private', 'without-alice', 'macro|gina@example.com');

    INSERT INTO public.comms_channel_participants ("channel_id", "role", "user_id", "left_at")
    VALUES ('cccccccc-0000-4000-8000-000000000001', 'owner', 'macro|alice@example.com', NULL),
           ('cccccccc-0000-4000-8000-000000000001', 'member', 'macro|bob@example.com', NULL),
           ('cccccccc-0000-4000-8000-000000000001', 'member', 'macro|carol@example.com', NULL),
           ('cccccccc-0000-4000-8000-000000000001', 'member', 'macro|frank@example.com', NULL),
           ('cccccccc-0000-4000-8000-000000000001', 'member', 'macro|hank@example.com', '2026-01-10 00:00:00+00'),
           ('cccccccc-0000-4000-8000-000000000002', 'owner', 'macro|gina@example.com', NULL);

    INSERT INTO public.entity_access ("entity_id", "entity_type", "source_id", "source_type", "access_level", "updated_at")
    VALUES
        ('11111111-0000-4000-8000-000000000001', 'document', 'macro|alice@example.com', 'user', 'owner', '2026-01-01 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'macro|bob@example.com', 'user', 'edit', '2026-01-09 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'macro|ivy@example.com', 'user', 'view', '2026-01-02 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'macro|carol@example.com', 'user', 'edit', '2026-01-03 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'macro|dave@example.com', 'user', 'edit', '2026-01-04 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'macro|erin@example.com', 'user', 'edit', '2026-01-05 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'cccccccc-0000-4000-8000-000000000001', 'channel', 'view', '2026-01-06 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'cccccccc-0000-4000-8000-000000000002', 'channel', 'view', '2026-01-07 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'not-a-channel-id', 'channel', 'view', '2026-01-08 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'eeeeeeee-0000-4000-8000-000000000001', 'team', 'view', '2026-01-08 00:00:00+00'),
        ('11111111-0000-4000-8000-000000000002', 'initiative', 'macro|frank@example.com', 'user', 'view', '2026-01-01 00:00:00+00');
"#;

const TASK: Uuid = uuid::uuid!("11111111-0000-4000-8000-000000000001");
const PROJECT: Uuid = uuid::uuid!("11111111-0000-4000-8000-000000000002");

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn ids(people: &[MacroUserIdStr<'static>]) -> Vec<String> {
    people.iter().map(|p| p.as_ref().to_owned()).collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn lists_named_grants_then_members_of_the_viewers_channels(
    pool: PgPool,
) -> anyhow::Result<()> {
    sqlx::raw_sql(FIXTURE).execute(&pool).await?;
    let alice = user("macro|alice@example.com");

    let people = get_outside_team_people(&pool, &alice.0, TASK, EntityType::Document, 50).await?;

    // Bob is on Alice's team, Dave is an agent, Erin is deactivated, Hank
    // left the channel, and Gina is only in a channel Alice is not in.
    assert_eq!(
        ids(&people),
        vec![
            "macro|carol@example.com",
            "macro|ivy@example.com",
            "macro|frank@example.com",
        ]
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stops_at_the_limit(pool: PgPool) -> anyhow::Result<()> {
    sqlx::raw_sql(FIXTURE).execute(&pool).await?;
    let alice = user("macro|alice@example.com");

    let people = get_outside_team_people(&pool, &alice.0, TASK, EntityType::Document, 2).await?;

    assert_eq!(
        ids(&people),
        vec!["macro|carol@example.com", "macro|ivy@example.com"]
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_viewer_without_a_team_sees_everyone_named(pool: PgPool) -> anyhow::Result<()> {
    sqlx::raw_sql(FIXTURE).execute(&pool).await?;
    let gina = user("macro|gina@example.com");

    let people = get_outside_team_people(&pool, &gina.0, TASK, EntityType::Document, 50).await?;

    assert_eq!(
        ids(&people),
        vec![
            "macro|bob@example.com",
            "macro|carol@example.com",
            "macro|ivy@example.com",
            "macro|alice@example.com",
        ]
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reads_only_the_requested_kind(pool: PgPool) -> anyhow::Result<()> {
    sqlx::raw_sql(FIXTURE).execute(&pool).await?;
    let alice = user("macro|alice@example.com");

    let project =
        get_outside_team_people(&pool, &alice.0, PROJECT, EntityType::Initiative, 50).await?;
    let task_as_project =
        get_outside_team_people(&pool, &alice.0, TASK, EntityType::Initiative, 50).await?;

    assert_eq!(ids(&project), vec!["macro|frank@example.com"]);
    assert!(task_as_project.is_empty());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn many_named_grants_leave_room_for_channel_members(pool: PgPool) -> anyhow::Result<()> {
    sqlx::raw_sql(FIXTURE).execute(&pool).await?;
    // 250 newer named grants to accounts that are not people's, and Alice's
    // channel shared before them all.
    sqlx::raw_sql(
        r#"
        INSERT INTO public.entity_access ("entity_id", "entity_type", "source_id", "source_type", "access_level", "updated_at")
        SELECT '11111111-0000-4000-8000-000000000003', 'document', 'macro|ghost' || n || '@example.com', 'user', 'view', '2026-02-01 00:00:00+00'::timestamptz + n * interval '1 minute'
        FROM generate_series(1, 250) n;
        INSERT INTO public.entity_access ("entity_id", "entity_type", "source_id", "source_type", "access_level", "updated_at")
        VALUES ('11111111-0000-4000-8000-000000000003', 'document', 'cccccccc-0000-4000-8000-000000000001', 'channel', 'view', '2026-01-01 00:00:00+00');
        "#,
    )
    .execute(&pool)
    .await?;
    let alice = user("macro|alice@example.com");

    let people = get_outside_team_people(
        &pool,
        &alice.0,
        uuid::uuid!("11111111-0000-4000-8000-000000000003"),
        EntityType::Document,
        50,
    )
    .await?;

    assert_eq!(
        ids(&people),
        vec!["macro|carol@example.com", "macro|frank@example.com"]
    );
    Ok(())
}
