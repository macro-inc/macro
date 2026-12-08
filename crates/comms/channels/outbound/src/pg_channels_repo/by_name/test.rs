use std::{collections::HashMap, sync::Arc};

use channels_core::{
    list_service::ChannelListServiceImpl,
    models::{
        ChannelNameOrder, ChannelNamePosition, ChannelWithLatest, GetChannelsByNameRequest,
        GetChannelsRequest,
    },
    ports::ChannelListService,
};
use filter_ast::Expr;
use item_filters::ast::{
    LiteralTree,
    channel::{ChannelLiteral, ChannelTypeFilter},
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::{Query, SimpleSortMethod};
use sqlx::{Pool, Postgres};
use uuid::Uuid;

use crate::pg_channels_repo::{PgChannelsRepo, tests::NoFrecency};

const VIEWER: &str = "macro|viewer@example.com";

type Service = ChannelListServiceImpl<PgChannelsRepo, PgChannelsRepo, NoFrecency>;

fn service(pool: &Pool<Postgres>) -> Service {
    ChannelListServiceImpl::new(
        PgChannelsRepo::new(pool.clone()),
        PgChannelsRepo::new(pool.clone()),
        NoFrecency,
    )
}

fn viewer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(VIEWER.to_owned()).expect("valid macro user id")
}

fn by_name(
    order: ChannelNameOrder,
    limit: u32,
    after: Option<&ChannelWithLatest>,
    filter: LiteralTree<ChannelLiteral>,
) -> GetChannelsByNameRequest {
    GetChannelsByNameRequest {
        macro_id: viewer(),
        limit,
        order,
        after: after.map(|last| ChannelNamePosition {
            name: last.channel.channel.name.clone().expect("named"),
            updated_at: last.channel.channel.updated_at,
            id: last.channel.channel.id,
        }),
        filter,
    }
}

fn names(channels: &[ChannelWithLatest]) -> Vec<String> {
    channels
        .iter()
        .map(|channel| channel.channel.channel.name.clone().expect("named"))
        .collect()
}

/// Every page of `order`, `limit` channels at a time, as Soup continues one:
/// from the last channel's name, update time and id.
async fn walk(
    service: &Service,
    order: ChannelNameOrder,
    limit: u32,
    filter: LiteralTree<ChannelLiteral>,
) -> Vec<ChannelWithLatest> {
    let mut walked: Vec<ChannelWithLatest> = Vec::new();
    loop {
        let page = service
            .get_channels_by_name(by_name(order, limit, walked.last(), filter.clone()))
            .await
            .expect("page");
        if page.is_empty() {
            return walked;
        }
        walked.extend(page);
    }
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("channel_name_search")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn each_channel_is_listed_under_the_name_a_timestamp_page_gives_it(pool: Pool<Postgres>) {
    let service = service(&pool);
    let by_time = service
        .get_channels(GetChannelsRequest {
            macro_id: viewer(),
            limit: Some(100),
            include_frecency: false,
            query: Query::Sort(SimpleSortMethod::UpdatedAt, None),
        })
        .await
        .expect("timestamp page");
    let by_name = service
        .get_channels_by_name(by_name(ChannelNameOrder::Ascending, 100, None, None))
        .await
        .expect("name page");

    let named = |channels: &[ChannelWithLatest]| {
        channels
            .iter()
            .map(|channel| {
                (
                    channel.channel.channel.id,
                    channel.channel.channel.name.clone(),
                )
            })
            .collect::<HashMap<Uuid, Option<String>>>()
    };
    assert_eq!(by_time.len(), 14, "the viewer is in 14 channels");
    assert_eq!(named(&by_name), named(&by_time));
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("channel_name_search")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn names_order_case_insensitively_then_newest_first(pool: Pool<Postgres>) {
    let page = service(&pool)
        .get_channels_by_name(by_name(ChannelNameOrder::Ascending, 100, None, None))
        .await
        .expect("name page");

    assert_eq!(
        names(&page),
        [
            "   ",
            "Ada Fans",
            "Ada Lovelace",
            "Ada Lovelace, Grace Hopper",
            "Adam",
            "blank.profile",
            // Four DMs with no person left to name them after.
            "Direct message",
            "Direct message",
            "Direct message",
            "Direct message",
            "ghost",
            "Grace Hopper",
            "noinfo",
            "Roadmap Planning",
        ]
    );
    // Equal names follow the newest update, then the larger id.
    let direct: Vec<Uuid> = page
        .iter()
        .filter(|channel| channel.channel.channel.name.as_deref() == Some("Direct message"))
        .map(|channel| channel.channel.channel.id)
        .collect();
    assert_eq!(
        direct,
        [
            Uuid::from_u128(0xc1000000_0000_0000_0000_00000000000e),
            Uuid::from_u128(0xc1000000_0000_0000_0000_00000000000d),
            Uuid::from_u128(0xc1000000_0000_0000_0000_00000000000b),
            Uuid::from_u128(0xc1000000_0000_0000_0000_00000000000a),
        ]
    );
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("channel_name_search")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_walk_returns_every_channel_once_in_either_order(pool: Pool<Postgres>) {
    let service = service(&pool);
    for order in [ChannelNameOrder::Ascending, ChannelNameOrder::Descending] {
        let whole = service
            .get_channels_by_name(by_name(order, 100, None, None))
            .await
            .expect("whole list");
        // Pages of 3 end inside the run of equal names.
        let walked = walk(&service, order, 3, None).await;
        let ids = |channels: &[ChannelWithLatest]| {
            channels
                .iter()
                .map(|channel| channel.channel.channel.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&walked), ids(&whole), "{order:?}");
    }

    let ascending = service
        .get_channels_by_name(by_name(ChannelNameOrder::Ascending, 100, None, None))
        .await
        .expect("ascending");
    let descending = service
        .get_channels_by_name(by_name(ChannelNameOrder::Descending, 100, None, None))
        .await
        .expect("descending");
    assert_eq!(names(&descending).first(), names(&ascending).last());
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("channel_name_search")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn the_filter_keeps_its_channel_types(pool: Pool<Postgres>) {
    let service = service(&pool);
    let direct_messages: LiteralTree<ChannelLiteral> = Some(Arc::new(Expr::and(
        Expr::val(ChannelLiteral::ChannelType(
            ChannelTypeFilter::DirectMessage,
        )),
        Expr::val(ChannelLiteral::IsParticipant(true)),
    )));
    let page = walk(&service, ChannelNameOrder::Ascending, 4, direct_messages).await;
    assert_eq!(
        names(&page),
        [
            "Ada Lovelace",
            "Adam",
            "blank.profile",
            "Direct message",
            "Direct message",
            "Direct message",
            "Direct message",
            "ghost",
            "Grace Hopper",
            "noinfo",
        ]
    );
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("channel_name_search")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn an_agent_dm_is_listed_under_its_persona(pool: Pool<Postgres>) {
    // The DM with the deleted bot becomes the viewer's agent DM with it, as
    // a persona's conversation is a DM with the persona.
    sqlx::query!(
        "INSERT INTO comms_channel_agents (channel_id, bot_id, kind, user_id)
         VALUES ('c1000000-0000-0000-0000-00000000000a', 'b1000000-0000-0000-0000-000000000002', 'direct', $1)",
        VIEWER
    )
    .execute(&pool)
    .await
    .expect("agent dm");

    let page = service(&pool)
        .get_channels_by_name(by_name(ChannelNameOrder::Ascending, 100, None, None))
        .await
        .expect("name page");
    let agent_dm = page
        .iter()
        .find(|channel| {
            channel.channel.channel.id == Uuid::from_u128(0xc1000000_0000_0000_0000_00000000000a)
        })
        .expect("listed");
    // A deleted persona keeps its name, as its profile does.
    assert_eq!(
        agent_dm.channel.channel.name.as_deref(),
        Some("Retired Robin")
    );
}
