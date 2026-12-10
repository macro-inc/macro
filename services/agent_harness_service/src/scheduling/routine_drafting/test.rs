use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use document_storage_rpc::{
    ChannelNameSearchQuery, ErrorCode, ErrorResponse, Search, UnifiedSearchQuery,
};
use macro_user_id::cowlike::CowLike as _;
use search_types::SearchHighlight;
use search_types::channel::{ChannelNameSearchResponse, ChannelNameSearchResponseItem};
use search_types::document::{
    DocumentMetadata, DocumentSearchResponseItem, DocumentSearchResponseItemWithMetadata,
};
use search_types::project::{
    ProjectMetadata, ProjectSearchResponseItem, ProjectSearchResponseItemWithMetadata,
};
use search_types::unified::UnifiedSearchResponse;
use uuid::Uuid;

use super::*;

const OWNER: &str = "macro|owner@example.com";

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned()
}

struct StubSearch {
    channels: Mutex<HashMap<String, Result<(ChannelNameSearchResponse, Duration), ErrorResponse>>>,
    unified: Mutex<HashMap<String, Result<(UnifiedSearchResponse, Duration), ErrorResponse>>>,
    fail_all_channels: bool,
    fail_all_unified: bool,
}

impl StubSearch {
    fn new() -> Self {
        Self {
            channels: Mutex::new(HashMap::new()),
            unified: Mutex::new(HashMap::new()),
            fail_all_channels: false,
            fail_all_unified: false,
        }
    }

    fn channels_answer(self, query: &str, results: Vec<ChannelNameSearchResponseItem>) -> Self {
        self.channels_page(query, results, false)
    }

    fn channels_page(
        self,
        query: &str,
        results: Vec<ChannelNameSearchResponseItem>,
        more: bool,
    ) -> Self {
        self.channels.lock().unwrap().insert(
            query.to_owned(),
            Ok((
                ChannelNameSearchResponse {
                    results,
                    next_cursor: more.then(|| "next".to_owned()),
                },
                Duration::ZERO,
            )),
        );
        self
    }

    fn fail_channels(mut self) -> Self {
        self.fail_all_channels = true;
        self
    }

    fn fail_unified(mut self) -> Self {
        self.fail_all_unified = true;
        self
    }

    fn index_answers(self, query: &str, results: Vec<UnifiedSearchResponseItem>) -> Self {
        self.index_page(query, results, false, Duration::ZERO)
    }

    fn index_page(
        self,
        query: &str,
        results: Vec<UnifiedSearchResponseItem>,
        more: bool,
        delay: Duration,
    ) -> Self {
        self.unified.lock().unwrap().insert(
            query.to_owned(),
            Ok((
                UnifiedSearchResponse {
                    results,
                    next_cursor: more.then(|| "next".to_owned()),
                    query_filters: None,
                },
                delay,
            )),
        );
        self
    }
}

impl Search for StubSearch {
    type Error = ErrorResponse;

    async fn search_unified(
        &self,
        query: UnifiedSearchQuery,
    ) -> Result<UnifiedSearchResponse, Self::Error> {
        assert_eq!(query.acting_user.as_ref(), OWNER);
        assert!(matches!(query.request.match_type, MatchType::Exact));
        assert!(matches!(query.request.search_on, SearchOn::Name));
        if self.fail_all_unified {
            return Err(ErrorResponse::new(ErrorCode::Internal, "boom"));
        }
        let entry = self
            .unified
            .lock()
            .unwrap()
            .remove(&query.request.query)
            .unwrap_or_else(|| panic!("unexpected unified query: {:?}", query.request.query));
        let (response, delay) = entry?;
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        Ok(response)
    }

    async fn search_channel_names(
        &self,
        query: ChannelNameSearchQuery,
    ) -> Result<ChannelNameSearchResponse, Self::Error> {
        assert_eq!(query.acting_user.as_ref(), OWNER);
        assert!(matches!(query.request.match_type, MatchType::Exact));
        if self.fail_all_channels {
            return Err(ErrorResponse::new(ErrorCode::Internal, "boom"));
        }
        let entry = self
            .channels
            .lock()
            .unwrap()
            .remove(&query.request.query)
            .unwrap_or_else(|| panic!("unexpected channel query: {:?}", query.request.query));
        let (response, delay) = entry?;
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        Ok(response)
    }
}

fn names(stub: StubSearch) -> SearchNames {
    SearchNames::new(Arc::new(stub))
}

fn asked(name: &str, kinds: &[ItemKind]) -> NameAsked {
    NameAsked {
        name: name.to_owned(),
        kinds: kinds.to_vec(),
    }
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn at() -> DateTime<Utc> {
    DateTime::UNIX_EPOCH
}

fn channel(n: u128, highlighted: &str) -> ChannelNameSearchResponseItem {
    ChannelNameSearchResponseItem {
        metadata: None,
        id: id(n),
        owner_id: None,
        channel_type: "public".to_owned(),
        channel_id: id(n),
        highlight: SearchHighlight {
            name: Some(highlighted.to_owned()),
            ..SearchHighlight::default()
        },
        score: None,
    }
}

fn document(
    n: u128,
    name: &str,
    sub_type: Option<DocumentSubType>,
    deleted: bool,
) -> UnifiedSearchResponseItem {
    UnifiedSearchResponseItem::Document(DocumentSearchResponseItemWithMetadata {
        metadata: Some(DocumentMetadata {
            created_at: at(),
            updated_at: at(),
            viewed_at: None,
            project_id: None,
            deleted_at: deleted.then(at),
        }),
        properties: None,
        extra: DocumentSearchResponseItem {
            id: id(n),
            name: name.to_owned(),
            owner_id: OWNER.to_owned(),
            document_id: id(n),
            document_name: name.to_owned(),
            file_type: Some("md".to_owned()),
            sub_type,
            document_search_results: Vec::new(),
        },
    })
}

fn folder(n: u128, name: &str) -> UnifiedSearchResponseItem {
    UnifiedSearchResponseItem::Project(ProjectSearchResponseItemWithMetadata {
        metadata: Some(ProjectMetadata {
            created_at: at(),
            updated_at: at(),
            viewed_at: None,
            parent_project_id: None,
            deleted_at: None,
        }),
        properties: None,
        extra: ProjectSearchResponseItem {
            id: id(n),
            name: name.to_owned(),
            owner_id: OWNER.to_owned(),
            updated_at: at(),
            created_at: at(),
            project_search_results: Vec::new(),
        },
    })
}

fn item(kind: ItemKind, n: u128, name: &str, exact: bool) -> NameMatch {
    NameMatch {
        name: name.to_owned(),
        exact,
        kind,
        id: id(n).to_string(),
        definition_id: None,
    }
}

#[tokio::test]
async fn names_are_searched_as_the_owner_and_compared_exactly() {
    let stub = StubSearch::new()
        .channels_answer(
            "design",
            vec![
                channel(1, "<macro_em>design</macro_em>-feedback"),
                channel(2, "<macro_em>Design</macro_em>"),
            ],
        )
        .index_answers(
            "Weekly metrics",
            vec![
                document(3, "Weekly metrics Q3", None, false),
                document(4, "weekly  metrics", Some(DocumentSubType::Task), false),
                // Gone, or an initiative's description: not items to pick.
                document(5, "Weekly metrics", None, true),
                document(
                    6,
                    "Weekly metrics",
                    Some(DocumentSubType::InitiativeDescription),
                    false,
                ),
            ],
        )
        .channels_answer("Launch", Vec::new())
        .index_answers("Launch", vec![folder(7, "Launch")]);

    let answers = names(stub)
        .look_up(
            &owner(),
            &[
                asked("#design", &[ItemKind::Channel]),
                asked("Weekly metrics", &[ItemKind::Task, ItemKind::Document]),
                asked("Launch", &[]),
            ],
        )
        .await
        .unwrap();

    assert_eq!(
        answers,
        NameAnswers {
            answers: vec![
                NameAnswer {
                    name: "#design".to_owned(),
                    unavailable: Vec::new(),
                    matches: vec![
                        item(ItemKind::Channel, 2, "Design", true),
                        item(ItemKind::Channel, 1, "design-feedback", false),
                    ],
                },
                NameAnswer {
                    name: "Weekly metrics".to_owned(),
                    unavailable: Vec::new(),
                    matches: vec![
                        item(ItemKind::Task, 4, "weekly  metrics", true),
                        item(ItemKind::Document, 3, "Weekly metrics Q3", false),
                    ],
                },
                NameAnswer {
                    name: "Launch".to_owned(),
                    unavailable: Vec::new(),
                    matches: vec![item(ItemKind::Project, 7, "Launch", true)],
                },
            ],
            unavailable: Vec::new(),
        }
    );
}

#[tokio::test]
async fn a_kind_whose_search_fails_is_unavailable() {
    let stub = StubSearch::new()
        .fail_channels()
        .index_answers("Launch", vec![folder(7, "Launch")]);

    let answers = names(stub)
        .look_up(
            &owner(),
            &[asked("Launch", &[ItemKind::Channel, ItemKind::Project])],
        )
        .await
        .unwrap();

    assert_eq!(
        answers,
        NameAnswers {
            answers: vec![NameAnswer {
                name: "Launch".to_owned(),
                unavailable: vec![ItemKind::Channel],
                matches: vec![item(ItemKind::Project, 7, "Launch", true)],
            }],
            unavailable: Vec::new(),
        }
    );
}

#[tokio::test]
async fn a_lookup_whose_every_search_fails_is_an_error() {
    let stub = StubSearch::new().fail_channels().fail_unified();

    let looked_up = names(stub)
        .look_up(&owner(), &[asked("Finance", &[])])
        .await;

    assert!(looked_up.is_err());
}

#[test]
fn it_looks_up_channels_folders_documents_and_tasks() {
    let names = names(StubSearch::new());

    assert_eq!(
        names.kinds(),
        [
            ItemKind::Channel,
            ItemKind::Project,
            ItemKind::Document,
            ItemKind::Task
        ]
    );
}

#[tokio::test]
async fn a_name_with_more_hits_than_a_page_is_unavailable_unless_two_have_it() {
    // Newest first: an older "Standup" folder may be past the page.
    let stub = StubSearch::new()
        .index_page(
            "Standup",
            vec![document(1, "Standup notes 11/12", None, false)],
            true,
            Duration::ZERO,
        )
        .channels_page(
            "ops",
            vec![
                channel(2, "<macro_em>ops</macro_em>"),
                channel(3, "<macro_em>Ops</macro_em>"),
            ],
            true,
        );

    let answers = names(stub)
        .look_up(
            &owner(),
            &[
                asked("Standup", &[ItemKind::Project, ItemKind::Document]),
                asked("ops", &[ItemKind::Channel]),
            ],
        )
        .await
        .unwrap();

    assert_eq!(
        answers,
        NameAnswers {
            answers: vec![
                NameAnswer {
                    name: "Standup".to_owned(),
                    unavailable: vec![ItemKind::Document, ItemKind::Project],
                    matches: vec![item(ItemKind::Document, 1, "Standup notes 11/12", false)],
                },
                // Two already have it: the page is enough to leave it.
                NameAnswer {
                    name: "ops".to_owned(),
                    unavailable: Vec::new(),
                    matches: vec![
                        item(ItemKind::Channel, 2, "ops", true),
                        item(ItemKind::Channel, 3, "Ops", true),
                    ],
                },
            ],
            unavailable: Vec::new(),
        }
    );
}

#[tokio::test]
async fn a_name_out_of_time_is_unavailable_and_the_others_are_kept() {
    let stub = StubSearch::new()
        .index_answers("Launch", vec![folder(7, "Launch")])
        .index_page("Roadmap", Vec::new(), false, Duration::from_secs(5));
    let names = SearchNames {
        timeout: Duration::from_millis(500),
        ..names(stub)
    };

    let answers = names
        .look_up(
            &owner(),
            &[
                asked("Launch", &[ItemKind::Project]),
                asked("Roadmap", &[ItemKind::Document, ItemKind::Person]),
            ],
        )
        .await
        .unwrap();

    assert_eq!(
        answers,
        NameAnswers {
            answers: vec![
                NameAnswer {
                    name: "Launch".to_owned(),
                    unavailable: Vec::new(),
                    matches: vec![item(ItemKind::Project, 7, "Launch", true)],
                },
                NameAnswer {
                    name: "Roadmap".to_owned(),
                    unavailable: vec![ItemKind::Document],
                    matches: Vec::new(),
                },
            ],
            unavailable: Vec::new(),
        }
    );
}
