use super::*;
use crate::models::DynamicSort;
use channels_core::models::{
    ChannelListItem, ChannelNameOrder, ChannelType, ChannelWithLatest, ChannelWithParticipants,
    GetChannelsByNameRequest, LatestMessage,
};
use item_filters::ast::{
    channel::{ChannelLiteral, ChannelTypeFilter},
    chat::ChatLiteral,
    document::DocumentLiteral,
    project::ProjectLiteral,
};

const USER: &str = "macro|test@example.com";

/// Channels in name order; records each name-ordered request.
#[derive(Clone, Default)]
struct NamedChannels {
    channels: Vec<ChannelWithLatest>,
    requests: Arc<Mutex<Vec<GetChannelsByNameRequest>>>,
}

impl NamedChannels {
    fn requests(&self) -> Vec<GetChannelsByNameRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl ChannelListService for NamedChannels {
    async fn get_channels(
        &self,
        _req: GetChannelsRequest,
    ) -> Result<Vec<ChannelWithLatest>, Report> {
        panic!("a name sort never reads the timestamp channel list")
    }

    async fn get_channels_by_name(
        &self,
        req: GetChannelsByNameRequest,
    ) -> Result<Vec<ChannelWithLatest>, Report> {
        let limit = req.limit as usize;
        self.requests.lock().unwrap().push(req);
        Ok(self.channels.iter().take(limit).cloned().collect())
    }

    async fn get_activities(
        &self,
        _user: MacroUserIdStr<'_>,
    ) -> Result<Vec<channels_core::models::Activity>, Report> {
        Ok(Vec::new())
    }

    async fn get_thread_messages(
        &self,
        _req: GetThreadReplyRowsRequest,
    ) -> Result<Vec<ChannelMessage>, Report> {
        Ok(Vec::new())
    }

    async fn get_reference_sources(
        &self,
        _targets: &[channels_core::models::ReferenceTarget],
    ) -> Result<Vec<channels_core::models::ReferenceSource>, Report> {
        Ok(Vec::new())
    }

    async fn get_names(
        &self,
        _names: std::collections::HashSet<MacroUserIdStr<'_>>,
    ) -> Result<Vec<channels_core::models::UserName>, Report> {
        Ok(Vec::new())
    }
}

fn channel(id: u128, name: &str, updated_seconds: i64) -> ChannelWithLatest {
    ChannelWithLatest {
        agent_dm: None,
        channel: ChannelWithParticipants {
            channel: ChannelListItem {
                id: Uuid::from_u128(id),
                name: Some(name.to_owned()),
                channel_type: ChannelType::Team,
                org_id: None,
                team_id: None,
                auto_join_team: false,
                created_at: DateTime::default(),
                updated_at: DateTime::from_timestamp(updated_seconds, 0).unwrap(),
                owner_id: MacroUserIdStr::parse_from_str(USER).unwrap(),
            },
            participants: Vec::new(),
            is_participant: true,
        },
        latest_message: LatestMessage::default(),
        viewed_at: None,
        interacted_at: None,
        frecency_score: None,
    }
}

/// The web's Team channels list: every other kind pinned to the nil id.
fn team_channels() -> EntityFilterAst {
    EntityFilterAst {
        document_filter: Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil())))),
        chat_filter: Some(Arc::new(Expr::val(ChatLiteral::ChatId(Uuid::nil())))),
        project_filter: Some(Arc::new(Expr::val(ProjectLiteral::ProjectIdSelf(
            Uuid::nil(),
        )))),
        channel_filter: Some(Arc::new(Expr::and(
            Expr::val(ChannelLiteral::ChannelType(ChannelTypeFilter::Team)),
            Expr::val(ChannelLiteral::IsParticipant(true)),
        ))),
        ..Default::default()
    }
}

fn name_sorted(
    query: Query<Uuid, DynamicSort, EntityFilterAst>,
    direction: SoupSortDirection,
) -> SoupRequest<EntityFilterAst> {
    SoupRequest {
        soup_type: SoupType::Expanded,
        limit: 2,
        cursor: SoupQuery::Property(query),
        sort_direction: direction,
        user: MacroUserIdStr::parse_from_str(USER).unwrap(),
        email_preview_view: PreviewView::default(),
        link_ids: vec![],
    }
}

fn service(repo: MockSoupRepo, comms: NamedChannels) -> impl SoupService {
    SoupImpl::new(
        repo,
        FrecencyQueryServiceImpl::new(MockFrecencyStorage::new()),
        NoopEmailPreviewService,
        comms,
        NoopCallRecordQueryService,
        NoOpCrmService,
        NoopPullRequestListing,
    )
}

#[tokio::test]
async fn a_channel_list_name_sort_pages_through_the_channel_listing() {
    let comms = NamedChannels {
        channels: vec![
            channel(1, "Alpha", 30),
            channel(2, "beta", 20),
            channel(3, "Gamma", 10),
        ],
        ..NamedChannels::default()
    };
    let mut repo = MockSoupRepo::new();
    // The dynamic query orders other items; this page reads none.
    repo.expect_expanded_generic_cursor_soup_with_projection()
        .times(0);
    let soup = service(repo, comms.clone());
    let sort = DynamicSort::name(SoupSortDirection::Asc);

    let page = soup
        .get_user_soup(
            name_sorted(Query::Sort(sort, team_channels()), SoupSortDirection::Asc),
            None,
        )
        .await
        .unwrap();
    let SoupOutput::Property(page) = page else {
        panic!("a name sort pages as a selected sort");
    };
    let listed: Vec<Uuid> = page.items.iter().map(|item| item.id()).collect();
    assert_eq!(listed, [Uuid::from_u128(1), Uuid::from_u128(2)]);

    // The next page continues after the last channel's name, time and id.
    let next: CursorWithValAndFilter<String, DynamicSort, EntityFilterAst> =
        page.next_cursor.unwrap().decode_json().unwrap();
    soup.get_user_soup(
        name_sorted(
            Query::Cursor(CursorWithValAndFilter {
                id: Uuid::parse_str(&next.id).unwrap(),
                limit: next.limit,
                val: next.val,
                filter: next.filter,
            }),
            SoupSortDirection::Asc,
        ),
        None,
    )
    .await
    .unwrap();

    let requests = comms.requests();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        assert_eq!(request.macro_id.as_ref(), USER);
        // One more than the page, to tell whether another follows.
        assert_eq!(request.limit, 3);
        assert_eq!(request.order, ChannelNameOrder::Ascending);
        assert_eq!(
            serde_json::to_string(&request.filter).unwrap(),
            serde_json::to_string(&team_channels().channel_filter).unwrap()
        );
    }
    assert!(requests[0].after.is_none());
    let after = requests[1].after.as_ref().unwrap();
    assert_eq!(after.name, "beta");
    assert_eq!(after.id, Uuid::from_u128(2));
    assert_eq!(after.updated_at, DateTime::from_timestamp(20, 0).unwrap());
}

#[tokio::test]
async fn a_descending_name_sort_reads_channels_descending() {
    let comms = NamedChannels::default();
    let soup = service(MockSoupRepo::new(), comms.clone());
    let sort = DynamicSort::name(SoupSortDirection::Desc);

    soup.get_user_soup(
        name_sorted(Query::Sort(sort, team_channels()), SoupSortDirection::Desc),
        None,
    )
    .await
    .unwrap();

    let requests = comms.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].order, ChannelNameOrder::Descending);
}

#[tokio::test]
async fn a_name_sort_over_other_items_leaves_channels_out() {
    let comms = NamedChannels {
        channels: vec![channel(1, "Alpha", 30)],
        ..NamedChannels::default()
    };
    let mut repo = MockSoupRepo::new();
    repo.expect_expanded_generic_cursor_soup_with_projection()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    let soup = service(repo, comms.clone());
    // Documents stay in: one SQL statement must order every name.
    let filters = EntityFilterAst {
        document_filter: None,
        ..team_channels()
    };

    let page = soup
        .get_user_soup(
            name_sorted(
                Query::Sort(DynamicSort::name(SoupSortDirection::Asc), filters),
                SoupSortDirection::Asc,
            ),
            None,
        )
        .await
        .unwrap();

    assert!(page.into_items().is_empty());
    assert!(comms.requests().is_empty());
}

#[tokio::test]
async fn a_property_sort_leaves_channels_out() {
    let comms = NamedChannels::default();
    let mut repo = MockSoupRepo::new();
    repo.expect_expanded_generic_cursor_soup_with_projection()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    let soup = service(repo, comms.clone());
    let sort = DynamicSort::Property {
        property_definition_id: Uuid::from_u128(9),
        direction: SoupSortDirection::Asc,
        whole_days_in: None,
    };

    soup.get_user_soup(
        name_sorted(Query::Sort(sort, team_channels()), SoupSortDirection::Asc),
        None,
    )
    .await
    .unwrap();

    assert!(comms.requests().is_empty());
}
