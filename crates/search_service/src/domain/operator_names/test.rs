use std::sync::Mutex;

use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use rootcause::Report;
use uuid::Uuid;

use super::{
    InboxAddress, MAX_CHANNELS_NAMED, MAX_PEOPLE_NAMED, OperatorNameSource, OperatorNamesService,
    OwnOrganizers, TypedNames,
};
use crate::domain::email_search::TagOption;

#[derive(Default)]
struct FakeNames {
    tags: Vec<TagOption>,
    inboxes: Vec<InboxAddress>,
    own_organizers: OwnOrganizers,
    channels: Vec<(String, Uuid)>,
    people: Vec<(String, String)>,
    agents: Vec<super::NamedAgent>,
    reads: Mutex<Vec<String>>,
}

impl FakeNames {
    fn read(&self, what: String) {
        self.reads.lock().unwrap().push(what);
    }

    fn reads(&self) -> Vec<String> {
        self.reads.lock().unwrap().clone()
    }
}

impl OperatorNameSource for FakeNames {
    async fn tag_options(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<TagOption>, Report> {
        self.read("tags".to_string());
        Ok(self.tags.clone())
    }

    async fn inboxes(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<InboxAddress>, Report> {
        self.read("inboxes".to_string());
        Ok(self.inboxes.clone())
    }

    async fn own_organizers(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
    ) -> Result<OwnOrganizers, Report> {
        self.read("own organizers".to_string());
        Ok(self.own_organizers.clone())
    }

    async fn channels_named(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        name: &str,
        limit: usize,
    ) -> Result<Vec<Uuid>, Report> {
        self.read(format!("channels {name} {limit}"));
        Ok(self
            .channels
            .iter()
            .filter(|(channel, _)| channel.to_lowercase() == name)
            .map(|(_, id)| *id)
            .take(limit)
            .collect())
    }

    async fn people_named(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        name: &str,
        limit: usize,
    ) -> Result<Vec<String>, Report> {
        self.read(format!("people {name} {limit}"));
        if name == "unreadable" {
            return Err(rootcause::report!("directory unavailable"));
        }
        Ok(self
            .people
            .iter()
            .filter(|(person, _)| person.to_lowercase().starts_with(name))
            .map(|(_, id)| id.clone())
            .take(limit)
            .collect())
    }

    async fn agents(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Vec<super::NamedAgent>, Report> {
        self.read("agents".to_string());
        Ok(self.agents.clone())
    }
}

fn viewer() -> MacroUserId<Lowercase<'static>> {
    MacroUserId::parse_from_str("macro|viewer@example.com")
        .unwrap()
        .lowercase()
}

fn tag(label: &str, id: u128) -> TagOption {
    TagOption {
        label: label.to_string(),
        option_id: Uuid::from_u128(id),
    }
}

#[tokio::test]
async fn names_resolve_ignoring_case() {
    let service = OperatorNamesService(FakeNames {
        tags: vec![tag("Finance", 1), tag("finance", 2), tag("Travel", 3)],
        inboxes: vec![InboxAddress {
            link_id: Uuid::from_u128(10),
            address: "Ana@Example.com".to_string(),
        }],
        channels: vec![("Launch".to_string(), Uuid::from_u128(20))],
        ..FakeNames::default()
    });
    let names = TypedNames {
        tags: vec!["FINANCE".to_string()],
        inboxes: vec!["ana@example.com".to_string()],
        channels: vec!["launch".to_string()],
        ..TypedNames::default()
    };

    let named = service.resolve(&viewer(), &names).await.unwrap();

    assert_eq!(
        named.tag("finance"),
        [Uuid::from_u128(1), Uuid::from_u128(2)]
    );
    assert_eq!(named.inbox("ANA@example.com"), [Uuid::from_u128(10)]);
    assert_eq!(named.channel("Launch"), [Uuid::from_u128(20)]);
}

#[tokio::test]
async fn a_tag_is_named_as_typed_quotes_left_out_and_by_an_emoji_alone() {
    let service = OperatorNamesService(FakeNames {
        tags: vec![tag("Q3 \"Plan\"", 1), tag("🔥", 2)],
        ..FakeNames::default()
    });
    let names = TypedNames {
        tags: vec!["q3 plan".to_string(), "🔥".to_string()],
        ..TypedNames::default()
    };

    let named = service.resolve(&viewer(), &names).await.unwrap();

    assert_eq!(named.tag("q3 plan"), [Uuid::from_u128(1)]);
    assert_eq!(named.tag("🔥"), [Uuid::from_u128(2)]);
}

#[tokio::test]
async fn a_name_that_reaches_nothing_has_no_ids() {
    let service = OperatorNamesService(FakeNames {
        tags: vec![tag("Travel", 3)],
        ..FakeNames::default()
    });
    let names = TypedNames {
        tags: vec!["finance".to_string()],
        inboxes: vec!["bo@example.com".to_string()],
        channels: vec!["ops".to_string()],
        ..TypedNames::default()
    };

    let named = service.resolve(&viewer(), &names).await.unwrap();

    assert!(named.tag("finance").is_empty());
    assert!(named.inbox("bo@example.com").is_empty());
    assert!(named.channel("ops").is_empty());
}

#[tokio::test]
async fn reads_only_what_the_search_typed_and_each_name_once() {
    let service = OperatorNamesService(FakeNames::default());
    let names = TypedNames {
        channels: vec!["Launch".to_string(), "launch".to_string()],
        ..TypedNames::default()
    };

    service.resolve(&viewer(), &names).await.unwrap();

    assert_eq!(
        service.0.reads(),
        [format!("channels launch {MAX_CHANNELS_NAMED}")]
    );
}

#[tokio::test]
async fn a_persons_name_reaches_the_people_it_names_each_name_read_once() {
    let service = OperatorNamesService(FakeNames {
        people: vec![
            ("Ana Lima".to_string(), "macro|ana@example.com".to_string()),
            (
                "Anabel Ruiz".to_string(),
                "macro|anabel@example.com".to_string(),
            ),
            ("Bo Chen".to_string(), "macro|bo@example.com".to_string()),
        ],
        ..FakeNames::default()
    });
    let names = TypedNames {
        people: vec!["Ana".to_string(), "ana".to_string(), "zed".to_string()],
        ..TypedNames::default()
    };

    let named = service.resolve(&viewer(), &names).await.unwrap();

    assert_eq!(
        named.people("ANA"),
        ["macro|ana@example.com", "macro|anabel@example.com"]
    );
    assert!(named.people("zed").is_empty());
    assert_eq!(
        service.0.reads(),
        [
            format!("people ana {MAX_PEOPLE_NAMED}"),
            format!("people zed {MAX_PEOPLE_NAMED}"),
        ]
    );
}

#[tokio::test]
async fn a_name_whose_read_fails_names_nobody_and_the_rest_still_resolve() {
    let service = OperatorNamesService(FakeNames {
        people: vec![("Ana Lima".to_string(), "macro|ana@example.com".to_string())],
        ..FakeNames::default()
    });
    let names = TypedNames {
        people: vec!["unreadable".to_string(), "ana".to_string()],
        ..TypedNames::default()
    };

    let named = service.resolve(&viewer(), &names).await.unwrap();

    assert!(named.people("unreadable").is_empty());
    assert_eq!(named.people("ana"), ["macro|ana@example.com"]);
}

#[tokio::test]
async fn an_organizer_me_is_each_own_inbox_and_each_group_calendar_lowercased_and_distinct() {
    let service = OperatorNamesService(FakeNames {
        own_organizers: OwnOrganizers {
            addresses: vec![
                "Viewer@Example.com".to_string(),
                "viewer@example.com".to_string(),
            ],
            group_calendars: vec![
                "Team123@group.calendar.example.com".to_string(),
                "team123@group.calendar.example.com".to_string(),
            ],
        },
        ..FakeNames::default()
    });
    let names = TypedNames {
        own_organizers: true,
        ..TypedNames::default()
    };
    assert!(!names.is_empty());

    let named = service.resolve(&viewer(), &names).await.unwrap();

    assert_eq!(
        named.own_organizers(),
        &OwnOrganizers {
            addresses: vec!["viewer@example.com".to_string()],
            group_calendars: vec!["team123@group.calendar.example.com".to_string()],
        }
    );
    assert_eq!(service.0.reads(), ["own organizers"]);
}

#[tokio::test]
async fn own_organizers_are_read_only_when_the_search_asks_for_them() {
    let service = OperatorNamesService(FakeNames {
        inboxes: vec![InboxAddress {
            link_id: Uuid::from_u128(1),
            address: "viewer@example.com".to_string(),
        }],
        own_organizers: OwnOrganizers {
            addresses: vec!["viewer@example.com".to_string()],
            group_calendars: Vec::new(),
        },
        ..FakeNames::default()
    });
    let names = TypedNames {
        inboxes: vec!["viewer@example.com".to_string()],
        ..TypedNames::default()
    };

    let named = service.resolve(&viewer(), &names).await.unwrap();

    assert_eq!(named.own_organizers(), &OwnOrganizers::default());
    assert_eq!(named.inbox("viewer@example.com"), [Uuid::from_u128(1)]);
    assert_eq!(service.0.reads(), ["inboxes"]);
}

fn agent(id: &str, name: &str, handle: &str) -> super::NamedAgent {
    super::NamedAgent {
        id: id.into(),
        name: name.into(),
        handle: handle.into(),
    }
}

#[test]
fn an_agent_is_named_by_its_handle_its_name_or_the_starts_of_its_words() {
    let triage = agent("bot|a", "Bug Triage", "triage-bot");
    for typed in [
        "triage-bot",
        "@triage-bot",
        "bug triage",
        "bug",
        "tri",
        "bu tr",
    ] {
        assert!(super::names_agent(typed, &triage), "{typed}");
    }
    for typed in ["riage", "bug review", "@triage", ""] {
        assert!(!super::names_agent(typed, &triage), "{typed}");
    }
}

#[tokio::test]
async fn agent_names_reach_the_agents_they_name_from_one_read() {
    let service = OperatorNamesService(FakeNames {
        agents: vec![
            agent("bot|a", "Bug Triage", "triage-bot"),
            agent("bot|b", "Code Review", "reviewer"),
        ],
        ..FakeNames::default()
    });
    let names = TypedNames {
        agents: vec!["Triage".into(), "@reviewer".into(), "nobody".into()],
        ..TypedNames::default()
    };

    let named = service.resolve(&viewer(), &names).await.unwrap();

    assert_eq!(named.agents("triage"), ["bot|a"]);
    assert_eq!(named.agents("@REVIEWER"), ["bot|b"]);
    assert!(named.agents("nobody").is_empty());
    assert_eq!(service.0.reads(), ["agents"]);
}
