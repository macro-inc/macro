//! The Agents list's local query (`item_filter_index::agent_sessions`): the
//! owner's chats and their sessions that are not unlisted, and not hidden
//! unless the owner follows them, newest first, a page of 100. Its plan looks the
//! owner up in `exact_facts_lookup_idx` and sorts the matches.

use super::*;
use predicate_index::{ExactFact, ExactValue, IndexDocument, IndexQuery, PartitionPredicate};

const OWNER: &str = "macro|owner@example.com";

fn token(value: &str) -> Token {
    Token::new(value).unwrap()
}

fn exact(attribute: &str, value: ExactValue) -> PredicateExpr {
    PredicateExpr::Exact {
        attribute: token(attribute),
        value,
    }
}

fn document(partition: &str, n: u32, facts: Vec<(&str, ExactValue)>) -> IndexDocument {
    let mut document = IndexDocument {
        record_key: PredicateRecordKey::new(format!("{partition}:{n:06}")).unwrap(),
        profile: Profile::new(token("soup-flat-v6")),
        partition: token(partition),
        exact_facts: facts
            .into_iter()
            .map(|(attribute, value)| ExactFact {
                attribute: token(attribute),
                value,
            })
            .collect(),
        integer_facts: vec![],
        sort_facts: vec![predicate_index::IntegerFact {
            attribute: token("updated-at"),
            value: i64::from(n),
        }],
    };
    document.canonicalize();
    document
}

/// `sessions` sessions, a tenth unlisted, a tenth another owner's, a tenth
/// hidden (half of them followed by their owner); a chat for every five.
fn documents(sessions: u32) -> Vec<ProjectionMutation> {
    let mut documents = Vec::new();
    for n in 0..sessions {
        let owner = if n % 10 == 3 {
            "macro|other@example.com"
        } else {
            OWNER
        };
        let visibility = match n % 20 {
            1 | 11 => "UNLISTED",
            7 | 17 => "HIDDEN",
            _ => "LISTED",
        };
        documents.push(document(
            "agent_session",
            n,
            vec![
                ("owner", ExactValue::utf8(owner).unwrap()),
                ("agent-session-source", ExactValue::utf8("USER").unwrap()),
                (
                    "agent-session-visibility",
                    ExactValue::utf8(visibility).unwrap(),
                ),
                (
                    "agent-session-owner-follows",
                    ExactValue::new([u8::from(n % 20 == 17)]).unwrap(),
                ),
            ],
        ));
        if n % 5 == 0 {
            documents.push(document(
                "chat",
                n,
                vec![("owner", ExactValue::utf8(OWNER).unwrap())],
            ));
        }
    }
    documents
        .into_iter()
        .map(ProjectionMutation::Replace)
        .collect()
}

fn agents_list() -> ValidatedIndexQuery {
    let owner = || exact("owner", ExactValue::utf8(OWNER).unwrap());
    ValidatedIndexQuery::new(IndexQuery {
        profile: Profile::new(token("soup-flat-v6")),
        partitions: vec![
            PartitionPredicate {
                partition: token("chat"),
                predicate: owner(),
            },
            PartitionPredicate {
                partition: token("agent_session"),
                predicate: PredicateExpr::And(
                    Box::new(PredicateExpr::And(
                        Box::new(PredicateExpr::And(
                            Box::new(PredicateExpr::All),
                            Box::new(owner()),
                        )),
                        Box::new(PredicateExpr::Not(Box::new(exact(
                            "agent-session-visibility",
                            ExactValue::utf8("UNLISTED").unwrap(),
                        )))),
                    )),
                    Box::new(PredicateExpr::Or(
                        Box::new(PredicateExpr::Not(Box::new(exact(
                            "agent-session-visibility",
                            ExactValue::utf8("HIDDEN").unwrap(),
                        )))),
                        Box::new(exact(
                            "agent-session-owner-follows",
                            ExactValue::new([1]).unwrap(),
                        )),
                    )),
                ),
            },
        ],
        sort_attribute: token("updated-at"),
        sort_direction: SortDirection::Desc,
        tie_break_direction: SortDirection::Desc,
        limit: 100,
        sort_key: None,
    })
    .unwrap()
}

#[test]
fn the_agents_list_page_stays_linear_in_the_owners_sessions() {
    block_on(async {
        let mut measured = Vec::new();
        for sessions in [2_000_u32, 4_000] {
            let mut storage = TursoStorage::open_in_memory("agents-list-cost").unwrap();
            storage
                .put_batch_with_projections(Vec::new(), documents(sessions))
                .await
                .unwrap();
            let (sql, parameters) = compile_predicate_selection(&agents_list(), &[], true);
            let mut statement = driver::prepare(&storage.connection(), &sql).unwrap();
            let rows = driver::query_prepared(&mut statement, parameters).unwrap();
            let keys: Vec<_> = rows
                .iter()
                .map(|row| required_text(row, 0).unwrap())
                .collect();

            // The newest 100 of the owner's chats and listed sessions.
            let expected: Vec<_> = (0..sessions)
                .rev()
                .flat_map(|n| {
                    let session = n % 10 != 3 && !matches!(n % 20, 1 | 11 | 7);
                    let chat = n % 5 == 0;
                    // Equal sort values order by key, descending.
                    [
                        session.then(|| format!("agent_session:{n:06}")),
                        chat.then(|| format!("chat:{n:06}")),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                })
                .take(100)
                .collect();
            assert_eq!(keys, expected);
            let steps = statement.metrics().vm_steps;
            measured.push(steps);
            let budget = u64::from(sessions) * 300;
            assert!(
                steps < budget,
                "Agents list over {sessions} sessions: {steps} VM steps exceeds {budget}"
            );
        }
        eprintln!("agents list page VM steps at N, 2N: {measured:?}");
    });
}
