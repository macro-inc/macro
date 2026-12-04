use item_filters::ast::agent_session::AgentSessionVisibility;
use model_owner::Owner;
use predicate_index::{ExactFact, IndexDocument, IntegerFact, RecordKey};

use super::*;

const OWNER: &str = "macro|owner@example.com";
const OTHER: &str = "macro|other@example.com";

fn owner() -> Owner {
    Owner::from_principal_str(OWNER).unwrap()
}

/// The Agents list's filter (`agentConversationsSoupInput`): the owner's chats
/// and their sessions that are not unlisted, every other partition confined.
fn agents_list(sessions: Expr<AgentSessionLiteral>) -> EntityFilterAst {
    let mut ast = excluded_deferred_partitions();
    ast.document_filter = Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil()))));
    ast.project_filter = Some(Arc::new(Expr::val(ProjectLiteral::ProjectId(Uuid::nil()))));
    ast.chat_filter = Some(Arc::new(Expr::val(ChatLiteral::Owner(owner()))));
    ast.agent_session_filter = Some(Arc::new(sessions));
    ast
}

fn owned_listed_sessions() -> Expr<AgentSessionLiteral> {
    Expr::and(
        Expr::and(
            Expr::val(AgentSessionLiteral::Include),
            Expr::val(AgentSessionLiteral::Owner(owner())),
        ),
        Expr::is_not(Expr::val(AgentSessionLiteral::Visibility(
            AgentSessionVisibility::Unlisted,
        ))),
    )
}

fn session(id: u128, owner: &str, visibility: &str, owner_follows: bool) -> IndexDocument {
    let id = Uuid::from_u128(id);
    let mut document = IndexDocument {
        record_key: RecordKey::new(format!("GraphqlSoupAgentSession:{id}")).unwrap(),
        profile: vocabulary::profile_v6(),
        partition: crate::agent_sessions::partition(),
        exact_facts: vec![
            ExactFact {
                attribute: vocabulary::id(),
                value: ExactValue::new(id.as_bytes()).unwrap(),
            },
            ExactFact {
                attribute: vocabulary::owner(),
                value: ExactValue::utf8(owner).unwrap(),
            },
            ExactFact {
                attribute: crate::agent_sessions::source(),
                value: ExactValue::utf8("USER").unwrap(),
            },
            ExactFact {
                attribute: crate::agent_sessions::visibility(),
                value: ExactValue::utf8(visibility).unwrap(),
            },
            ExactFact {
                attribute: crate::agent_sessions::owner_follows(),
                value: ExactValue::new([u8::from(owner_follows)]).unwrap(),
            },
        ],
        integer_facts: vec![],
        sort_facts: vec![
            IntegerFact {
                attribute: vocabulary::created_at(),
                value: 1,
            },
            IntegerFact {
                attribute: vocabulary::updated_at(),
                value: 2,
            },
        ],
    };
    document.canonicalize();
    document
}

fn session_predicate(ast: &EntityFilterAst) -> PredicateExpr {
    let LocalCompileOutcome::Supported(query) = properties::compile_soup(ast, request()).unwrap()
    else {
        panic!("the current profile compiles the session leg");
    };
    assert_eq!(query.as_query().profile, vocabulary::profile_v6());
    query
        .as_query()
        .partitions
        .iter()
        .find(|partition| partition.partition == crate::agent_sessions::partition())
        .expect("session partition")
        .predicate
        .clone()
}

#[test]
fn the_agents_list_compiles_its_chats_and_listed_sessions() {
    let ast = agents_list(owned_listed_sessions());
    let LocalCompileOutcome::Supported(query) = properties::compile_soup(&ast, request()).unwrap()
    else {
        panic!("the Agents list compiles");
    };
    let partitions: Vec<_> = query
        .as_query()
        .partitions
        .iter()
        .map(|partition| partition.partition.as_str().to_owned())
        .collect();
    assert!(partitions.contains(&"chat".to_owned()), "{partitions:?}");
    assert!(
        partitions.contains(&"agent_session".to_owned()),
        "{partitions:?}"
    );

    let sessions = session_predicate(&ast);
    assert!(session(1, OWNER, "LISTED", false).matches(&sessions));
    // Hidden sessions list only for the owner who follows them.
    assert!(session(2, OWNER, "HIDDEN", true).matches(&sessions));
    assert!(!session(3, OWNER, "HIDDEN", false).matches(&sessions));
    assert!(!session(4, OWNER, "UNLISTED", true).matches(&sessions));
    assert!(!session(5, OTHER, "LISTED", true).matches(&sessions));
    assert!(!session(6, OTHER, "HIDDEN", true).matches(&sessions));
}

#[test]
fn older_profiles_still_refuse_the_session_leg() {
    let ast = agents_list(owned_listed_sessions());
    assert_eq!(
        check_soup_flat_v3(&ast, request()),
        Eligibility::Unsupported(UnsupportedReason::Partition("agent_session"))
    );
    assert!(matches!(
        compile_soup_flat_v4(&ast, request()).unwrap(),
        LocalCompileOutcome::Unsupported(_)
    ));
}

#[test]
fn a_leg_that_opts_into_no_sessions_compiles_empty() {
    for tree in [
        Expr::is_not(Expr::val(AgentSessionLiteral::Include)),
        Expr::val(AgentSessionLiteral::Visibility(
            AgentSessionVisibility::Listed,
        )),
        Expr::or(
            Expr::val(AgentSessionLiteral::Id(Uuid::nil())),
            Expr::val(AgentSessionLiteral::Id(Uuid::nil())),
        ),
    ] {
        assert_eq!(session_predicate(&agents_list(tree)), PredicateExpr::None);
    }
}

#[test]
fn favorites_properties_and_ascending_lists_stay_on_the_server() {
    let mut favorites = agents_list(owned_listed_sessions());
    favorites.favorites_only = Some(true);

    let mut properties = agents_list(owned_listed_sessions());
    properties.properties_filter = Some(Arc::new(Expr::val(PropertiesLiteral {
        property_definition_id: Uuid::from_u128(9),
        entity_type: None,
        value: PropertyMatchValue::SelectOption(Uuid::from_u128(10)),
    })));

    for ast in [favorites, properties] {
        assert_eq!(
            properties::compile_soup(&ast, request()).unwrap(),
            LocalCompileOutcome::Unsupported(UnsupportedReason::Partition("agent_session"))
        );
    }

    let ascending = SoupFlatRequest {
        direction: SortDirection::Asc,
        ..request()
    };
    assert_eq!(
        properties::compile_soup(&agents_list(owned_listed_sessions()), ascending).unwrap(),
        LocalCompileOutcome::Unsupported(UnsupportedReason::Partition("agent_session"))
    );
}

#[test]
fn lists_without_an_owner_or_that_name_sessions_stay_on_the_server() {
    let named = Uuid::from_u128(5);
    for tree in [
        Expr::val(AgentSessionLiteral::Include),
        Expr::or(
            Expr::val(AgentSessionLiteral::Owner(owner())),
            Expr::val(AgentSessionLiteral::Include),
        ),
        Expr::and(
            Expr::val(AgentSessionLiteral::Owner(owner())),
            Expr::val(AgentSessionLiteral::Id(named)),
        ),
    ] {
        assert_eq!(
            properties::compile_soup(&agents_list(tree), request()).unwrap(),
            LocalCompileOutcome::Unsupported(UnsupportedReason::Partition("agent_session"))
        );
    }

    // An id under `Not` names nothing, so the list still compiles.
    let sessions = session_predicate(&agents_list(Expr::and(
        Expr::val(AgentSessionLiteral::Owner(owner())),
        Expr::is_not(Expr::val(AgentSessionLiteral::Id(named))),
    )));
    assert!(!session(5, OWNER, "LISTED", false).matches(&sessions));
    assert!(session(8, OWNER, "LISTED", false).matches(&sessions));
}
