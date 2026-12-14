use crate::pg_channels_repo::PgChannelsRepo;
use channels_core::ThreadId;
use channels_core::models::{
    AttachmentEntityReference, BotId, BotSenderProfile, ChannelPreviewRow, ChannelType,
    ChannelWithParticipants, CreateChannelRequest, CreateChannelType, CreateEntityMentionOptions,
    EntityMention, EntityMentionInsert, GetChannelsParams, GetChannelsRequest,
    GetThreadReplyRowsRequest, ParticipantRole, PatchChannelRequest,
};
use channels_core::ports::{ChannelListRepo, ChannelRepo};
use chrono::{DateTime, Utc};
use filter_ast::Expr;
use item_filters::ast::{
    LiteralTree,
    channel::{ChannelLiteral, ChannelThreadLiteral},
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::{CreatedAt, Cursor, CursorVal, Query, SimpleSortMethod};
use sqlx::{Pool, Postgres};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use uuid::Uuid;

const CH1: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c01);
const CH2: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c02);
const CH3: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c03);
const CH5_NO_ACTIVITY: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c05);
const TEAM_A: Uuid = Uuid::from_u128(0x11111111_1111_1111_1111_111111111111);
const TEAM_A_AUTO_ACTIVE: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c11);
const TEAM_A_AUTO_LEFT: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c12);
const TEAM_A_MANUAL: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c13);
const TEAM_B_AUTO: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c21);
const TEAM_OWNER_A: &str = "macro|team-owner-a@test.com";
const MSG1: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000001);
const MSG2: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000002);
const MSG3: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000003);
const MSG31: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000031);
const REPLY1: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_00000000b001);
const REPLY2: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_00000000b002);
const REPLY3: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_00000000b003);
const DELETED_MSG_ATTACHMENT: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_00000000a004);
const INITIATIVE_A: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_0000000000a1);
const COMMENT_ON_INITIATIVE: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_00000000c0a1);
const COMMENT_ON_DOCUMENT: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_00000000c0a2);
const USER_A: &str = "macro|user-a@test.com";
const USER_B: &str = "macro|user-b@test.com";
const USER_C: &str = "macro|user-c@test.com";
const NON_MEMBER: &str = "macro|user-d@test.com";
const USER_E: &str = "macro|user-e@test.com";
const LEFT_USER: &str = "macro|left-user@test.com";
// Participant-filter fixture threads in ch4 (see channels_repo.sql).
const T41: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000041);
const T42: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000042);
const T43: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000043);
const T44: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000044);

fn repo(pool: Pool<Postgres>) -> PgChannelsRepo {
    PgChannelsRepo::new(pool)
}

fn macro_user_id(user_id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(user_id.to_owned()).expect("valid macro user id")
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn team_admin_authority_is_scoped_to_exact_membership(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let team_b = Uuid::from_u128(0x22222222_2222_2222_2222_222222222222);
    let actor = macro_user_id(LEFT_USER);
    assert!(!repo.user_is_team_admin(&actor, TEAM_A).await.unwrap());

    sqlx::query!(
        "UPDATE team_user SET team_role = 'admin'::team_role WHERE user_id = $1",
        LEFT_USER
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(repo.user_is_team_admin(&actor, TEAM_A).await.unwrap());
    assert!(!repo.user_is_team_admin(&actor, team_b).await.unwrap());

    sqlx::query!(
        "UPDATE team_user SET team_role = 'owner'::team_role WHERE user_id = $1",
        LEFT_USER
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(repo.user_is_team_admin(&actor, TEAM_A).await.unwrap());
    assert!(
        !repo
            .user_is_team_admin(&macro_user_id(NON_MEMBER), TEAM_A)
            .await
            .unwrap()
    );
}

fn thread_rows_request(
    user_id: &str,
    filter: LiteralTree<ChannelThreadLiteral>,
    sort: SimpleSortMethod,
    limit: u32,
) -> GetThreadReplyRowsRequest {
    GetThreadReplyRowsRequest {
        macro_id: macro_user_id(user_id),
        limit: Some(limit),
        query: Query::Sort(sort, filter),
    }
}

fn thread_filter(literal: ChannelThreadLiteral) -> LiteralTree<ChannelThreadLiteral> {
    Some(Arc::new(Expr::val(literal)))
}

fn report_err(e: rootcause::Report) -> anyhow::Error {
    anyhow::anyhow!("{e:?}")
}

fn channels_params(user_id: &str, filter: LiteralTree<ChannelLiteral>) -> GetChannelsParams {
    GetChannelsRequest {
        macro_id: macro_user_id(user_id),
        limit: Some(50),
        include_frecency: false,
        query: Query::Sort(SimpleSortMethod::UpdatedAt, filter),
    }
    .into_params()
}

fn channel_filter(literal: ChannelLiteral) -> LiteralTree<ChannelLiteral> {
    Some(Arc::new(Expr::val(literal)))
}

fn channel_list_fixture_viewed_at(channel_id: Uuid) -> Option<DateTime<Utc>> {
    match channel_id {
        CH1 => Some("2024-01-01T00:00:00Z".parse().unwrap()),
        CH3 => Some("2024-01-04T00:00:00Z".parse().unwrap()),
        CH5_NO_ACTIVITY => None,
        id => panic!("unexpected channel {id}"),
    }
}

fn channel_list_sort_timestamp(
    channel: &ChannelWithParticipants,
    sort: SimpleSortMethod,
) -> DateTime<Utc> {
    match sort {
        SimpleSortMethod::CreatedAt => channel.channel.created_at,
        SimpleSortMethod::UpdatedAt => channel.channel.updated_at,
        SimpleSortMethod::ViewedAt => {
            channel_list_fixture_viewed_at(channel.channel.id).unwrap_or_default()
        }
        SimpleSortMethod::ViewedUpdated => {
            channel_list_fixture_viewed_at(channel.channel.id).unwrap_or(channel.channel.updated_at)
        }
    }
}

fn participant_roles(channel: &ChannelWithParticipants) -> Vec<(String, ParticipantRole)> {
    let mut participants = channel
        .participants
        .iter()
        .map(|participant| {
            assert_eq!(participant.channel_id, channel.channel.id);
            assert!(participant.left_at.is_none());
            (participant.user_id.clone(), participant.role)
        })
        .collect::<Vec<_>>();
    participants.sort_by(|a, b| a.0.cmp(&b.0));
    participants
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_list_flags_active_participation(pool: Pool<Postgres>) {
    let repo = repo(pool);

    // left-user actively participates in c11 and c13 (Team A) and c21 (Team B).
    // Channels they left (c12, ch1, ch3, ch4) stay out of the unfiltered list,
    // including c12 despite their Team A membership.
    let channels = repo
        .get_user_channels_with_participants(channels_params(LEFT_USER, None))
        .await
        .unwrap();

    let ids: HashSet<Uuid> = channels.iter().map(|c| c.channel.id).collect();
    assert_eq!(
        ids,
        HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL, TEAM_B_AUTO])
    );
    assert!(channels.iter().all(|c| c.is_participant));
    let auto_join_by_id: HashMap<_, _> = channels
        .iter()
        .map(|channel| (channel.channel.id, channel.channel.auto_join_team))
        .collect();
    assert_eq!(auto_join_by_id.get(&TEAM_A_AUTO_ACTIVE), Some(&true));
    assert_eq!(auto_join_by_id.get(&TEAM_A_MANUAL), Some(&false));
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_list_excludes_non_member_team_channels_by_default(pool: Pool<Postgres>) {
    let repo = repo(pool);

    // user-d is on Team B but never joined its channel c21: without an
    // IsParticipant filter the list stays participant-only.
    let channels = repo
        .get_user_channels_with_participants(channels_params(NON_MEMBER, None))
        .await
        .unwrap();

    assert!(channels.is_empty());
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn is_participant_filter_false_returns_non_member_team_channels(pool: Pool<Postgres>) {
    let repo = repo(pool);

    // For left-user the only Team A channel without an active membership is
    // c12 (they left it). Active channels and other teams' channels stay out.
    let channels = repo
        .get_user_channels_with_participants(channels_params(
            LEFT_USER,
            channel_filter(ChannelLiteral::IsParticipant(false)),
        ))
        .await
        .unwrap();

    let ids: Vec<Uuid> = channels.iter().map(|c| c.channel.id).collect();
    assert_eq!(ids, vec![TEAM_A_AUTO_LEFT]);
    assert!(!channels[0].is_participant);
    // Their own left row is not listed as a participant.
    assert!(channels[0].participants.is_empty());

    // user-d never joined Team B's channel c21: the filter surfaces it with
    // its active participants (left-user is still an active member there).
    let channels = repo
        .get_user_channels_with_participants(channels_params(
            NON_MEMBER,
            channel_filter(ChannelLiteral::IsParticipant(false)),
        ))
        .await
        .unwrap();

    let ids: Vec<Uuid> = channels.iter().map(|c| c.channel.id).collect();
    assert_eq!(ids, vec![TEAM_B_AUTO]);
    assert!(!channels[0].is_participant);
    assert_eq!(channels[0].participants.len(), 1);
    assert_eq!(channels[0].participants[0].user_id, LEFT_USER);
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn is_participant_filter_true_matches_default_membership(pool: Pool<Postgres>) {
    let repo = repo(pool);

    let filtered = repo
        .get_user_channels_with_participants(channels_params(
            LEFT_USER,
            channel_filter(ChannelLiteral::IsParticipant(true)),
        ))
        .await
        .unwrap();
    let unfiltered = repo
        .get_user_channels_with_participants(channels_params(LEFT_USER, None))
        .await
        .unwrap();

    let filtered_ids: HashSet<Uuid> = filtered.iter().map(|c| c.channel.id).collect();
    let unfiltered_ids: HashSet<Uuid> = unfiltered.iter().map(|c| c.channel.id).collect();
    assert_eq!(filtered_ids, unfiltered_ids);
    assert!(filtered.iter().all(|c| c.is_participant));
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn is_participant_filter_inside_not_widens_candidates(pool: Pool<Postgres>) {
    let repo = repo(pool);

    // NOT(IsParticipant(true)) must behave like IsParticipant(false): the
    // candidate widening walks the whole AST, not just top-level literals.
    let channels = repo
        .get_user_channels_with_participants(channels_params(
            LEFT_USER,
            Some(Arc::new(Expr::is_not(Expr::val(
                ChannelLiteral::IsParticipant(true),
            )))),
        ))
        .await
        .unwrap();

    let ids: Vec<Uuid> = channels.iter().map(|c| c.channel.id).collect();
    assert_eq!(ids, vec![TEAM_A_AUTO_LEFT]);
    assert!(!channels[0].is_participant);
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_by_id_read_that_mentions_participation_returns_every_channel_the_user_can_open(
    pool: Pool<Postgres>,
) {
    const PRIVATE: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c91);
    sqlx::query!(
        r#"INSERT INTO comms_channels (id, name, channel_type, owner_id, created_at, updated_at)
           VALUES ($1, 'private', 'private', $2, '2024-01-01', '2024-01-01')"#,
        PRIVATE,
        USER_B,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO comms_channel_participants (channel_id, user_id, role, joined_at)
           VALUES ($1, $2, 'owner', '2024-01-01')"#,
        PRIVATE,
        USER_B,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = repo(pool);
    // user-d is in no channel and on Team B: they can open the public
    // channels and Team B's channel, not Team A's or the private one.
    let named = [CH1, CH2, TEAM_A_AUTO_ACTIVE, TEAM_B_AUTO, PRIVATE]
        .into_iter()
        .map(|id| Expr::val(ChannelLiteral::ChannelId(id)))
        .reduce(Expr::or)
        .unwrap();
    let either_participation = Expr::or(
        Expr::val(ChannelLiteral::IsParticipant(true)),
        Expr::val(ChannelLiteral::IsParticipant(false)),
    );

    let opened = repo
        .get_user_channels_with_participants(channels_params(
            NON_MEMBER,
            Some(Arc::new(Expr::and(
                named.clone(),
                either_participation.clone(),
            ))),
        ))
        .await
        .unwrap();
    let opened_ids: HashSet<Uuid> = opened.iter().map(|c| c.channel.id).collect();
    assert_eq!(opened_ids, HashSet::from([CH1, CH2, TEAM_B_AUTO]));
    assert!(opened.iter().all(|c| !c.is_participant));

    // Reads that name ids without mentioning participation (favorites, CRM
    // associations) stay bounded by membership, and so do lists.
    assert!(
        channel_ids_matching(&repo, NON_MEMBER, named)
            .await
            .is_empty()
    );
    assert_eq!(
        channel_ids_matching(&repo, NON_MEMBER, either_participation).await,
        HashSet::from([TEAM_B_AUTO])
    );
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_read_keyed_by_ids_or_team_keeps_joined_channels_only(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use item_filters::NotificationState::Done;

    seed_channel_list_notifications(&pool).await?;
    let repo = repo(pool);
    let joined: HashSet<Uuid> = repo
        .get_user_channels_with_participants(channels_params(LEFT_USER, None))
        .await?
        .into_iter()
        .map(|c| c.channel.id)
        .collect();
    let id = |id| Expr::val(ChannelLiteral::ChannelId(id));
    let participant = Expr::val(ChannelLiteral::IsParticipant(true));
    let named_ids = [CH1, TEAM_A_AUTO_ACTIVE, TEAM_A_AUTO_LEFT, TEAM_B_AUTO];
    let named = named_ids.into_iter().map(id).reduce(Expr::or).unwrap();
    let joined_named: HashSet<Uuid> = named_ids
        .into_iter()
        .filter(|id| joined.contains(id))
        .collect();
    assert_eq!(
        joined_named,
        HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_B_AUTO])
    );

    assert_eq!(
        channel_ids_matching(&repo, LEFT_USER, named.clone()).await,
        joined_named
    );
    assert_eq!(
        channel_ids_matching(&repo, LEFT_USER, Expr::and(participant.clone(), named)).await,
        joined_named
    );
    // Team A's left channel is the team's, but left-user left it.
    assert_eq!(
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::and(participant, Expr::val(ChannelLiteral::TeamId(TEAM_A)))
        )
        .await,
        HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL])
    );
    let not_done = |channel| Expr::and(id(channel), Expr::is_not(channel_state(Done)));
    assert_eq!(
        channel_ids_matching(&repo, LEFT_USER, not_done(TEAM_A_AUTO_ACTIVE)).await,
        HashSet::from([TEAM_A_AUTO_ACTIVE])
    );
    assert!(
        channel_ids_matching(&repo, LEFT_USER, not_done(TEAM_B_AUTO))
            .await
            .is_empty()
    );
    Ok(())
}

#[test]
fn joined_candidates_start_from_named_ids_or_teams() {
    use super::ChannelCandidates::{Joined, JoinedByChannel, JoinedKeyed, Named, WithTeamChannels};
    use item_filters::NotificationState::Done;

    let id = || Expr::val(ChannelLiteral::ChannelId(CH1));
    let team = || Expr::val(ChannelLiteral::TeamId(TEAM_A));
    let participant = |is| Expr::val(ChannelLiteral::IsParticipant(is));
    let org = || Expr::val(ChannelLiteral::OrganizationId(1));
    let pick = |filter: Expr<ChannelLiteral>| {
        format!("{:?}", super::ChannelCandidates::for_filter(Some(filter)))
    };
    let want = |candidates: super::ChannelCandidates, filter: Option<Expr<ChannelLiteral>>| {
        format!("{:?}", (candidates, filter))
    };

    assert_eq!(
        format!("{:?}", super::ChannelCandidates::for_filter(None)),
        want(Joined, None)
    );
    assert_eq!(pick(id()), want(JoinedKeyed, Some(id())));
    assert_eq!(
        pick(Expr::or(id(), team())),
        want(JoinedKeyed, Some(Expr::or(id(), team())))
    );
    assert_eq!(
        pick(Expr::and(participant(true), id())),
        want(JoinedKeyed, Some(id()))
    );
    assert_eq!(
        pick(Expr::and(Expr::and(team(), participant(true)), org())),
        want(JoinedKeyed, Some(Expr::and(team(), org())))
    );
    assert_eq!(pick(participant(true)), want(Joined, None));
    assert_eq!(
        pick(Expr::or(id(), org())),
        want(Joined, Some(Expr::or(id(), org())))
    );
    assert_eq!(
        pick(Expr::is_not(id())),
        want(Joined, Some(Expr::is_not(id())))
    );
    assert_eq!(
        pick(Expr::is_not(channel_state(Done))),
        want(JoinedByChannel, Some(Expr::is_not(channel_state(Done))))
    );
    assert_eq!(
        pick(Expr::and(participant(true), channel_state(Done))),
        want(JoinedByChannel, Some(channel_state(Done)))
    );
    assert_eq!(
        pick(Expr::and(id(), channel_state(Done))),
        want(JoinedByChannel, Some(Expr::and(id(), channel_state(Done))))
    );
    assert_eq!(
        pick(Expr::and(team(), Expr::is_not(channel_state(Done)))),
        want(
            JoinedByChannel,
            Some(Expr::and(team(), Expr::is_not(channel_state(Done))))
        )
    );
    // Literals the SQL leaves out, and double negation, keep the id lookup.
    let thread = || Expr::val(ChannelLiteral::ThreadId(CH2));
    assert_eq!(
        pick(Expr::is_not(Expr::is_not(id()))),
        want(JoinedKeyed, Some(Expr::is_not(Expr::is_not(id()))))
    );
    assert_eq!(
        pick(Expr::or(id(), thread())),
        want(JoinedKeyed, Some(Expr::or(id(), thread())))
    );
    assert_eq!(
        pick(Expr::is_not(Expr::or(Expr::is_not(id()), org()))),
        want(
            JoinedKeyed,
            Some(Expr::is_not(Expr::or(Expr::is_not(id()), org())))
        )
    );
    assert_eq!(
        pick(Expr::is_not(Expr::and(id(), org()))),
        want(Joined, Some(Expr::is_not(Expr::and(id(), org()))))
    );
    assert_eq!(pick(thread()), want(Joined, Some(thread())));
    let unimportant = || Expr::val(ChannelLiteral::Importance(false));
    assert_eq!(
        pick(Expr::or(id(), unimportant())),
        want(JoinedKeyed, Some(Expr::or(id(), unimportant())))
    );
    assert_eq!(
        pick(Expr::and(team(), Expr::is_not(unimportant()))),
        want(
            JoinedKeyed,
            Some(Expr::and(team(), Expr::is_not(unimportant())))
        )
    );
    assert_eq!(
        pick(Expr::is_not(unimportant())),
        want(Joined, Some(Expr::is_not(unimportant())))
    );
    assert_eq!(pick(unimportant()), want(JoinedKeyed, Some(unimportant())));
    let either = Expr::or(participant(true), participant(false));
    assert_eq!(
        pick(Expr::and(id(), either.clone())),
        want(Named, Some(Expr::and(id(), either.clone())))
    );
    assert_eq!(
        pick(Expr::and(team(), either.clone())),
        want(WithTeamChannels, Some(Expr::and(team(), either)))
    );

    let sql = super::build_channel_list_query(&Some(Arc::new(Expr::and(participant(true), id()))))
        .sql()
        .to_owned();
    assert!(!sql.contains("fcp"), "{sql}");
    assert!(
        sql.find("c.id = ").unwrap() < sql.find("OFFSET 0").unwrap(),
        "the ids narrow the channels inside the fence: {sql}"
    );
}

fn channel_state(state: item_filters::NotificationState) -> Expr<ChannelLiteral> {
    Expr::val(ChannelLiteral::NotificationState(state))
}

async fn channel_ids_matching(
    repo: &PgChannelsRepo,
    user_id: &str,
    filter: Expr<ChannelLiteral>,
) -> HashSet<Uuid> {
    repo.get_user_channels_with_participants(channels_params(user_id, Some(Arc::new(filter))))
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.channel.id)
        .collect()
}

/// left-user participates in c11, c13 and c21, and can see c12 (left Team A
/// channel) only through `IsParticipant(false)`. Their notifications:
/// c11 unseen, c13 seen + unseen, c21 done, c12 unseen.
async fn seed_channel_list_notifications(pool: &Pool<Postgres>) -> anyhow::Result<()> {
    insert_channel_message_notification(pool, LEFT_USER, TEAM_A_AUTO_ACTIVE, MSG1, false, false)
        .await?;
    insert_channel_message_notification(pool, LEFT_USER, TEAM_A_MANUAL, MSG1, false, true).await?;
    insert_channel_message_notification(pool, LEFT_USER, TEAM_A_MANUAL, MSG2, false, false).await?;
    insert_channel_message_notification(pool, LEFT_USER, TEAM_B_AUTO, MSG1, true, false).await?;
    insert_channel_message_notification(pool, LEFT_USER, TEAM_A_AUTO_LEFT, MSG1, false, false)
        .await?;

    // Rows that must never match left-user's filters: another user's unseen
    // notification, a soft-deleted unseen one, and an unseen notification of a
    // different entity type whose item id collides with a channel id.
    insert_channel_message_notification(pool, USER_A, TEAM_B_AUTO, MSG1, false, false).await?;
    insert_channel_message_notification(pool, LEFT_USER, TEAM_B_AUTO, MSG2, false, false).await?;
    sqlx::query(
        r#"
        UPDATE user_notification un
        SET deleted_at = NOW()
        FROM notification n
        WHERE n.id = un.notification_id
          AND un.user_id = $1
          AND n.event_item_id = $2
          AND n.metadata->>'messageId' = $3
        "#,
    )
    .bind(LEFT_USER)
    .bind(TEAM_B_AUTO.to_string())
    .bind(MSG2.to_string())
    .execute(pool)
    .await?;

    let document_notification = Uuid::new_v4();
    sqlx::query(
        r#"
        INSERT INTO notification (
            id, notification_event_type, event_item_id, event_item_type, service_sender, metadata
        )
        VALUES ($1, 'document_mention', $2, 'document', 'channels-test', '{}'::jsonb)
        "#,
    )
    .bind(document_notification)
    .bind(TEAM_B_AUTO.to_string())
    .execute(pool)
    .await?;
    insert_user_notification(pool, LEFT_USER, document_notification, false, false).await
}

#[test]
fn channel_list_states_seek_the_viewer_entity_index() {
    use item_filters::NotificationState::{Done, Seen, Unseen};

    for state in [Unseen, Seen, Done] {
        let sql = super::build_channel_notification_state_clause(state);
        assert!(sql.contains("un.event_item_id = (c.id)::text"), "{sql}");
        assert!(!sql.contains("ARRAY("), "{sql}");
        assert!(!sql.contains("JOIN notification"), "{sql}");
    }
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_list_filters_by_notification_state(pool: Pool<Postgres>) -> anyhow::Result<()> {
    use item_filters::NotificationState::{Done, Seen, Unseen};

    seed_channel_list_notifications(&pool).await?;
    let repo = repo(pool);

    assert_eq!(
        channel_ids_matching(&repo, LEFT_USER, channel_state(Unseen)).await,
        HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL])
    );
    assert_eq!(
        channel_ids_matching(&repo, LEFT_USER, channel_state(Seen)).await,
        HashSet::from([TEAM_A_MANUAL])
    );
    assert_eq!(
        channel_ids_matching(&repo, LEFT_USER, channel_state(Done)).await,
        HashSet::from([TEAM_B_AUTO])
    );
    // Another user's notification state never leaks into left-user's list.
    assert!(
        channel_ids_matching(&repo, USER_A, channel_state(Unseen))
            .await
            .is_empty()
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_list_notification_state_boolean_semantics(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use item_filters::NotificationState::{Done, Seen, Unseen};

    seed_channel_list_notifications(&pool).await?;
    let repo = repo(pool);

    // NOT is evaluated per channel: c21 has no live unseen notification.
    assert_eq!(
        channel_ids_matching(&repo, LEFT_USER, Expr::is_not(channel_state(Unseen))).await,
        HashSet::from([TEAM_B_AUTO])
    );
    assert_eq!(
        channel_ids_matching(&repo, LEFT_USER, Expr::is_not(channel_state(Done))).await,
        HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL])
    );
    assert_eq!(
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::or(channel_state(Unseen), channel_state(Done))
        )
        .await,
        HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL, TEAM_B_AUTO])
    );
    // AND may be satisfied by different notifications of the same channel.
    assert_eq!(
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::and(channel_state(Unseen), channel_state(Seen))
        )
        .await,
        HashSet::from([TEAM_A_MANUAL])
    );
    assert!(
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::and(channel_state(Seen), channel_state(Done))
        )
        .await
        .is_empty()
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_list_unseen_or_seen_stays_on_joined_channels(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use item_filters::NotificationState::{Seen, Unseen};

    seed_channel_list_notifications(&pool).await?;
    let repo = repo(pool);
    let not_done = Expr::or(channel_state(Unseen), channel_state(Seen));

    // The sidebar Inbox presets send `channelDone: false` without a
    // participation literal, so the candidates are joined channels only.
    let builder = super::build_channel_list_query(&Some(Arc::new(not_done.clone())));
    let sql = builder.sql().to_owned();
    assert!(!sql.contains("team_user"), "{sql}");

    // c12 has an unseen notification but left-user left it; c21 has only a
    // done and a soft-deleted unseen notification.
    assert_eq!(
        channel_ids_matching(&repo, LEFT_USER, not_done).await,
        HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL])
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_list_notification_state_with_participation(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use item_filters::NotificationState::{Done, Seen, Unseen};

    seed_channel_list_notifications(&pool).await?;
    let repo = repo(pool);
    let participant = |is_participant| Expr::val(ChannelLiteral::IsParticipant(is_participant));

    // The inbox signal filter: (unseen OR seen) AND participant.
    assert_eq!(
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::and(
                Expr::or(channel_state(Unseen), channel_state(Seen)),
                participant(true),
            )
        )
        .await,
        HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL])
    );
    assert_eq!(
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::and(Expr::is_not(channel_state(Done)), participant(true))
        )
        .await,
        HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL])
    );
    assert_eq!(
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::and(channel_state(Unseen), participant(false))
        )
        .await,
        HashSet::from([TEAM_A_AUTO_LEFT])
    );
    // OR with participation widens to the team candidates: c12 only matches by
    // its own unseen notification.
    assert_eq!(
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::or(channel_state(Unseen), participant(true))
        )
        .await,
        HashSet::from([
            TEAM_A_AUTO_ACTIVE,
            TEAM_A_AUTO_LEFT,
            TEAM_A_MANUAL,
            TEAM_B_AUTO
        ])
    );
    assert_eq!(
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::or(channel_state(Done), participant(false))
        )
        .await,
        HashSet::from([TEAM_A_AUTO_LEFT, TEAM_B_AUTO])
    );
    Ok(())
}

#[sqlx::test(
    fixtures(
        path = "../../../fixtures",
        scripts("channels_repo", "channel_list_pagination")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_list_cursor_pagination_matches_unpaginated_results(pool: Pool<Postgres>) {
    let repo = repo(pool);

    for (sort, expected_ids) in [
        (SimpleSortMethod::CreatedAt, vec![CH3, CH5_NO_ACTIVITY, CH1]),
        (SimpleSortMethod::UpdatedAt, vec![CH1, CH5_NO_ACTIVITY, CH3]),
        (SimpleSortMethod::ViewedAt, vec![CH3, CH1, CH5_NO_ACTIVITY]),
        (
            SimpleSortMethod::ViewedUpdated,
            vec![CH3, CH5_NO_ACTIVITY, CH1],
        ),
    ] {
        let unpaginated = repo
            .get_user_channels_with_participants(
                GetChannelsRequest {
                    macro_id: macro_user_id(USER_A),
                    limit: Some(50),
                    include_frecency: false,
                    query: Query::Sort(sort, None),
                }
                .into_params(),
            )
            .await
            .unwrap();
        let unpaginated_ids = unpaginated
            .iter()
            .map(|channel| channel.channel.id)
            .collect::<Vec<_>>();
        assert_eq!(unpaginated_ids, expected_ids);

        let mut query = Query::Sort(sort, None);
        let mut paginated = Vec::new();
        loop {
            let page = repo
                .get_user_channels_with_participants(
                    GetChannelsRequest {
                        macro_id: macro_user_id(USER_A),
                        limit: Some(1),
                        include_frecency: false,
                        query,
                    }
                    .into_params(),
                )
                .await
                .unwrap();
            let Some(last) = page.last() else {
                break;
            };
            assert_eq!(page.len(), 1);
            assert_eq!(
                Some(last.channel.id),
                expected_ids.get(paginated.len()).copied(),
                "one-row {sort:?} page was out of order"
            );

            query = Query::Cursor(Cursor {
                id: last.channel.id,
                limit: 1,
                val: CursorVal {
                    sort_type: sort,
                    last_val: channel_list_sort_timestamp(last, sort),
                },
                filter: None,
            });
            paginated.extend(page);
            assert!(
                paginated.len() <= unpaginated.len(),
                "cursor pagination returned duplicate rows"
            );
        }

        let paginated_ids = paginated
            .iter()
            .map(|channel| channel.channel.id)
            .collect::<Vec<_>>();
        assert_eq!(paginated_ids, unpaginated_ids);
        assert_eq!(paginated.len(), unpaginated.len());

        for (expected, actual) in unpaginated.iter().zip(&paginated) {
            assert_eq!(actual.channel.id, expected.channel.id);
            assert_eq!(actual.is_participant, expected.is_participant);
            assert_eq!(participant_roles(actual), participant_roles(expected));
            assert!(actual.is_participant);

            let expected_participants = match actual.channel.id {
                CH1 => vec![
                    (USER_A.to_string(), ParticipantRole::Owner),
                    (USER_B.to_string(), ParticipantRole::Admin),
                    (USER_C.to_string(), ParticipantRole::Member),
                ],
                CH3 | CH5_NO_ACTIVITY => {
                    vec![(USER_A.to_string(), ParticipantRole::Owner)]
                }
                id => panic!("unexpected channel {id}"),
            };
            assert_eq!(participant_roles(actual), expected_participants);
        }
    }
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn create_channel_persists_auto_join_team_and_adds_current_members(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());

    let enabled_channel_id = repo
        .create_channel(
            macro_user_id(USER_A),
            None,
            CreateChannelRequest {
                name: Some("enabled".to_string()),
                channel_type: CreateChannelType::Team,
                team_id: Some(TEAM_A),
                auto_join_team: true,
                participants: HashSet::new(),
            },
        )
        .await
        .unwrap();
    let disabled_channel_id = repo
        .create_channel(
            macro_user_id(USER_A),
            None,
            CreateChannelRequest {
                name: Some("disabled".to_string()),
                channel_type: CreateChannelType::Team,
                team_id: Some(TEAM_A),
                auto_join_team: false,
                participants: HashSet::new(),
            },
        )
        .await
        .unwrap();

    let enabled = sqlx::query_scalar!(
        "SELECT auto_join_team FROM comms_channels WHERE id = $1",
        enabled_channel_id.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let disabled = sqlx::query_scalar!(
        "SELECT auto_join_team FROM comms_channels WHERE id = $1",
        disabled_channel_id.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let enabled_participants = sqlx::query!(
        r#"
        SELECT user_id, role AS "role: ParticipantRole"
        FROM comms_channel_participants
        WHERE channel_id = $1
        ORDER BY user_id
        "#,
        enabled_channel_id.id,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let disabled_participants = sqlx::query_scalar!(
        r#"
        SELECT user_id
        FROM comms_channel_participants
        WHERE channel_id = $1
        ORDER BY user_id
        "#,
        disabled_channel_id.id,
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert!(enabled);
    assert!(!disabled);
    assert_eq!(
        enabled_participants
            .iter()
            .map(|participant| (participant.user_id.as_str(), participant.role))
            .collect::<Vec<_>>(),
        vec![
            (LEFT_USER, ParticipantRole::Member),
            (USER_A, ParticipantRole::Owner),
        ]
    );
    assert_eq!(disabled_participants, vec![USER_A]);
    assert_eq!(
        enabled_channel_id.participant_user_ids,
        vec![macro_user_id(LEFT_USER), macro_user_id(USER_A)]
    );
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn maybe_get_dm_finds_channel_regardless_of_argument_order(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let user_a = macro_user_id(USER_A);
    let user_b = macro_user_id(USER_B);

    let created = repo
        .create_channel(
            user_a.clone(),
            None,
            CreateChannelRequest {
                name: None,
                channel_type: CreateChannelType::DirectMessage,
                team_id: None,
                auto_join_team: false,
                participants: HashSet::from([user_b.clone()]),
            },
        )
        .await
        .unwrap();

    let forward = repo
        .maybe_get_dm(user_a.clone(), user_b.clone())
        .await
        .unwrap();
    let reverse = repo.maybe_get_dm(user_b, user_a).await.unwrap();

    assert_eq!(forward, Some(created.id));
    assert_eq!(reverse, Some(created.id));
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn get_viewed_at_reads_the_users_own_row_even_after_leaving(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let viewed: DateTime<Utc> = "2024-01-04T12:30:00.123456Z".parse().unwrap();
    // The left user viewed the channel they later left; someone else viewed
    // another channel; nobody's row says the left user viewed TEAM_A_MANUAL.
    sqlx::query!(
        "INSERT INTO comms_activity (id, user_id, channel_id, viewed_at, created_at, updated_at)
         VALUES (gen_random_uuid(), $1, $2, $3, now(), now()),
                (gen_random_uuid(), $4, $5, now(), now(), now()),
                (gen_random_uuid(), $1, $6, NULL, now(), now())",
        LEFT_USER,
        TEAM_A_AUTO_LEFT,
        viewed.naive_utc(),
        USER_B,
        TEAM_A_MANUAL,
        TEAM_A_AUTO_ACTIVE,
    )
    .execute(&pool)
    .await
    .unwrap();

    let left_user = macro_user_id(LEFT_USER);
    assert_eq!(
        repo.get_viewed_at(left_user.clone(), TEAM_A_AUTO_LEFT)
            .await
            .unwrap(),
        Some(viewed)
    );
    assert_eq!(
        repo.get_viewed_at(left_user.clone(), TEAM_A_MANUAL)
            .await
            .unwrap(),
        None,
        "another user's view is not this user's"
    );
    assert_eq!(
        repo.get_viewed_at(left_user, TEAM_A_AUTO_ACTIVE)
            .await
            .unwrap(),
        None,
        "a row that only records an interaction has no view"
    );
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn patch_channel_rename_advances_updated_at(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let before = sqlx::query!(
        "SELECT name, updated_at FROM comms_channels WHERE id = $1",
        CH1,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    repo.patch_channel(
        CH1,
        USER_A.to_string(),
        None,
        PatchChannelRequest {
            channel_name: Some("renamed-channel".to_string()),
            convert_to_team_channel: None,
            auto_join_team: None,
        },
    )
    .await
    .unwrap();

    let after = sqlx::query!(
        "SELECT name, updated_at FROM comms_channels WHERE id = $1",
        CH1,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(after.name.as_deref(), Some("renamed-channel"));
    assert!(after.updated_at > before.updated_at);
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn patch_channel_rename_allows_a_member(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());

    repo.patch_channel(
        CH1,
        USER_C.to_string(),
        None,
        PatchChannelRequest {
            channel_name: Some("member-renamed".to_string()),
            convert_to_team_channel: None,
            auto_join_team: None,
        },
    )
    .await
    .unwrap();

    let after = sqlx::query!("SELECT name FROM comms_channels WHERE id = $1", CH1)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after.name.as_deref(), Some("member-renamed"));
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn patch_channel_settings_reject_a_member(pool: Pool<Postgres>) {
    let repo = repo(pool);

    let err = repo
        .patch_channel(
            CH1,
            USER_C.to_string(),
            None,
            PatchChannelRequest {
                channel_name: None,
                convert_to_team_channel: None,
                auto_join_team: Some(false),
            },
        )
        .await
        .expect_err("member cannot change auto-join");

    assert!(
        err.to_string()
            .contains("to patch channel settings you must be an admin or owner")
    );
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn patch_channel_converts_to_team_and_updates_auto_join_members(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let user_id = macro_user_id(TEAM_OWNER_A);
    sqlx::query!(
        r#"
        INSERT INTO team_user (user_id, team_id, team_role)
        VALUES ($1, $2, 'admin'::team_role)
        "#,
        TEAM_OWNER_A,
        TEAM_A,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, user_id, role)
        VALUES ($1, $2, 'admin'::comms_participant_role)
        "#,
        CH1,
        TEAM_OWNER_A,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(repo.get_user_team_id(&user_id).await.unwrap(), Some(TEAM_A));

    let auto_joined = repo
        .patch_channel(
            CH1,
            TEAM_OWNER_A.to_string(),
            Some(TEAM_A),
            PatchChannelRequest {
                channel_name: None,
                convert_to_team_channel: Some(true),
                auto_join_team: Some(true),
            },
        )
        .await
        .unwrap();
    // The reactivated member counts as added; the admin was already active.
    assert!(auto_joined.contains(&LEFT_USER.to_string()));
    assert!(!auto_joined.contains(&TEAM_OWNER_A.to_string()));

    let channel = sqlx::query!(
        r#"
        SELECT
            channel_type AS "channel_type: ChannelType",
            team_id,
            auto_join_team
        FROM comms_channels
        WHERE id = $1
        "#,
        CH1,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(channel.channel_type, ChannelType::Team);
    assert_eq!(channel.team_id, Some(TEAM_A));
    assert!(channel.auto_join_team);

    let rejoined_team_member = sqlx::query!(
        r#"
        SELECT role AS "role: ParticipantRole", left_at
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        CH1,
        LEFT_USER,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rejoined_team_member.role, ParticipantRole::Member);
    assert!(rejoined_team_member.left_at.is_none());

    let participant_count = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM comms_channel_participants WHERE channel_id = $1",
        CH1,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let turned_off = repo
        .patch_channel(
            CH1,
            TEAM_OWNER_A.to_string(),
            Some(TEAM_A),
            PatchChannelRequest {
                channel_name: None,
                convert_to_team_channel: None,
                auto_join_team: Some(false),
            },
        )
        .await
        .unwrap();
    assert!(turned_off.is_empty());

    let auto_join_team = sqlx::query_scalar!(
        "SELECT auto_join_team FROM comms_channels WHERE id = $1",
        CH1,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let participant_count_after = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM comms_channel_participants WHERE channel_id = $1",
        CH1,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!auto_join_team);
    assert_eq!(participant_count_after, participant_count);
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn patch_team_channel_converts_to_private_and_clears_team_settings(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let participant_count = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM comms_channel_participants WHERE channel_id = $1",
        TEAM_A_AUTO_ACTIVE,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    repo.patch_channel(
        TEAM_A_AUTO_ACTIVE,
        LEFT_USER.to_string(),
        None,
        PatchChannelRequest {
            channel_name: None,
            convert_to_team_channel: Some(false),
            auto_join_team: Some(true),
        },
    )
    .await
    .unwrap();

    let channel = sqlx::query!(
        r#"
        SELECT
            channel_type AS "channel_type: ChannelType",
            team_id,
            auto_join_team
        FROM comms_channels
        WHERE id = $1
        "#,
        TEAM_A_AUTO_ACTIVE,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(channel.channel_type, ChannelType::Private);
    assert_eq!(channel.team_id, None);
    assert!(!channel.auto_join_team);

    let participant_count_after = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM comms_channel_participants WHERE channel_id = $1",
        TEAM_A_AUTO_ACTIVE,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(participant_count_after, participant_count);
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn auto_join_is_enabled_team_scoped_and_idempotent(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let user_id = macro_user_id(NON_MEMBER);

    let mut joined = repo.auto_join_by_team_id(&TEAM_A, &user_id).await.unwrap();
    joined.sort();
    let joined_again = repo.auto_join_by_team_id(&TEAM_A, &user_id).await.unwrap();

    assert_eq!(joined, vec![TEAM_A_AUTO_ACTIVE, TEAM_A_AUTO_LEFT]);
    assert!(joined_again.is_empty());

    let channel_ids = sqlx::query_scalar!(
        r#"
        SELECT channel_id
        FROM comms_channel_participants
        WHERE user_id = $1
        ORDER BY channel_id
        "#,
        user_id.as_ref(),
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(channel_ids, vec![TEAM_A_AUTO_ACTIVE, TEAM_A_AUTO_LEFT]);
    assert!(!channel_ids.contains(&TEAM_A_MANUAL));
    assert!(!channel_ids.contains(&TEAM_B_AUTO));
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn auto_join_reactivates_left_members_without_changing_active_memberships(
    pool: Pool<Postgres>,
) {
    let repo = repo(pool.clone());
    let user_id = macro_user_id(LEFT_USER);
    let active_before = sqlx::query!(
        r#"
        SELECT role AS "role: ParticipantRole", joined_at
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        TEAM_A_AUTO_ACTIVE,
        user_id.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let left_before = sqlx::query!(
        r#"
        SELECT joined_at
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        TEAM_A_AUTO_LEFT,
        user_id.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let changed = repo.auto_join_by_team_id(&TEAM_A, &user_id).await.unwrap();
    assert_eq!(changed, vec![TEAM_A_AUTO_LEFT]);

    let active_after = sqlx::query!(
        r#"
        SELECT role AS "role: ParticipantRole", joined_at, left_at::timestamptz AS "left_at?"
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        TEAM_A_AUTO_ACTIVE,
        user_id.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let reactivated = sqlx::query!(
        r#"
        SELECT role AS "role: ParticipantRole", joined_at, left_at::timestamptz AS "left_at?"
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        TEAM_A_AUTO_LEFT,
        user_id.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(active_after.role, active_before.role);
    assert_eq!(active_after.joined_at, active_before.joined_at);
    assert!(active_after.left_at.is_none());
    assert_eq!(reactivated.role, ParticipantRole::Member);
    assert!(reactivated.joined_at > left_before.joined_at);
    assert!(reactivated.left_at.is_none());
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn leave_soft_leaves_all_team_channels_and_returns_only_changes(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let user_id = macro_user_id(LEFT_USER);
    let original_left_at = sqlx::query_scalar!(
        r#"
        SELECT left_at::timestamptz
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        TEAM_A_AUTO_LEFT,
        user_id.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let mut changed = repo.leave_by_team_id(&TEAM_A, &user_id).await.unwrap();
    changed.sort_unstable();

    assert_eq!(changed, vec![TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL]);
    assert!(
        repo.leave_by_team_id(&TEAM_A, &user_id)
            .await
            .unwrap()
            .is_empty()
    );

    let team_a_active_count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*) AS "count!"
        FROM comms_channel_participants cp
        JOIN comms_channels cc ON cc.id = cp.channel_id
        WHERE cc.team_id = $1 AND cp.user_id = $2 AND cp.left_at IS NULL
        "#,
        TEAM_A,
        user_id.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let unchanged_left_at = sqlx::query_scalar!(
        r#"
        SELECT left_at::timestamptz
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        TEAM_A_AUTO_LEFT,
        user_id.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let other_team_left_at = sqlx::query_scalar!(
        r#"
        SELECT left_at::timestamptz
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        TEAM_B_AUTO,
        user_id.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(team_a_active_count, 0);
    assert_eq!(unchanged_left_at, original_left_at);
    assert!(other_team_left_at.is_none());
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn rollback_restores_exact_channels_without_changing_role_or_joined_at(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let user_id = macro_user_id(LEFT_USER);
    let before = sqlx::query!(
        r#"
        SELECT channel_id, role AS "role: ParticipantRole", joined_at
        FROM comms_channel_participants
        WHERE user_id = $1 AND channel_id = ANY($2)
        ORDER BY channel_id
        "#,
        user_id.as_ref(),
        &[TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL],
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let changed = repo.leave_by_team_id(&TEAM_A, &user_id).await.unwrap();

    repo.restore_by_channel_ids(&user_id, &changed)
        .await
        .unwrap();

    let restored = sqlx::query!(
        r#"
        SELECT channel_id, role AS "role: ParticipantRole", joined_at,
               left_at::timestamptz AS "left_at?"
        FROM comms_channel_participants
        WHERE user_id = $1 AND channel_id = ANY($2)
        ORDER BY channel_id
        "#,
        user_id.as_ref(),
        &[TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL],
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let previously_left = sqlx::query_scalar!(
        r#"
        SELECT left_at::timestamptz
        FROM comms_channel_participants
        WHERE channel_id = $1 AND user_id = $2
        "#,
        TEAM_A_AUTO_LEFT,
        user_id.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(restored.len(), before.len());
    for (restored, before) in restored.iter().zip(before) {
        assert_eq!(restored.channel_id, before.channel_id);
        assert_eq!(restored.role, before.role);
        assert_eq!(restored.joined_at, before.joined_at);
        assert!(restored.left_at.is_none());
    }
    assert!(previously_left.is_some());
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn add_participant_atomically_adds_or_reactivates(pool: Pool<Postgres>) {
    let repo = repo(pool);

    assert!(
        !repo
            .add_participant(CH1, macro_user_id(USER_A), ParticipantRole::Member)
            .await
            .unwrap()
    );
    assert!(
        repo.add_participant(CH1, macro_user_id(LEFT_USER), ParticipantRole::Member)
            .await
            .unwrap()
    );
    assert!(
        !repo
            .add_participant(CH1, macro_user_id(LEFT_USER), ParticipantRole::Member)
            .await
            .unwrap()
    );
    assert!(
        repo.add_participant(CH1, macro_user_id(NON_MEMBER), ParticipantRole::Member)
            .await
            .unwrap()
    );
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_join_code_is_generated_once_and_reused(pool: Pool<Postgres>) {
    let repo = repo(pool);

    let first = repo.get_or_create_channel_join_code(CH1).await.unwrap();
    let second = repo.get_or_create_channel_join_code(CH1).await.unwrap();

    assert_eq!(first, second);
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_can_be_resolved_by_join_code(pool: Pool<Postgres>) {
    let repo = repo(pool);
    let join_code = repo.get_or_create_channel_join_code(CH1).await.unwrap();

    let channel = repo
        .get_channel_info_by_join_code(join_code)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(channel.id, CH1);
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn unknown_channel_join_code_resolves_to_none(pool: Pool<Postgres>) {
    let repo = repo(pool);

    let channel = repo
        .get_channel_info_by_join_code(Uuid::new_v4())
        .await
        .unwrap();

    assert!(channel.is_none());
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_are_visible_to_channel_members(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    let rows = repo
        .get_thread_messages(
            thread_rows_request(USER_A, None, SimpleSortMethod::UpdatedAt, 50).into_params(),
        )
        .await
        .map_err(report_err)?;

    let parent_ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();
    assert_eq!(parent_ids, vec![MSG3, MSG1, MSG31]);

    let msg1 = rows
        .iter()
        .find(|row| row.id == MSG1)
        .expect("msg1 thread should be returned");
    assert_eq!(msg1.thread.reply_count, 4);
    let reply_ids = msg1
        .thread
        .preview
        .iter()
        .map(|reply| reply.id)
        .collect::<Vec<_>>();
    assert_eq!(reply_ids, vec![REPLY1, REPLY2, REPLY3]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_are_scoped_to_active_channel_members(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    let rows = repo
        .get_thread_messages(
            thread_rows_request(NON_MEMBER, None, SimpleSortMethod::UpdatedAt, 50).into_params(),
        )
        .await
        .map_err(report_err)?;

    assert!(rows.is_empty());
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_thread_id(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let rows = repo
        .get_thread_messages(
            thread_rows_request(
                USER_A,
                thread_filter(ChannelThreadLiteral::ThreadId(MSG1)),
                SimpleSortMethod::UpdatedAt,
                50,
            )
            .into_params(),
        )
        .await
        .map_err(report_err)?;

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, MSG1);
    assert_eq!(rows[0].thread.reply_count, 4);
    let reply_ids = rows[0]
        .thread
        .preview
        .iter()
        .map(|reply| reply.id)
        .collect::<Vec<_>>();
    assert_eq!(reply_ids, vec![REPLY1, REPLY2, REPLY3]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_channel_id(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let rows = repo
        .get_thread_messages(
            thread_rows_request(
                USER_A,
                thread_filter(ChannelThreadLiteral::ChannelId(CH2)),
                SimpleSortMethod::UpdatedAt,
                50,
            )
            .into_params(),
        )
        .await
        .map_err(report_err)?;

    assert!(rows.is_empty());
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_root_sender(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let rows = repo
        .get_thread_messages(
            thread_rows_request(
                USER_A,
                thread_filter(ChannelThreadLiteral::RootSender(macro_user_id(USER_A))),
                SimpleSortMethod::UpdatedAt,
                50,
            )
            .into_params(),
        )
        .await
        .map_err(report_err)?;

    let parent_ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();
    assert_eq!(parent_ids, vec![MSG3, MSG1, MSG31]);
    Ok(())
}

async fn thread_ids_matching(
    pool: Pool<Postgres>,
    querying_user: &str,
    filter: Expr<ChannelThreadLiteral>,
) -> anyhow::Result<Vec<Uuid>> {
    let rows = repo(pool)
        .get_thread_messages(
            thread_rows_request(
                querying_user,
                Some(Arc::new(filter)),
                SimpleSortMethod::UpdatedAt,
                50,
            )
            .into_params(),
        )
        .await
        .map_err(report_err)?;
    Ok(rows.iter().map(|row| row.id).collect())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_has_replies(pool: Pool<Postgres>) -> anyhow::Result<()> {
    // user-a rooted msg1 (four replies), msg31 (one reply) and msg3 (none).
    let root_sender = || Expr::val(ChannelThreadLiteral::RootSender(macro_user_id(USER_A)));
    let with_replies = thread_ids_matching(
        pool.clone(),
        USER_A,
        Expr::and(
            root_sender(),
            Expr::val(ChannelThreadLiteral::HasReplies(true)),
        ),
    )
    .await?;
    assert_eq!(with_replies, vec![MSG1, MSG31]);

    let without_replies = thread_ids_matching(
        pool,
        USER_A,
        Expr::and(
            root_sender(),
            Expr::val(ChannelThreadLiteral::HasReplies(false)),
        ),
    )
    .await?;
    assert_eq!(without_replies, vec![MSG3]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_hides_unanswered_own_roots(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // The web Threads tab: threads user-a takes part in, minus roots they sent
    // that nobody answered. msg3 is user-a's unanswered root.
    let participant = Expr::val(ChannelThreadLiteral::Participant(macro_user_id(USER_A)));
    let unanswered_own_root = Expr::and(
        Expr::val(ChannelThreadLiteral::RootSender(macro_user_id(USER_A))),
        Expr::val(ChannelThreadLiteral::HasReplies(false)),
    );
    let parent_ids = thread_ids_matching(
        pool.clone(),
        USER_A,
        Expr::and(participant.clone(), Expr::is_not(unanswered_own_root)),
    )
    .await?;
    let all_participating = thread_ids_matching(pool, USER_A, participant).await?;

    assert!(all_participating.contains(&MSG3));
    assert_eq!(
        parent_ids,
        all_participating
            .into_iter()
            .filter(|id| *id != MSG3)
            .collect::<Vec<_>>()
    );
    Ok(())
}

async fn threads_matching_participant(
    pool: Pool<Postgres>,
    querying_user: &str,
    participant: &str,
) -> anyhow::Result<Vec<Uuid>> {
    let rows = repo(pool)
        .get_thread_messages(
            thread_rows_request(
                querying_user,
                thread_filter(ChannelThreadLiteral::Participant(macro_user_id(
                    participant,
                ))),
                SimpleSortMethod::UpdatedAt,
                50,
            )
            .into_params(),
        )
        .await
        .map_err(report_err)?;
    Ok(rows.iter().map(|row| row.id).collect())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_participant_reply_and_mention(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // user-c replied in t41, is @-mentioned in t42, and is in the @here expansion
    // rows on t43/t44. No ch1 threads match despite user-c being a ch1 member.
    let parent_ids = threads_matching_participant(pool, USER_B, USER_C).await?;
    assert_eq!(parent_ids, vec![T44, T43, T42, T41]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_participant_group_mention(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // user-e's only reply is soft-deleted, so they match only through the @here
    // expansion rows: t43 (root @here) and t44 (reply @here).
    let parent_ids = threads_matching_participant(pool, USER_B, USER_E).await?;
    assert_eq!(parent_ids, vec![T44, T43]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_participant_root_sender(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // user-b rooted every ch4 thread and replied to msg1 in ch1; msg3 doesn't match
    // because channel membership alone doesn't make a participant.
    let parent_ids = threads_matching_participant(pool, USER_B, USER_B).await?;
    assert_eq!(parent_ids, vec![T44, T43, T42, T41, MSG1]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_participant_excludes_departed_users(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // left-user replied in t41 and sits in the @here expansion rows on t43/t44, but
    // they left the channel, so nothing matches.
    let parent_ids = threads_matching_participant(pool, USER_B, LEFT_USER).await?;
    assert!(parent_ids.is_empty());
    Ok(())
}

async fn insert_user_notification(
    pool: &Pool<Postgres>,
    user_id: &str,
    notification_id: Uuid,
    done: bool,
    seen: bool,
) -> anyhow::Result<()> {
    sqlx::query!(
        r#"
        INSERT INTO user_notification (
            user_id, notification_id, created_at, seen_at, state,
            event_item_type, event_item_id, notification_event_type
        )
        SELECT
            $1,
            n.id,
            '2024-01-02 00:00:00'::timestamp,
            CASE WHEN $3::bool THEN '2024-01-02 00:00:00'::timestamp ELSE NULL END,
            CASE WHEN $4::bool THEN 'done'::notification_state
                 WHEN $3 THEN 'seen'::notification_state ELSE 'unseen'::notification_state END,
            n.event_item_type,
            n.event_item_id,
            n.notification_event_type
        FROM notification n
        WHERE n.id = $2
        "#,
        user_id,
        notification_id,
        seen,
        done,
    )
    .execute(pool)
    .await?;

    Ok(())
}

async fn insert_channel_message_notification(
    pool: &Pool<Postgres>,
    user_id: &str,
    channel_id: Uuid,
    message_id: Uuid,
    done: bool,
    seen: bool,
) -> anyhow::Result<()> {
    let notification_id = Uuid::new_v4();
    sqlx::query!(
        r#"
        INSERT INTO notification (
            id,
            notification_event_type,
            event_item_id,
            event_item_type,
            service_sender,
            metadata
        )
        VALUES (
            $1,
            'channel_message_send',
            $2,
            'channel',
            'channels-test',
            jsonb_build_object('messageId', $3::text)
        )
        "#,
        notification_id,
        channel_id.to_string(),
        message_id.to_string(),
    )
    .execute(pool)
    .await?;

    insert_user_notification(pool, user_id, notification_id, done, seen).await
}

async fn insert_channel_thread_notification(
    pool: &Pool<Postgres>,
    user_id: &str,
    channel_id: Uuid,
    thread_id: Uuid,
    done: bool,
    seen: bool,
) -> anyhow::Result<()> {
    let notification_id = Uuid::new_v4();
    sqlx::query!(
        r#"
        INSERT INTO notification (
            id,
            notification_event_type,
            event_item_id,
            event_item_type,
            service_sender,
            metadata,
            secondary_event_item_id,
            secondary_event_item_type
        )
        VALUES (
            $1,
            'channel_reply',
            $2,
            'channel',
            'channels-test',
            '{}'::jsonb,
            $3,
            'channel_message'
        )
        "#,
        notification_id,
        channel_id.to_string(),
        thread_id.to_string(),
    )
    .execute(pool)
    .await?;

    insert_user_notification(pool, user_id, notification_id, done, seen).await
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_notification_done_secondary_entity(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    insert_channel_message_notification(&pool, USER_A, CH1, MSG3, true, false).await?;
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG1, true, false).await?;
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG31, false, false).await?;
    insert_channel_thread_notification(&pool, USER_B, CH1, MSG3, true, false).await?;

    let rows = repo(pool)
        .get_thread_messages(
            thread_rows_request(
                USER_A,
                thread_filter(ChannelThreadLiteral::NotificationState(
                    item_filters::NotificationState::Done,
                )),
                SimpleSortMethod::UpdatedAt,
                50,
            )
            .into_params(),
        )
        .await
        .map_err(report_err)?;

    let parent_ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();
    assert_eq!(parent_ids, vec![MSG1]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_filter_by_notification_seen_secondary_entity(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG3, false, false).await?;
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG1, false, true).await?;
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG31, false, false).await?;

    let rows = repo(pool)
        .get_thread_messages(
            thread_rows_request(
                USER_A,
                thread_filter(ChannelThreadLiteral::NotificationState(
                    item_filters::NotificationState::Seen,
                )),
                SimpleSortMethod::UpdatedAt,
                50,
            )
            .into_params(),
        )
        .await
        .map_err(report_err)?;

    let parent_ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();
    assert_eq!(parent_ids, vec![MSG1]);
    Ok(())
}

#[test]
fn channel_thread_rows_notification_plan_splits_and_keeps_or_on_the_scan() {
    let state = |state| Expr::val(ChannelThreadLiteral::NotificationState(state));
    let participant = Expr::val(ChannelThreadLiteral::Participant(macro_user_id(USER_A)));
    let and_filter = Expr::and(
        Expr::or(
            state(item_filters::NotificationState::Unseen),
            state(item_filters::NotificationState::Seen),
        ),
        participant.clone(),
    );
    let plan = super::classify_channel_thread_notification(&and_filter);
    match plan {
        super::ThreadNotifPlan::Ready {
            residuals, ids_sql, ..
        } => {
            assert_eq!(residuals.len(), 1);
            assert!(ids_sql.contains("UNION"));
            assert!(!ids_sql.contains("INTERSECT"));
        }
        other => panic!("expected a notification-first plan, got {other:?}"),
    }

    let mixed_filter = Expr::or(state(item_filters::NotificationState::Unseen), participant);
    let mixed = super::classify_channel_thread_notification(&mixed_filter);
    assert!(matches!(mixed, super::ThreadNotifPlan::Unsafe));

    let negated_filter = Expr::is_not(state(item_filters::NotificationState::Done));
    let negated = super::classify_channel_thread_notification(&negated_filter);
    assert!(matches!(negated, super::ThreadNotifPlan::Unsafe));
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_notification_and_participant(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG3, false, true).await?;
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG1, true, false).await?;
    insert_channel_thread_notification(&pool, USER_B, CH1, MSG31, false, true).await?;
    let bad_notification_id = Uuid::new_v4();
    sqlx::query(
        r#"
        INSERT INTO notification (
            id, notification_event_type, event_item_id, event_item_type,
            service_sender, metadata, secondary_event_item_id, secondary_event_item_type
        )
        VALUES ($1, 'channel_reply', $2, 'channel', 'channels-test', '{}'::jsonb, 'not-a-uuid', 'channel_message')
        "#,
    )
    .bind(bad_notification_id)
    .bind(CH1.to_string())
    .execute(&pool)
    .await?;
    insert_user_notification(&pool, USER_A, bad_notification_id, true, false).await?;

    let participant = Expr::val(ChannelThreadLiteral::Participant(macro_user_id(USER_A)));
    let parent_ids = thread_ids_matching(
        pool.clone(),
        USER_A,
        Expr::and(
            Expr::or(
                Expr::val(ChannelThreadLiteral::NotificationState(
                    item_filters::NotificationState::Seen,
                )),
                Expr::val(ChannelThreadLiteral::NotificationState(
                    item_filters::NotificationState::Done,
                )),
            ),
            participant.clone(),
        ),
    )
    .await?;
    assert_eq!(parent_ids, vec![MSG3, MSG1]);

    // A notification on the wrong channel does not surface the thread.
    insert_channel_thread_notification(&pool, USER_A, CH2, MSG1, false, false).await?;
    let unseen = thread_ids_matching(
        pool.clone(),
        USER_A,
        Expr::val(ChannelThreadLiteral::NotificationState(
            item_filters::NotificationState::Unseen,
        )),
    )
    .await?;
    assert!(unseen.is_empty());

    let not_done = thread_ids_matching(
        pool.clone(),
        USER_A,
        Expr::is_not(Expr::val(ChannelThreadLiteral::NotificationState(
            item_filters::NotificationState::Done,
        ))),
    )
    .await?;
    assert!(not_done.contains(&MSG3));
    assert!(!not_done.contains(&MSG1));

    let widened = thread_ids_matching(
        pool.clone(),
        USER_A,
        Expr::or(
            Expr::val(ChannelThreadLiteral::NotificationState(
                item_filters::NotificationState::Done,
            )),
            participant,
        ),
    )
    .await?;
    let participating = thread_ids_matching(
        pool,
        USER_A,
        Expr::val(ChannelThreadLiteral::Participant(macro_user_id(USER_A))),
    )
    .await?;
    assert_eq!(widened, participating);
    assert!(widened.contains(&MSG31));
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_thread_rows_apply_cursor(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let first_page = repo
        .get_thread_messages(
            thread_rows_request(USER_A, None, SimpleSortMethod::UpdatedAt, 1).into_params(),
        )
        .await
        .map_err(report_err)?;
    assert_eq!(first_page.len(), 1);
    assert_eq!(first_page[0].id, MSG3);

    let second_page = repo
        .get_thread_messages(
            GetThreadReplyRowsRequest {
                macro_id: macro_user_id(USER_A),
                limit: Some(50),
                query: Query::Cursor(Cursor {
                    id: first_page[0].id,
                    limit: 50,
                    val: CursorVal {
                        sort_type: SimpleSortMethod::UpdatedAt,
                        last_val: first_page[0].updated_at,
                    },
                    filter: None,
                }),
            }
            .into_params(),
        )
        .await
        .map_err(report_err)?;

    let parent_ids = second_page.iter().map(|row| row.id).collect::<Vec<_>>();
    assert_eq!(parent_ids, vec![MSG1, MSG31]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn thread_data_preview_count_limits_replies(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    // msg1 has 4 replies; ask for preview of 2
    let map = repo.get_thread_data(&[MSG1], 2).await?;
    let thread = map.get(&MSG1).expect("thread data for msg1");

    assert_eq!(
        thread.reply_count, 4,
        "reply_count reflects total, not preview"
    );
    assert_eq!(
        thread.preview_replies.len(),
        2,
        "only 2 preview replies returned"
    );
    // Preview should be the 2 oldest replies, in chronological order
    assert_eq!(thread.preview_replies[0].content, "reply 1");
    assert_eq!(thread.preview_replies[1].content, "reply 2");
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn thread_data_latest_reply_at_is_most_recent(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let map = repo.get_thread_data(&[MSG1], 10).await?;
    let thread = map.get(&MSG1).unwrap();

    // reply 4 is at 10:04 — should be the latest
    let last = thread.preview_replies.last().unwrap();
    assert_eq!(thread.latest_reply_at, Some(last.created_at));
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn thread_data_multiple_parents(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let map = repo.get_thread_data(&[MSG1, MSG2], 10).await?;

    assert!(map.contains_key(&MSG1));
    assert!(map.contains_key(&MSG2));
    assert_eq!(map[&MSG1].reply_count, 4);
    assert_eq!(map[&MSG2].reply_count, 1);
    assert_eq!(map[&MSG2].preview_replies[0].content, "reply to deleted");
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn reactions_grouped_by_emoji(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let map = repo.get_reactions_batch(&[MSG1, MSG3]).await?;

    // msg1 has thumbsup (2 users) and tada (1 user), and should always come back in
    // first-reacted-at order (thumbsup before tada) rather than shuffled, since the
    // fixture reacts thumbsup before tada.
    let msg1_reactions = map.get(&MSG1).unwrap();
    assert_eq!(
        msg1_reactions
            .iter()
            .map(|r| r.emoji.as_str())
            .collect::<Vec<_>>(),
        vec!["\u{1f44d}", "\u{1f389}"]
    );
    let thumbsup = msg1_reactions
        .iter()
        .find(|r| r.emoji == "\u{1f44d}")
        .unwrap();
    assert_eq!(thumbsup.users.len(), 2);
    let tada = msg1_reactions
        .iter()
        .find(|r| r.emoji == "\u{1f389}")
        .unwrap();
    assert_eq!(tada.users.len(), 1);

    // msg3 has thumbsup (1 user)
    let msg3_reactions = map.get(&MSG3).unwrap();
    assert_eq!(msg3_reactions.len(), 1);
    assert_eq!(msg3_reactions[0].users.len(), 1);

    // msg2 has no reactions
    assert!(!map.contains_key(&MSG2));
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachments_batch_grouped_by_message(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let map = repo.get_attachments_batch(&[MSG1, MSG2, MSG3]).await?;

    assert_eq!(map[&MSG1].len(), 2);
    assert_eq!(map[&MSG2].len(), 1);
    assert_eq!(map[&MSG3].len(), 1);
    assert_eq!(map[&MSG2][0].id, DELETED_MSG_ATTACHMENT);
    Ok(())
}

// -- get_channel_attachments -----------------------------------------------

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_attachments_cursor_pagination(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    // ch1 has 3 attachments total (a001, a002 on msg1, a003 on msg3)
    let page1 = repo
        .get_channel_attachments(CH1, &Query::Sort(CreatedAt, ()), 2, None)
        .await?;
    assert_eq!(page1.len(), 2, "limit respected");

    // Use last item as cursor for next page
    let last = &page1[1];
    let cursor = Query::Cursor(Cursor {
        id: last.id,
        limit: 2,
        val: CursorVal {
            sort_type: CreatedAt,
            last_val: last.created_at,
        },
        filter: (),
    });
    let page2 = repo.get_channel_attachments(CH1, &cursor, 2, None).await?;
    assert_eq!(page2.len(), 1, "remaining attachment");

    // No overlap between pages
    let p1_ids: Vec<Uuid> = page1.iter().map(|a| a.id).collect();
    let p2_ids: Vec<Uuid> = page2.iter().map(|a| a.id).collect();
    assert!(p1_ids.iter().all(|id| !p2_ids.contains(id)));
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_attachments_include_dimensions(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let all = repo
        .get_channel_attachments(CH1, &Query::Sort(CreatedAt, ()), 50, None)
        .await?;

    let img = all.iter().find(|a| a.entity_type == "image").unwrap();
    assert_eq!(img.width, Some(800));
    assert_eq!(img.height, Some(600));

    let doc = all.iter().find(|a| a.entity_id == "doc-1").unwrap();
    assert_eq!(doc.width, None);
    assert_eq!(doc.height, None);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_attachments_exclude_deleted_messages(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let all = repo
        .get_channel_attachments(CH1, &Query::Sort(CreatedAt, ()), 50, None)
        .await?;

    let ids: Vec<Uuid> = all.iter().map(|a| a.id).collect();
    assert_eq!(
        ids.len(),
        3,
        "only attachments from non-deleted messages are returned"
    );
    assert!(!ids.contains(&DELETED_MSG_ATTACHMENT));
    assert!(all.iter().all(|a| a.message_id != MSG2));
    Ok(())
}

// -- get_channel_participants ----------------------------------------------

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn participants_excludes_left_users(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let participants = repo.get_channel_participants(CH1).await?;

    let user_ids: Vec<&str> = participants.iter().map(|p| p.user_id.as_str()).collect();
    assert_eq!(participants.len(), 3);
    assert!(!user_ids.contains(&"macro|left-user@test.com"));
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn participants_roles_parsed_correctly(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let participants = repo.get_channel_participants(CH1).await?;

    let owner = participants
        .iter()
        .find(|p| p.user_id == "macro|user-a@test.com")
        .unwrap();
    assert_eq!(owner.role, ParticipantRole::Owner);

    let admin = participants
        .iter()
        .find(|p| p.user_id == "macro|user-b@test.com")
        .unwrap();
    assert_eq!(admin.role, ParticipantRole::Admin);

    let member = participants
        .iter()
        .find(|p| p.user_id == "macro|user-c@test.com")
        .unwrap();
    assert_eq!(member.role, ParticipantRole::Member);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_participant_readers_handle_bot_principals(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // An unnamed private channel resolves its display name from its
    // participants; bot participants contribute their bot name (never their
    // raw `bot|<uuid>` principal) and must not fail the call.
    let channel_id = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c31);
    let bot_uuid = Uuid::from_u128(0x00000000_0000_0000_0000_0000_b0b0);
    sqlx::query(
        "INSERT INTO comms_channels (id, name, channel_type, owner_id, created_at, updated_at)
         VALUES ($1, NULL, 'private', $2, now(), now())",
    )
    .bind(channel_id)
    .bind(USER_A)
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO bots (id, kind, owner_user_id, name, handle, created_by)
         VALUES ($1, 'owned', $2, 'Deploy Bot', 'deploybot', $2)",
    )
    .bind(bot_uuid)
    .bind(USER_A)
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO comms_channel_participants (channel_id, user_id, role) VALUES
         ($1, $2, 'owner'),
         ($1, $3, 'member'),
         ($1, $4, 'member')",
    )
    .bind(channel_id)
    .bind(USER_A)
    .bind(USER_B)
    .bind(format!("bot|{bot_uuid}"))
    .execute(&pool)
    .await?;

    let repo = repo(pool);
    let metadata = repo
        .get_channel_metadata(channel_id, MacroUserIdStr::try_from(USER_A.to_string())?)
        .await?;
    let participants = repo.get_participants(channel_id).await?;

    assert_eq!(metadata.channel_type, ChannelType::Private);
    assert!(
        !metadata.channel_name.contains("bot|"),
        "raw bot principals must not appear in the channel display name: {}",
        metadata.channel_name
    );
    assert!(
        metadata.channel_name.contains("user-b"),
        "user participants should appear in the channel display name: {}",
        metadata.channel_name
    );
    assert!(
        metadata.channel_name.contains("Deploy Bot"),
        "bot participants should appear by bot name in the channel display name: {}",
        metadata.channel_name
    );
    assert!(
        participants
            .iter()
            .any(|participant| participant.user_id == format!("bot|{bot_uuid}")),
        "the mutation-time participant snapshot must retain installed bots"
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn thread_participants_exclude_departed_senders(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    // ch3 thread parent (msg id 0x..31) was authored by an active participant,
    // while its only reply was authored by a participant who has since left.
    let parent = Uuid::from_u128(0x00000000_0000_0000_0000_000000000031);
    let participants = repo
        .get_thread_participants(ThreadId::from_uuid(parent))
        .await?;

    let ids: Vec<&str> = participants.iter().map(|p| p.as_ref()).collect();
    assert!(
        ids.contains(&USER_A),
        "active thread participant should be included"
    );
    assert!(
        !ids.contains(&LEFT_USER),
        "departed sender must not be treated as a thread participant"
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn thread_participants_exclude_deleted_messages(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    // t41: user-b rooted the thread and user-c replied. user-e only appears in
    // soft-deleted replies: one they authored, and one from user-b that
    // @-mentioned them (whose mention row still exists).
    let participants = repo
        .get_thread_participants(ThreadId::from_uuid(T41))
        .await?;

    let ids: Vec<&str> = participants.iter().map(|p| p.as_ref()).collect();
    assert!(
        ids.contains(&USER_B),
        "thread root sender should be included"
    );
    assert!(
        ids.contains(&USER_C),
        "active reply sender should be included"
    );
    assert!(
        !ids.contains(&USER_E),
        "a user who only sent, or was only mentioned in, deleted replies must not be a thread participant"
    );
    assert!(
        !ids.contains(&LEFT_USER),
        "departed sender must not be treated as a thread participant"
    );
    Ok(())
}

// -- resolve_top_level_parent -------------------------------------------------

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels_repo"))
)]
async fn batch_preview_returns_existing_public_channel(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let rows = repo(pool)
        .batch_get_channel_previews(&[CH1.to_string()], USER_A, None)
        .await?;

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].info.id, CH1);
    assert!(rows[0].has_access);
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels_repo"))
)]
async fn batch_preview_access_follows_channel_roles(pool: Pool<Postgres>) -> anyhow::Result<()> {
    const PRIVATE: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c92);
    const DM: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_000000000c93);
    for (id, channel_type) in [(PRIVATE, "private"), (DM, "direct_message")] {
        sqlx::query(
            "INSERT INTO comms_channels (id, name, channel_type, owner_id, created_at, updated_at)
             VALUES ($1, NULL, $2::comms_channel_type, $3, now(), now())",
        )
        .bind(id)
        .bind(channel_type)
        .bind(USER_A)
        .execute(&pool)
        .await?;
        sqlx::query(
            "INSERT INTO comms_channel_participants (channel_id, user_id, role, joined_at)
             VALUES ($1, $2, 'owner', now())",
        )
        .bind(id)
        .bind(USER_A)
        .execute(&pool)
        .await?;
    }
    let repo = repo(pool);
    let access = |rows: Vec<ChannelPreviewRow>| {
        rows.into_iter()
            .map(|row| (row.info.id, row.has_access))
            .collect::<std::collections::HashMap<_, _>>()
    };
    let ids = [
        CH1.to_string(),
        PRIVATE.to_string(),
        DM.to_string(),
        TEAM_B_AUTO.to_string(),
        TEAM_A_AUTO_LEFT.to_string(),
    ];

    // Participants see their private channel and DM.
    let owner = access(repo.batch_get_channel_previews(&ids, USER_A, None).await?);
    assert_eq!(owner[&PRIVATE], true);
    assert_eq!(owner[&DM], true);

    // An outsider sees only the public channel.
    let outsider = access(repo.batch_get_channel_previews(&ids, USER_C, None).await?);
    assert_eq!(outsider[&CH1], true);
    assert_eq!(outsider[&PRIVATE], false);
    assert_eq!(outsider[&DM], false);
    assert_eq!(outsider[&TEAM_B_AUTO], false);
    assert_eq!(outsider[&TEAM_A_AUTO_LEFT], false);

    // A team member who never joined (or left) a team channel still views it.
    let team_b = access(
        repo.batch_get_channel_previews(&ids, NON_MEMBER, None)
            .await?,
    );
    assert_eq!(team_b[&TEAM_B_AUTO], true);
    assert_eq!(team_b[&TEAM_A_AUTO_LEFT], false);
    let team_a = access(
        repo.batch_get_channel_previews(&ids, LEFT_USER, None)
            .await?,
    );
    assert_eq!(team_a[&TEAM_A_AUTO_LEFT], true);
    assert_eq!(team_a[&PRIVATE], false);
    Ok(())
}

fn mention_opts(
    source_id: &str,
    entity_type: &str,
    entity_id: &str,
    user_id: Option<&str>,
) -> CreateEntityMentionOptions {
    CreateEntityMentionOptions {
        id: None,
        source_entity_type: "document".to_string(),
        source_entity_id: source_id.to_string(),
        entity_type: entity_type.to_string(),
        entity_id: entity_id.to_string(),
        user_id: user_id.map(str::to_string),
    }
}

fn created(insert: EntityMentionInsert) -> EntityMention {
    match insert {
        EntityMentionInsert::Created(mention) => mention,
        EntityMentionInsert::Existing(mention) => {
            panic!("expected a new mention, found {}", mention.id)
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_entity_mention_persists_row(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let mention = created(
        repo.create_entity_mention(mention_opts("doc-1", "user", "user-x", Some(USER_A)))
            .await?,
    );

    assert_eq!(mention.source_entity_type, "document");
    assert_eq!(mention.source_entity_id, "doc-1");
    assert_eq!(mention.entity_type, "user");
    assert_eq!(mention.entity_id, "user-x");
    assert_eq!(mention.user_id.as_deref(), Some(USER_A));

    let fetched = repo
        .get_entity_mention_by_id(mention.id)
        .await?
        .expect("mention should exist");
    assert_eq!(fetched.id, mention.id);
    assert_eq!(fetched.source_entity_id, "doc-1");
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_entity_mention_allows_duplicates(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let opts = mention_opts("doc-2", "user", "user-y", None);

    let first = created(repo.create_entity_mention(opts.clone()).await?);
    let second = created(repo.create_entity_mention(opts).await?);
    assert_ne!(first.id, second.id);

    let count = sqlx::query_scalar!(
        r#"
        SELECT COUNT(*) AS "count!"
        FROM comms_entity_mentions
        WHERE source_entity_id = $1 AND entity_id = $2
        "#,
        "doc-2",
        "user-y",
    )
    .fetch_one(&repo.pool)
    .await?;
    assert_eq!(count, 2);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_entity_mention_keeps_a_caller_chosen_id(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    let id = Uuid::now_v7();
    let opts = CreateEntityMentionOptions {
        id: Some(id),
        ..mention_opts("doc-4", "user", "user-v", Some(USER_A))
    };

    let mention = created(repo.create_entity_mention(opts.clone()).await?);
    assert_eq!(mention.id, id);

    // Sending the same id again writes nothing and returns the stored row.
    let retried = repo
        .create_entity_mention(CreateEntityMentionOptions {
            entity_id: "user-other".to_string(),
            ..opts
        })
        .await?;
    let EntityMentionInsert::Existing(existing) = retried else {
        panic!("a taken id must not write a second mention");
    };
    assert_eq!(existing.id, id);
    assert_eq!(existing.entity_id, "user-v");

    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM comms_entity_mentions WHERE source_entity_id = $1"#,
        "doc-4",
    )
    .fetch_one(&repo.pool)
    .await?;
    assert_eq!(count, 1);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn get_entity_mention_by_id_returns_none_when_missing(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    assert!(
        repo.get_entity_mention_by_id(Uuid::new_v4())
            .await?
            .is_none()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delete_entity_mention_by_id_removes_only_targeted_row(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    let target = created(
        repo.create_entity_mention(mention_opts("doc-3", "user", "user-z", None))
            .await?,
    );
    let other = created(
        repo.create_entity_mention(mention_opts("doc-3", "user", "user-w", None))
            .await?,
    );

    let deleted = repo
        .delete_entity_mention_by_id(target.id)
        .await?
        .expect("deleted row should be returned");
    assert_eq!(deleted.id, target.id);
    assert!(repo.get_entity_mention_by_id(target.id).await?.is_none());
    assert!(repo.get_entity_mention_by_id(other.id).await?.is_some());
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delete_entity_mention_by_id_returns_none_when_missing(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    assert!(
        repo.delete_entity_mention_by_id(Uuid::new_v4())
            .await?
            .is_none()
    );
    Ok(())
}

// --- get_attachment_references ---
//
// These cover the four source paths (direct attachment, message mention, comment
// on a non-channel parent, generic mention), participation gating,
// deleted-message exclusion, and the merged sort.

fn channel_refs(
    refs: &[AttachmentEntityReference],
) -> Vec<&channels_core::models::AttachmentChannelReference> {
    refs.iter()
        .filter_map(|r| match r {
            AttachmentEntityReference::Channel(c) => Some(c),
            AttachmentEntityReference::Comment(_) | AttachmentEntityReference::Generic(_) => None,
        })
        .collect()
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_returns_channel_reference_for_participant(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let refs = repo(pool)
        .get_attachment_references("document", "doc-1", USER_A)
        .await?;

    assert_eq!(refs.len(), 1);
    let channel = channel_refs(&refs);
    assert_eq!(channel.len(), 1);
    assert_eq!(channel[0].channel_id, CH1);
    assert_eq!(channel[0].message_id, MSG1);
    assert_eq!(channel[0].message_content, "first message");
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("channels_repo"))
)]
async fn batch_preview_omits_missing_channels(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool);
    let missing = Uuid::from_u128(0x00000000_0000_0000_0000_0000000099ff);
    let rows = repo
        .batch_get_channel_previews(
            &[CH1.to_string(), missing.to_string(), "not-a-uuid".into()],
            USER_A,
            None,
        )
        .await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].info.id, CH1);
    // UUID parsing must not make noncanonical strings resolve differently.
    assert!(
        repo.batch_get_channel_previews(&[CH1.simple().to_string()], USER_A, None)
            .await?
            .is_empty()
    );
    let mut large_request: Vec<_> = (0..501)
        .map(|i| Uuid::from_u128(0x100 + i).to_string())
        .collect();
    large_request.insert(0, CH1.to_string());
    large_request.push(CH1.to_string());
    let rows = repo
        .batch_get_channel_previews(&large_request, USER_A, None)
        .await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].info.id, CH1);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_hidden_from_non_and_former_participants(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);

    // user never in the channel
    let refs = repo
        .get_attachment_references("document", "doc-1", NON_MEMBER)
        .await?;
    assert!(refs.is_empty());

    // user who left the channel (left_at IS NOT NULL)
    let refs = repo
        .get_attachment_references("document", "doc-1", LEFT_USER)
        .await?;
    assert!(refs.is_empty());
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_excludes_deleted_message(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // img-deleted is attached to msg2, which is soft-deleted.
    let refs = repo(pool)
        .get_attachment_references("image", "img-deleted", USER_A)
        .await?;
    assert!(refs.is_empty());
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_returns_message_mention(pool: Pool<Postgres>) -> anyhow::Result<()> {
    // doc-mention is mentioned inside msg3 (source_entity_type = 'message').
    let refs = repo(pool)
        .get_attachment_references("document", "doc-mention", USER_A)
        .await?;

    assert_eq!(refs.len(), 1);
    let channel = channel_refs(&refs);
    assert_eq!(channel.len(), 1);
    assert_eq!(channel[0].channel_id, CH1);
    assert_eq!(channel[0].message_id, MSG3);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_returns_generic_reference(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // doc-generic is mentioned by a non-message source; generic refs are not gated
    // by channel participation, so any user resolves them.
    let refs = repo(pool)
        .get_attachment_references("document", "doc-generic", NON_MEMBER)
        .await?;

    assert_eq!(refs.len(), 1);
    let AttachmentEntityReference::Generic(generic) = &refs[0] else {
        anyhow::bail!("expected a generic reference");
    };
    assert_eq!(generic.source_entity_type, "doc");
    assert_eq!(generic.source_entity_id, "src-doc");
    assert_eq!(generic.entity_id, "doc-generic");
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_collapse_repeat_mentions_from_one_source(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // src-doc already mentions doc-generic at 2024-01-03; a second mention of the
    // same pair must not surface as a second reference.
    sqlx::query!(
        r#"
        INSERT INTO comms_entity_mentions
            (id, source_entity_type, source_entity_id, entity_type, entity_id, user_id, created_at)
        VALUES
            ('00000000-0000-0000-0000-00000000e0a1'::uuid, 'doc', 'src-doc',
             'document', 'doc-generic', 'macro|user-a@test.com', '2024-01-05 00:00:00+00')
        "#,
    )
    .execute(&pool)
    .await?;

    let refs = repo(pool)
        .get_attachment_references("document", "doc-generic", NON_MEMBER)
        .await?;

    assert_eq!(refs.len(), 1);
    let AttachmentEntityReference::Generic(generic) = &refs[0] else {
        anyhow::bail!("expected a generic reference");
    };
    assert_eq!(generic.source_entity_id, "src-doc");
    assert_eq!(generic.created_at.to_rfc3339(), "2024-01-05T00:00:00+00:00");
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_collapse_alias_typed_mentions_from_one_source(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // The same email thread recorded once as `thread` and once as `email` — both
    // match the thread lookup aliases, and both come from one source.
    sqlx::query!(
        r#"
        INSERT INTO comms_entity_mentions
            (id, source_entity_type, source_entity_id, entity_type, entity_id, user_id, created_at)
        VALUES
            ('00000000-0000-0000-0000-00000000e0b1'::uuid, 'document', 'task-1',
             'thread', 'thread-9', 'macro|user-a@test.com', '2024-01-05 00:00:00+00'),
            ('00000000-0000-0000-0000-00000000e0b2'::uuid, 'document', 'task-1',
             'email', 'thread-9', 'macro|user-a@test.com', '2024-01-06 00:00:00+00')
        "#,
    )
    .execute(&pool)
    .await?;

    let refs = repo(pool)
        .get_attachment_references("email", "thread-9", NON_MEMBER)
        .await?;

    assert_eq!(refs.len(), 1);
    let AttachmentEntityReference::Generic(generic) = &refs[0] else {
        anyhow::bail!("expected a generic reference");
    };
    assert_eq!(generic.source_entity_id, "task-1");
    assert_eq!(generic.created_at.to_rfc3339(), "2024-01-06T00:00:00+00:00");
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_merges_channel_and_generic_newest_first(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // doc-2 has a direct attachment on msg3 (12:00) and a newer generic mention
    // (2024-01-04); the merged result must be sorted newest-first.
    let refs = repo(pool)
        .get_attachment_references("document", "doc-2", USER_A)
        .await?;

    assert_eq!(refs.len(), 2);
    assert!(
        matches!(refs[0], AttachmentEntityReference::Generic(_)),
        "newer generic reference should come first"
    );
    assert!(
        matches!(refs[1], AttachmentEntityReference::Channel(_)),
        "older channel reference should come second"
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_treats_email_alias_as_thread(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // Share-menu attachments historically stored entity_type = 'email'.
    // Referencium queries 'thread', so the lookup must accept both.
    sqlx::query(
        r#"
        INSERT INTO comms_attachments (id, message_id, entity_type, entity_id, width, height, created_at)
        VALUES (
            '00000000-0000-0000-0000-00000000a0e1',
            '00000000-0000-0000-0000-000000000001',
            'email',
            'email-share-1',
            NULL,
            NULL,
            '2024-01-01 10:05:00+00'
        )
        "#,
    )
    .execute(&pool)
    .await?;

    let repo = repo(pool);
    let by_thread = repo
        .get_attachment_references("thread", "email-share-1", USER_A)
        .await?;
    let by_email = repo
        .get_attachment_references("email", "email-share-1", USER_A)
        .await?;

    assert_eq!(channel_refs(&by_thread).len(), 1);
    assert_eq!(channel_refs(&by_email).len(), 1);
    assert_eq!(channel_refs(&by_thread)[0].message_id, MSG1);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn attachment_references_returns_comments_on_every_parent(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // doc-comment is mentioned in an initiative comment (10:00), attached in a
    // document comment (11:00), and mentioned in a deleted initiative reply.
    // Comment rows are not gated by channel participation: the service
    // authorizes them by parent, so the repo returns them to any viewer.
    let refs = repo(pool)
        .get_attachment_references("document", "doc-comment", NON_MEMBER)
        .await?;

    assert_eq!(refs.len(), 2);
    let AttachmentEntityReference::Comment(document_comment) = &refs[0] else {
        anyhow::bail!("expected the newer document comment first");
    };
    assert_eq!(document_comment.parent_entity_type, "document");
    assert_eq!(document_comment.parent_entity_id, "doc-parent");
    assert_eq!(document_comment.message_id, COMMENT_ON_DOCUMENT);
    assert_eq!(document_comment.sender_id, USER_B);
    let AttachmentEntityReference::Comment(initiative_comment) = &refs[1] else {
        anyhow::bail!("expected the initiative comment second");
    };
    assert_eq!(initiative_comment.parent_entity_type, "initiative");
    assert_eq!(
        initiative_comment.parent_entity_id,
        INITIATIVE_A.to_string()
    );
    assert_eq!(initiative_comment.message_id, COMMENT_ON_INITIATIVE);
    assert_eq!(initiative_comment.thread_id, None);
    assert_eq!(
        initiative_comment.message_content,
        "see <m-document-mention>doc-comment</m-document-mention>"
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn bot_profiles_includes_soft_deleted_bots(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let active = Uuid::new_v4();
    let deleted = Uuid::new_v4();
    sqlx::query(
        r#"
        INSERT INTO bots (id, kind, owner_user_id, name, handle, avatar_url, deleted_at)
        VALUES
            ($1, 'owned', $3, 'Active Bot', 'active-bot', 'https://example.com/a.png', NULL),
            ($2, 'owned', $3, 'Deleted Bot', 'deleted-bot', NULL, now())
        "#,
    )
    .bind(active)
    .bind(deleted)
    .bind(USER_A)
    .execute(&pool)
    .await?;

    let missing = BotId::new_from_uuid(Uuid::new_v4());
    let profiles = repo(pool)
        .get_bot_profiles(&[
            BotId::new_from_uuid(active),
            BotId::new_from_uuid(deleted),
            missing,
        ])
        .await?;

    assert_eq!(profiles.len(), 2);
    assert_eq!(
        profiles.get(&BotId::new_from_uuid(active)),
        Some(&BotSenderProfile {
            name: "Active Bot".to_string(),
            avatar_url: Some("https://example.com/a.png".to_string()),
        })
    );
    assert_eq!(
        profiles.get(&BotId::new_from_uuid(deleted)),
        Some(&BotSenderProfile {
            name: "Deleted Bot".to_string(),
            avatar_url: None,
        })
    );
    assert!(!profiles.contains_key(&missing));
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delete_channel_cascades_contacts_backfill_outbox_rows(pool: Pool<Postgres>) {
    let repo = repo(pool.clone());
    let created = repo
        .create_channel(
            macro_user_id(USER_A),
            None,
            CreateChannelRequest {
                name: Some("delete-with-outbox".to_string()),
                channel_type: CreateChannelType::Private,
                team_id: None,
                auto_join_team: false,
                participants: HashSet::new(),
            },
        )
        .await
        .unwrap();

    sqlx::query!(
        "INSERT INTO contacts_backfill_outbox (comms_channel_id, user_ids) \
         VALUES ($1, '[\"macro|user-a@test.com\"]'::jsonb)",
        created.id,
    )
    .execute(&pool)
    .await
    .unwrap();

    repo.delete_channel(created.id)
        .await
        .expect("channel delete must succeed when contacts_backfill_outbox references the channel");

    let channel_count = sqlx::query_scalar!(
        "SELECT count(*) FROM comms_channels WHERE id = $1",
        created.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .unwrap();
    assert_eq!(channel_count, 0);

    let outbox_count = sqlx::query_scalar!(
        "SELECT count(*) FROM contacts_backfill_outbox WHERE comms_channel_id = $1",
        created.id,
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .unwrap();
    assert_eq!(outbox_count, 0);
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn channel_picture_round_trips_through_batched_previews(pool: Pool<Postgres>) {
    let repo = repo(pool);
    assert!(!repo.set_channel_picture(CH1, None).await.unwrap());
    for picture in [Some(Uuid::new_v4()), Some(Uuid::new_v4()), None] {
        let (first, concurrent) = tokio::join!(
            repo.set_channel_picture(CH1, picture),
            repo.set_channel_picture(CH1, picture),
        );
        assert_ne!(first.unwrap(), concurrent.unwrap());
        assert!(!repo.set_channel_picture(CH1, picture).await.unwrap());
        let previews = repo
            .batch_get_channel_previews(&[CH1.to_string()], USER_A, None)
            .await
            .unwrap();
        assert_eq!(previews.len(), 1);
        assert_eq!(previews[0].profile_picture_id, picture);
        assert!(previews[0].has_access);
    }
}

/// Home's unread presence filter: `done = false`, a scope literal, `seen = false`.
fn home_unread<T>(
    state: impl Fn(item_filters::NotificationState) -> Expr<T>,
    scope: Expr<T>,
) -> Expr<T> {
    use item_filters::NotificationState::{Seen, Unseen};
    Expr::and(
        Expr::and(Expr::or(state(Unseen), state(Seen)), scope),
        state(Unseen),
    )
}

fn assert_same(actual: Expr<ChannelLiteral>, expected: Expr<ChannelLiteral>) {
    assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
}

#[test]
fn implied_notification_conjuncts_are_dropped() {
    use item_filters::NotificationState::{Done, Seen, Unseen};
    let state_of = super::channel_literal_state;
    let participant = Expr::val(ChannelLiteral::IsParticipant(true));

    assert_same(
        super::drop_implied_notification_conjuncts(
            &home_unread(channel_state, participant.clone()),
            state_of,
        ),
        Expr::and(participant.clone(), channel_state(Unseen)),
    );
    // Two states on one chain can be witnessed by different notifications.
    let both = Expr::and(channel_state(Unseen), channel_state(Seen));
    assert_same(
        super::drop_implied_notification_conjuncts(&both, state_of),
        both,
    );
    let repeated = Expr::and(channel_state(Done), channel_state(Done));
    assert_same(
        super::drop_implied_notification_conjuncts(&repeated, state_of),
        channel_state(Done),
    );
    let negated = Expr::and(
        Expr::is_not(channel_state(Done)),
        Expr::or(channel_state(Unseen), channel_state(Seen)),
    );
    assert_same(
        super::drop_implied_notification_conjuncts(&negated, state_of),
        negated,
    );
    let mixed = Expr::and(
        Expr::or(channel_state(Unseen), participant.clone()),
        channel_state(Unseen),
    );
    assert_same(
        super::drop_implied_notification_conjuncts(&mixed, state_of),
        mixed,
    );
}

#[test]
fn home_unread_channel_list_reads_notifications_once() {
    let filter = home_unread(
        channel_state,
        Expr::val(ChannelLiteral::IsParticipant(true)),
    );
    let builder = super::build_channel_list_query(&Some(Arc::new(filter)));
    let sql = builder.sql().to_owned();
    assert_eq!(sql.matches("FROM user_notification").count(), 1, "{sql}");
    assert!(!sql.contains("JOIN notification"), "{sql}");
    assert!(!sql.contains("team_user"), "{sql}");
}

#[test]
fn home_unread_thread_feed_reads_notifications_once() {
    let state = |state| Expr::val(ChannelThreadLiteral::NotificationState(state));
    let filter = home_unread(
        state,
        Expr::val(ChannelThreadLiteral::Participant(macro_user_id(USER_A))),
    );
    let params = thread_rows_request(
        USER_A,
        Some(Arc::new(filter)),
        SimpleSortMethod::UpdatedAt,
        50,
    )
    .into_params();
    let sql = super::build_channel_thread_rows_query(&params)
        .sql()
        .to_owned();
    assert_eq!(sql.matches("FROM user_notification").count(), 1, "{sql}");
    assert!(!sql.contains("INTERSECT"), "{sql}");
    assert!(!sql.contains("UNION"), "{sql}");
    // Matches idx_user_notification_channel_threads' predicate.
    assert!(
        sql.contains("un.notification_event_type <> 'channel_message_send'"),
        "{sql}"
    );
    assert!(!sql.contains("tm.id = m.id OR"), "{sql}");
    assert!(
        sql.contains("ON c.id = m.channel_message_parent_id"),
        "{sql}"
    );
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn home_unread_channel_list_matches_unseen_participant_channels(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use item_filters::NotificationState::Unseen;

    seed_channel_list_notifications(&pool).await?;
    let repo = repo(pool);
    let participant = || Expr::val(ChannelLiteral::IsParticipant(true));

    // c13 has a seen and an unseen notification; c11's is unseen; left-user
    // left c12, and c21's unseen one is soft-deleted.
    let home =
        channel_ids_matching(&repo, LEFT_USER, home_unread(channel_state, participant())).await;
    assert_eq!(home, HashSet::from([TEAM_A_AUTO_ACTIVE, TEAM_A_MANUAL]));
    assert_eq!(
        home,
        channel_ids_matching(
            &repo,
            LEFT_USER,
            Expr::and(channel_state(Unseen), participant())
        )
        .await
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("channels_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn home_unread_thread_feed_matches_unseen_participant_threads(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG3, false, false).await?;
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG1, false, true).await?;
    insert_channel_thread_notification(&pool, USER_A, CH1, MSG31, true, false).await?;
    insert_channel_thread_notification(&pool, USER_B, CH1, MSG1, false, false).await?;

    let state = |state| Expr::val(ChannelThreadLiteral::NotificationState(state));
    let participant = || Expr::val(ChannelThreadLiteral::Participant(macro_user_id(USER_A)));
    let home = thread_ids_matching(pool.clone(), USER_A, home_unread(state, participant())).await?;
    assert_eq!(home, vec![MSG3]);
    assert_eq!(
        home,
        thread_ids_matching(
            pool,
            USER_A,
            Expr::and(
                state(item_filters::NotificationState::Unseen),
                participant()
            ),
        )
        .await?
    );
    Ok(())
}

/// Frecency is not requested by the walk below.
struct NoFrecency;

impl frecency_core::ports::AggregateFrecencyStorage for NoFrecency {
    type Err = anyhow::Error;

    async fn get_top_entities(
        &self,
        _req: frecency_core::models::FrecencyPageRequest<'_>,
    ) -> Result<Vec<frecency_core::models::AggregateFrecency>, Self::Err> {
        Ok(Vec::new())
    }

    async fn set_aggregate(
        &self,
        _frecency: frecency_core::models::AggregateFrecency,
    ) -> Result<(), Self::Err> {
        Ok(())
    }

    async fn get_aggregate_for_user_entities<'a>(
        &self,
        _user_id: MacroUserIdStr<'a>,
        _entities: &'a [entity_kind::Entity<'a>],
    ) -> Result<Vec<frecency_core::models::AggregateFrecency>, Self::Err> {
        Ok(Vec::new())
    }
}

/// The id and viewed time `channel_list_activity_walk.sql` gives its `i`th
/// channel.
fn walk_channel(i: u32) -> (Uuid, DateTime<Utc>) {
    let viewed_at: DateTime<Utc> = "2026-01-01T00:00:00Z".parse().unwrap();
    (
        Uuid::from_u128(0xd000 + u128::from(i)),
        viewed_at + chrono::Duration::minutes(i64::from(i)),
    )
}

#[sqlx::test(
    fixtures(
        path = "../../../fixtures",
        scripts("channels_repo", "channel_list_activity_walk")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_viewed_updated_walk_returns_every_channel_with_its_own_activity(pool: Pool<Postgres>) {
    use channels_core::list_service::ChannelListServiceImpl;
    use channels_core::models::ChannelWithLatest;
    use channels_core::ports::ChannelListService;
    use pagination_types::SortOn;

    let service = ChannelListServiceImpl::new(repo(pool.clone()), repo(pool.clone()), NoFrecency);
    let request = |limit: u32, query| GetChannelsRequest {
        macro_id: macro_user_id(USER_A),
        limit: Some(limit),
        include_frecency: false,
        query,
    };
    let sort = SimpleSortMethod::ViewedUpdated;
    let everything = service
        .get_channels(request(500, Query::Sort(sort, None)))
        .await
        .unwrap();
    assert!(everything.len() > 130, "the fixture adds 130 channels");

    // Page as Soup and REST do: each cursor comes from the last channel's
    // sort value as the service filled it in.
    let mut walked: Vec<ChannelWithLatest> = Vec::new();
    let mut query = Query::Sort(sort, None);
    loop {
        let page = service.get_channels(request(10, query)).await.unwrap();
        let Some(last) = page.last() else {
            break;
        };
        query = Query::Cursor(Cursor {
            id: last.channel.channel.id,
            limit: 10,
            val: ChannelWithLatest::sort_on(sort)(last),
            filter: None,
        });
        walked.extend(page);
        assert!(
            walked.len() <= everything.len(),
            "the walk repeated a channel"
        );
    }

    let ids = |channels: &[ChannelWithLatest]| {
        channels
            .iter()
            .map(|channel| channel.channel.channel.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&walked), ids(&everything));
    let viewed: HashMap<Uuid, Option<DateTime<Utc>>> = walked
        .iter()
        .map(|channel| (channel.channel.channel.id, channel.viewed_at))
        .collect();
    for i in 1..=130 {
        let (id, viewed_at) = walk_channel(i);
        assert_eq!(viewed[&id], Some(viewed_at), "channel {i}'s viewed time");
    }
}

/// Walks user-a's channels ten a page as Soup does and, once the first page
/// is read, gives walk channel 1 (on no first page) activity and a view as
/// another device would. Whether the walk still returned it.
async fn walk_returns_channel_moved_mid_walk(
    pool: &Pool<Postgres>,
    sort: SimpleSortMethod,
) -> bool {
    use channels_core::list_service::ChannelListServiceImpl;
    use channels_core::models::ChannelWithLatest;
    use channels_core::ports::ChannelListService;
    use pagination_types::SortOn;

    let service = ChannelListServiceImpl::new(repo(pool.clone()), repo(pool.clone()), NoFrecency);
    let (moved, _) = walk_channel(1);
    let mut walked = HashSet::new();
    let mut query = Query::Sort(sort, None);
    loop {
        let page = service
            .get_channels(GetChannelsRequest {
                macro_id: macro_user_id(USER_A),
                limit: Some(10),
                include_frecency: false,
                query,
            })
            .await
            .unwrap();
        let Some(last) = page.last() else {
            break;
        };
        query = Query::Cursor(Cursor {
            id: last.channel.channel.id,
            limit: 10,
            val: ChannelWithLatest::sort_on(sort)(last),
            filter: None,
        });
        let first_page = walked.is_empty();
        walked.extend(page.iter().map(|channel| channel.channel.channel.id));
        if first_page {
            assert!(
                !walked.contains(&moved),
                "walk channel 1 is on a later page"
            );
            sqlx::query!(
                "UPDATE comms_channels SET updated_at = now() WHERE id = $1",
                moved
            )
            .execute(pool)
            .await
            .unwrap();
            sqlx::query!(
                "UPDATE comms_activity SET viewed_at = now() WHERE channel_id = $1",
                moved
            )
            .execute(pool)
            .await
            .unwrap();
        }
    }
    walked.contains(&moved)
}

#[sqlx::test(
    fixtures(
        path = "../../../fixtures",
        scripts("channels_repo", "channel_list_activity_walk")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_created_at_walk_returns_a_channel_that_moves_during_it(pool: Pool<Postgres>) {
    // The web channel directory lane pages this way.
    assert!(walk_returns_channel_moved_mid_walk(&pool, SimpleSortMethod::CreatedAt).await);
}

#[sqlx::test(
    fixtures(
        path = "../../../fixtures",
        scripts("channels_repo", "channel_list_activity_walk")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_viewed_updated_walk_skips_a_channel_that_moves_during_it(pool: Pool<Postgres>) {
    // Why the lane does not page by viewed or updated time.
    assert!(!walk_returns_channel_moved_mid_walk(&pool, SimpleSortMethod::ViewedUpdated).await);
}
