use super::*;
use crate::pg_access_repo::PgAccessRepository;
use entity_access_core::models::{AccessError, MAX_SHARE_PROVENANCE_ENTITIES};
use entity_access_core::ports::EntityShareProvenanceLookup;
use entity_access_core::service::EntityAccessServiceImpl;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;

const FIXTURE: &str = r#"
    INSERT INTO public."Organization" ("id", "name", "status")
    VALUES (1, 'Provenance Org', 'PILOT');

    INSERT INTO public.macro_user ("id", "username", "email", "stripe_customer_id")
    VALUES ('a1111111-1111-1111-1111-111111111111', 'alice@example.com', 'alice@example.com', 's1'),
           ('a2222222-2222-2222-2222-222222222222', 'bob@example.com', 'bob@example.com', 's2'),
           ('a3333333-3333-3333-3333-333333333333', 'carol@example.com', 'carol@example.com', 's3');

    INSERT INTO public."User" ("id", "email", "stripeCustomerId", "organizationId", "macro_user_id")
    VALUES ('macro|alice@example.com', 'alice@example.com', 's1', 1, 'a1111111-1111-1111-1111-111111111111'),
           ('macro|bob@example.com', 'bob@example.com', 's2', 1, 'a2222222-2222-2222-2222-222222222222'),
           ('macro|carol@example.com', 'carol@example.com', 's3', 1, 'a3333333-3333-3333-3333-333333333333');

    INSERT INTO public.team ("id", "name", "owner_id")
    VALUES ('eeeeeeee-0000-4000-8000-000000000001', 'Acme Core', 'macro|bob@example.com'),
           ('eeeeeeee-0000-4000-8000-000000000002', 'Secret Team', 'macro|carol@example.com');

    INSERT INTO public.team_user ("user_id", "team_id", "team_role")
    VALUES ('macro|alice@example.com', 'eeeeeeee-0000-4000-8000-000000000001', 'member'),
           ('macro|carol@example.com', 'eeeeeeee-0000-4000-8000-000000000002', 'owner');

    INSERT INTO public.comms_channels ("id", "channel_type", "name", "owner_id")
    VALUES ('cccccccc-0000-4000-8000-000000000001', 'direct_message', NULL, 'macro|bob@example.com'),
           ('cccccccc-0000-4000-8000-000000000002', 'public', 'beta-room', 'macro|bob@example.com'),
           ('cccccccc-0000-4000-8000-000000000003', 'private', 'alpha-room', 'macro|bob@example.com'),
           ('cccccccc-0000-4000-8000-000000000004', 'private', 'left-room', 'macro|bob@example.com'),
           ('cccccccc-0000-4000-8000-000000000005', 'private', NULL, 'macro|bob@example.com'),
           ('cccccccc-0000-4000-8000-000000000006', 'private', 'alpha-room', 'macro|bob@example.com');

    INSERT INTO public.comms_channel_participants ("channel_id", "role", "user_id", "left_at")
    VALUES ('cccccccc-0000-4000-8000-000000000001', 'member', 'macro|alice@example.com', NULL),
           ('cccccccc-0000-4000-8000-000000000002', 'member', 'macro|alice@example.com', NULL),
           ('cccccccc-0000-4000-8000-000000000003', 'member', 'macro|alice@example.com', NULL),
           ('cccccccc-0000-4000-8000-000000000004', 'member', 'macro|alice@example.com', '2024-01-10 00:00:00+00'),
           ('cccccccc-0000-4000-8000-000000000005', 'member', 'macro|alice@example.com', NULL),
           ('cccccccc-0000-4000-8000-000000000006', 'member', 'macro|alice@example.com', NULL);

    INSERT INTO public.entity_access ("entity_id", "entity_type", "source_id", "source_type", "access_level")
    VALUES
        -- 1: a direct grant beats a team grant.
        ('11111111-0000-4000-8000-000000000001', 'document', 'macro|alice@example.com', 'user', 'view'),
        ('11111111-0000-4000-8000-000000000001', 'document', 'eeeeeeee-0000-4000-8000-000000000001', 'team', 'view'),
        -- 2: a direct message beats a channel.
        ('11111111-0000-4000-8000-000000000002', 'document', 'cccccccc-0000-4000-8000-000000000001', 'channel', 'view'),
        ('11111111-0000-4000-8000-000000000002', 'document', 'cccccccc-0000-4000-8000-000000000003', 'channel', 'view'),
        -- 3: of two named channels, the first by name.
        ('11111111-0000-4000-8000-000000000003', 'project', 'cccccccc-0000-4000-8000-000000000002', 'channel', 'view'),
        ('11111111-0000-4000-8000-000000000003', 'project', 'cccccccc-0000-4000-8000-000000000003', 'channel', 'view'),
        -- 4: a team grant on a database.
        ('11111111-0000-4000-8000-000000000004', 'database', 'eeeeeeee-0000-4000-8000-000000000001', 'team', 'view'),
        -- 5: only a channel the viewer left.
        ('11111111-0000-4000-8000-000000000005', 'document', 'cccccccc-0000-4000-8000-000000000004', 'channel', 'view'),
        -- 6: only a team the viewer is not on.
        ('11111111-0000-4000-8000-000000000006', 'document', 'eeeeeeee-0000-4000-8000-000000000002', 'team', 'view'),
        -- 7: a named channel beats an unnamed one.
        ('11111111-0000-4000-8000-000000000007', 'form', 'cccccccc-0000-4000-8000-000000000005', 'channel', 'view'),
        ('11111111-0000-4000-8000-000000000007', 'form', 'cccccccc-0000-4000-8000-000000000002', 'channel', 'view'),
        -- 8: a channel beats a team.
        ('11111111-0000-4000-8000-000000000008', 'document', 'eeeeeeee-0000-4000-8000-000000000001', 'team', 'view'),
        ('11111111-0000-4000-8000-000000000008', 'document', 'cccccccc-0000-4000-8000-000000000002', 'channel', 'view'),
        -- 9: another user's grant is not the viewer's.
        ('11111111-0000-4000-8000-000000000009', 'document', 'macro|bob@example.com', 'user', 'owner'),
        -- 10: of two channels with one name, the lower id.
        ('11111111-0000-4000-8000-000000000010', 'document', 'cccccccc-0000-4000-8000-000000000006', 'channel', 'view'),
        ('11111111-0000-4000-8000-000000000010', 'document', 'cccccccc-0000-4000-8000-000000000003', 'channel', 'view'),
        -- 11: a team grant still beats no grant of the viewer's own.
        ('11111111-0000-4000-8000-000000000011', 'document', 'eeeeeeee-0000-4000-8000-000000000001', 'team', 'view'),
        ('11111111-0000-4000-8000-000000000011', 'document', 'macro|bob@example.com', 'user', 'owner');
"#;

fn id(n: u32) -> Uuid {
    Uuid::parse_str(&format!("11111111-0000-4000-8000-{n:012}")).unwrap()
}

fn channel(n: u32) -> Option<Uuid> {
    Some(Uuid::parse_str(&format!("cccccccc-0000-4000-8000-{n:012}")).unwrap())
}

fn team(n: u32) -> Option<Uuid> {
    Some(Uuid::parse_str(&format!("eeeeeeee-0000-4000-8000-{n:012}")).unwrap())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn resolves_the_most_direct_grant_through_the_viewers_own_sources(
    pool: PgPool,
) -> anyhow::Result<()> {
    sqlx::raw_sql(FIXTURE).execute(&pool).await?;
    let alice = MacroUserIdStr::parse_from_str("macro|alice@example.com").unwrap();
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));

    let results = service
        .get_entities_share_provenance(
            &alice.0,
            &[
                (id(8), EntityType::Document),
                (id(1), EntityType::Document),
                (id(2), EntityType::Document),
                (id(3), EntityType::Project),
                (id(4), EntityType::Database),
                (id(5), EntityType::Document),
                (id(6), EntityType::Document),
                (id(7), EntityType::Form),
                (id(9), EntityType::Document),
                (id(10), EntityType::Document),
                (id(11), EntityType::Document),
                // The same id under another kind has no grants.
                (id(1), EntityType::Project),
                // Asked twice, answered once.
                (id(1), EntityType::Document),
            ],
        )
        .await?;

    let entry = |entity_id,
                 entity_type,
                 kind,
                 channel_id,
                 channel_name: Option<&str>,
                 team_id,
                 team_name: Option<&str>| {
        EntityShareProvenance {
            entity_id,
            entity_type,
            kind,
            channel_id,
            channel_name: channel_name.map(str::to_owned),
            team_id,
            team_name: team_name.map(str::to_owned),
        }
    };
    use ShareProvenanceKind::*;
    assert_eq!(
        results,
        vec![
            entry(
                id(8),
                EntityType::Document,
                Channel,
                channel(2),
                Some("beta-room"),
                None,
                None
            ),
            entry(id(1), EntityType::Document, Direct, None, None, None, None),
            entry(
                id(2),
                EntityType::Document,
                Dm,
                channel(1),
                None,
                None,
                None
            ),
            entry(
                id(3),
                EntityType::Project,
                Channel,
                channel(3),
                Some("alpha-room"),
                None,
                None
            ),
            entry(
                id(4),
                EntityType::Database,
                Team,
                None,
                None,
                team(1),
                Some("Acme Core")
            ),
            entry(
                id(7),
                EntityType::Form,
                Channel,
                channel(2),
                Some("beta-room"),
                None,
                None
            ),
            entry(
                id(10),
                EntityType::Document,
                Channel,
                channel(3),
                Some("alpha-room"),
                None,
                None
            ),
            entry(
                id(11),
                EntityType::Document,
                Team,
                None,
                None,
                team(1),
                Some("Acme Core")
            ),
        ]
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rejects_a_batch_over_the_limit(pool: PgPool) -> anyhow::Result<()> {
    let alice = MacroUserIdStr::parse_from_str("macro|alice@example.com").unwrap();
    let service = EntityAccessServiceImpl::new(PgAccessRepository::new(pool));
    let oversized: Vec<(Uuid, EntityType)> = (0..=MAX_SHARE_PROVENANCE_ENTITIES)
        .map(|_| (Uuid::now_v7(), EntityType::Document))
        .collect();
    let error = service
        .get_entities_share_provenance(&alice.0, &oversized)
        .await
        .expect_err("a batch over the limit fails");
    assert!(matches!(error, AccessError::BadRequest(_)));
    Ok(())
}
