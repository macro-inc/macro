use std::collections::{BTreeSet, HashSet};

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

use super::*;
use crate::domain::{models::TeamChannelJoins, ports::ChannelRepo};

const TEAM_A: Uuid = Uuid::from_u128(0xa0);
const TEAM_B: Uuid = Uuid::from_u128(0xb0);
const TEAM_B_AUTO: Uuid = Uuid::from_u128(0xb1);
const TEAM_A_MEMBER: &str = "macro|ada@example.com";
const TEAM_B_MEMBER: &str = "macro|grace@example.com";

/// Ada owns Team A and Grace owns Team B; Team B has an auto-join team
/// channel Grace never joined.
async fn seed(pool: &PgPool) {
    sqlx::query!(
        r#"
        WITH macro_users AS (
            INSERT INTO macro_user (id, username, email, stripe_customer_id)
            VALUES ('00000000-0000-0000-0000-0000000000a1', 'ada', 'ada@example.com', 'cus_ada'),
                   ('00000000-0000-0000-0000-0000000000b1', 'grace', 'grace@example.com', 'cus_grace')
            RETURNING id, email
        )
        INSERT INTO "User" (id, email, macro_user_id)
        SELECT 'macro|' || email, email, id FROM macro_users
        "#
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team A', $3), ($2, 'Team B', $4)",
        TEAM_A,
        TEAM_B,
        TEAM_A_MEMBER,
        TEAM_B_MEMBER,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'owner'), ($3, $4, 'owner')",
        TEAM_A_MEMBER,
        TEAM_A,
        TEAM_B_MEMBER,
        TEAM_B,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO comms_channels (id, name, channel_type, owner_id, team_id, auto_join_team)
        VALUES ($1, 'team-b', 'team', $2, $3, TRUE)
        "#,
        TEAM_B_AUTO,
        TEAM_B_MEMBER,
        TEAM_B,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).unwrap()
}

async fn connected_channel(repo: &PgChannelsRepo) -> CreatedChannel {
    repo.create_connected_teams_channel(
        user(TEAM_A_MEMBER),
        CreateConnectedTeamsChannelRequest {
            name: "Team A x Team B".to_string(),
            team_ids: BTreeSet::from([TEAM_A, TEAM_B]),
        },
    )
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn creating_a_connected_channel_adds_every_member_of_every_team(pool: PgPool) {
    seed(&pool).await;
    let repo = PgChannelsRepo::new(pool.clone());

    let created = connected_channel(&repo).await;

    assert_eq!(
        created
            .participant_user_ids
            .iter()
            .map(|id| id.as_ref())
            .collect::<Vec<_>>(),
        vec![TEAM_A_MEMBER, TEAM_B_MEMBER]
    );
    let channel = sqlx::query!(
        r#"
        SELECT name, channel_type AS "channel_type: ChannelType", team_id
        FROM comms_channels
        WHERE id = $1
        "#,
        created.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(channel.name.as_deref(), Some("Team A x Team B"));
    assert_eq!(channel.channel_type, ChannelType::Private);
    assert_eq!(channel.team_id, None);
    let roles = sqlx::query!(
        r#"
        SELECT user_id, role AS "role: ParticipantRole"
        FROM comms_channel_participants
        WHERE channel_id = $1
        ORDER BY user_id
        "#,
        created.id,
    )
    .fetch_all(&pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.user_id, row.role))
    .collect::<Vec<_>>();
    assert_eq!(
        roles,
        vec![
            (TEAM_A_MEMBER.to_string(), ParticipantRole::Owner),
            (TEAM_B_MEMBER.to_string(), ParticipantRole::Member),
        ]
    );
    let teams = sqlx::query_scalar!(
        "SELECT team_id FROM comms_channel_connected_teams WHERE channel_id = $1 ORDER BY team_id",
        created.id,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(teams, vec![TEAM_A, TEAM_B]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn leaving_a_connected_team_leaves_its_connected_channels_and_rejoining_returns(
    pool: PgPool,
) {
    seed(&pool).await;
    let repo = PgChannelsRepo::new(pool.clone());
    let created = connected_channel(&repo).await;

    let left = repo
        .leave_by_team_id(&TEAM_B, &user(TEAM_B_MEMBER))
        .await
        .unwrap();
    let left_again = repo
        .leave_by_team_id(&TEAM_B, &user(TEAM_B_MEMBER))
        .await
        .unwrap();
    assert_eq!(left, vec![created.id]);
    assert!(left_again.is_empty());

    let joined = repo
        .auto_join_by_team_id(&TEAM_B, &user(TEAM_B_MEMBER))
        .await
        .unwrap();
    let joined_again = repo
        .auto_join_by_team_id(&TEAM_B, &user(TEAM_B_MEMBER))
        .await
        .unwrap();
    assert_eq!(
        joined,
        TeamChannelJoins {
            team_channel_ids: vec![TEAM_B_AUTO],
            connected_channel_ids: vec![created.id],
        }
    );
    assert_eq!(joined_again, TeamChannelJoins::default());
    let left_at = sqlx::query_scalar!(
        r#"
        SELECT left_at::timestamptz
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        created.id,
        TEAM_B_MEMBER,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left_at, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_team_join_only_reaches_channels_connected_to_that_team(pool: PgPool) {
    seed(&pool).await;
    let repo = PgChannelsRepo::new(pool.clone());
    let created = connected_channel(&repo).await;
    let other_team = Uuid::now_v7();

    let joined = repo
        .auto_join_by_team_id(&other_team, &user("macro|newcomer@example.com"))
        .await
        .unwrap();

    assert_eq!(joined, TeamChannelJoins::default());
    let in_channel = sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM comms_channel_participants
            WHERE channel_id = $1 AND user_id = 'macro|newcomer@example.com'
        ) AS "exists!"
        "#,
        created.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!in_channel);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_owner_who_leaves_their_team_and_rejoins_stays_owner(pool: PgPool) {
    seed(&pool).await;
    let repo = PgChannelsRepo::new(pool.clone());
    let created = connected_channel(&repo).await;

    repo.leave_by_team_id(&TEAM_A, &user(TEAM_A_MEMBER))
        .await
        .unwrap();
    let joined = repo
        .auto_join_by_team_id(&TEAM_A, &user(TEAM_A_MEMBER))
        .await
        .unwrap();

    assert_eq!(joined.connected_channel_ids, vec![created.id]);
    let owner = sqlx::query!(
        r#"
        SELECT role AS "role: ParticipantRole", left_at::timestamptz
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        created.id,
        TEAM_A_MEMBER,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(owner.role, ParticipantRole::Owner);
    assert_eq!(owner.left_at, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_connected_channel_is_never_reused_as_a_groups_private_conversation(pool: PgPool) {
    seed(&pool).await;
    let repo = PgChannelsRepo::new(pool.clone());
    let created = connected_channel(&repo).await;

    let reused = repo
        .maybe_get_private_channel(HashSet::from([user(TEAM_A_MEMBER), user(TEAM_B_MEMBER)]))
        .await
        .unwrap();

    assert_eq!(reused, None);
    assert!(repo.is_connected_teams_channel(created.id).await.unwrap());
    assert!(!repo.is_connected_teams_channel(TEAM_B_AUTO).await.unwrap());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_owner_no_longer_on_any_connected_team_gets_no_channel(pool: PgPool) {
    seed(&pool).await;
    sqlx::query!("DELETE FROM team_user WHERE user_id = $1", TEAM_A_MEMBER)
        .execute(&pool)
        .await
        .unwrap();
    let repo = PgChannelsRepo::new(pool.clone());

    let result = repo
        .create_connected_teams_channel(
            user(TEAM_A_MEMBER),
            CreateConnectedTeamsChannelRequest {
                name: "Team A x Team B".to_string(),
                team_ids: BTreeSet::from([TEAM_A, TEAM_B]),
            },
        )
        .await;

    assert!(result.is_err());
    let channels =
        sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM comms_channel_connected_teams"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(channels, 0);
}
