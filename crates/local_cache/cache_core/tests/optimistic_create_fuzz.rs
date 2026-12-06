//! Generated histories of creating records under client-chosen ids.
//!
//! A create shows its record in the parent's list before the server answers.
//! Whatever order the reply, a lost reply and its retry, a second create under
//! the same id, a refusal, a server read that already lists the record, a
//! dropped lease and a restart arrive in, the list shows each record once,
//! keeps showing it until the client gives it up, and ends equal to the
//! server's list.

use std::collections::BTreeSet;

use cache_core::engine::{
    BeginOptimisticWrite, DeferOptimisticWriteResult, Engine, EngineError, ReadResult,
};
use cache_core::link_patch::{LinkOperation, LinkPathSegment, OptimisticLinkPatch, RecordRoot};
use cache_core::queue::{MutationClaimRequest, MutationClaimToken};
use cache_core::store::{InMemoryStorage, Storage};
use cache_core::value::EntityKey;
use pollster::block_on;
use proptest::prelude::*;
use serde_json::{Map, Value as Json, json};

const QUERY: &str = r#"query TaskTimeEntries($input: SoupEntityInput!) {
  user { id soupEntity(input: $input) { __typename id ... on GraphqlSoupDocument {
    timeEntries(limit: 50) { entries { id minutes } nextCursor }
  } } }
}"#;
const CREATE: &str = r#"mutation LogTime($input: LogTimeInput!) {
  logTime(input: $input) {
    entry { id minutes }
    task { __typename id timeEntries(limit: 50) { entries { id minutes } nextCursor } }
  }
}"#;
const PARENT: &str = r#"fragment TimeEntriesParent on GraphqlSoupDocument {
  __typename id timeEntries(limit: 50) { entries { id } }
}"#;
const OWNER: &str = "model-runner";
/// Longer than a lease, so a claim taken before it has expired.
const LEASE_MS: i64 = 10_000;

/// One step of a history. `slot` names one of a few client-chosen ids.
#[derive(Clone, Debug)]
enum Action {
    /// The client creates a record: it is queued and shown at once. Under an
    /// id whose create is still queued, it is that create sent again.
    Create { slot: u8, minutes: u8 },
    /// The head create goes out: its attempt holds the claim until it settles.
    Dispatch,
    /// The server applies the head create; `answered` says whether its reply
    /// arrives (committing it) or is lost (leaving it to be sent again).
    Send { answered: bool, canonical: u8 },
    /// The client gives the head create up: the server refused it, or
    /// (`applied`) it ran out of attempts after the server had applied it.
    Refuse { applied: bool },
    /// The head create could not be sent and is put back for a later attempt.
    Retry,
    /// A server read of the list arrives, as a push or a refetch delivers it.
    Patch,
    /// Another client's record arrives in a server read.
    RemoteCreate { minutes: u8 },
    /// The connection drops: the claim on the head create expires.
    Reconnect,
    /// A reply to an attempt whose claim expired arrives late.
    LateReply,
    /// The page reloads: the engine reopens its storage.
    Reload,
}

fn action() -> impl Strategy<Value = Action> {
    prop_oneof![
        6 => (0u8..5, 1u8..90).prop_map(|(slot, minutes)| Action::Create { slot, minutes }),
        4 => Just(Action::Dispatch),
        5 => (any::<bool>(), 1u8..90)
            .prop_map(|(answered, canonical)| Action::Send { answered, canonical }),
        2 => any::<bool>().prop_map(|applied| Action::Refuse { applied }),
        2 => Just(Action::Retry),
        3 => Just(Action::Patch),
        1 => (1u8..90).prop_map(|minutes| Action::RemoteCreate { minutes }),
        2 => Just(Action::Reconnect),
        2 => Just(Action::LateReply),
        2 => Just(Action::Reload),
    ]
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    id: String,
    minutes: u8,
}

#[derive(Clone, Debug)]
struct Pending {
    transaction: u64,
    entry: Entry,
    /// A newer create under the same id was queued while this one was out.
    superseded: bool,
}

fn entry_json(entry: &Entry) -> Json {
    json!({"id": entry.id, "minutes": entry.minutes})
}

fn object(value: Json) -> Map<String, Json> {
    value.as_object().unwrap().clone()
}

fn query_variables() -> Map<String, Json> {
    object(json!({"input": {"entityType": "DOCUMENT", "entityId": "task-1"}}))
}

fn create_variables(entry: &Entry) -> Map<String, Json> {
    object(json!({"input": {"id": entry.id, "taskId": "task-1", "minutes": entry.minutes}}))
}

fn slot_id(slot: u8) -> String {
    format!("0196a000-0000-7000-8000-00000000000{slot}")
}

fn list_link(entry: &Entry) -> OptimisticLinkPatch {
    OptimisticLinkPatch {
        record_root: Some(RecordRoot {
            fragment_name: "TimeEntriesParent".into(),
            entity_key: EntityKey("GraphqlSoupDocument:task-1".into()),
        }),
        query: PARENT.into(),
        operation_name: None,
        variables_json: "{}".into(),
        path: vec![
            LinkPathSegment::Field {
                field: "timeEntries".into(),
            },
            LinkPathSegment::Field {
                field: "entries".into(),
            },
        ],
        operation: LinkOperation::PrependUnique {
            entity_key: EntityKey(format!("GraphqlTimeEntry:{}", entry.id).into()),
        },
    }
}

struct Scenario {
    engine: Engine<InMemoryStorage>,
    /// The server's list, newest first.
    server: Vec<Entry>,
    /// The server's list as the client last heard it.
    known: Vec<Entry>,
    /// Ids the client gave up; such an id is never created again.
    refused: BTreeSet<String>,
    /// Creates the client queued and the server has not answered, oldest first.
    pending: Vec<Pending>,
    claim: Option<MutationClaimToken>,
    /// The claim a dropped connection left behind, with its transaction.
    expired: Option<(u64, MutationClaimToken)>,
    /// What the list showed after the last step.
    shown: Vec<Entry>,
    remote: u32,
    now: i64,
}

impl Scenario {
    async fn new() -> Self {
        let mut scenario = Self {
            engine: Engine::new(InMemoryStorage::new()),
            server: vec![Entry {
                id: "entry-0".into(),
                minutes: 5,
            }],
            known: vec![],
            refused: BTreeSet::new(),
            pending: vec![],
            claim: None,
            expired: None,
            shown: vec![],
            remote: 0,
            now: 0,
        };
        scenario.write_server_list().await;
        scenario.check().await;
        scenario
    }

    async fn write_server_list(&mut self) {
        self.known = self.server.clone();
        let entries: Vec<_> = self.server.iter().map(entry_json).collect();
        self.engine
            .write_query(
                None,
                QUERY,
                Some("TaskTimeEntries"),
                &query_variables(),
                &json!({"user": {"id": "user-1", "soupEntity": {
                    "__typename": "GraphqlSoupDocument", "id": "task-1",
                    "timeEntries": {"entries": entries, "nextCursor": null},
                }}}),
                None,
            )
            .await
            .unwrap();
    }

    async fn read(&mut self) -> Vec<Entry> {
        let ReadResult::Hit { data, .. } = self
            .engine
            .read_query(Some(1), QUERY, Some("TaskTimeEntries"), &query_variables())
            .await
            .unwrap()
        else {
            panic!("the list must stay readable");
        };
        data["user"]["soupEntity"]["timeEntries"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| Entry {
                id: entry["id"].as_str().unwrap().into(),
                minutes: u8::try_from(entry["minutes"].as_u64().unwrap()).unwrap(),
            })
            .collect()
    }

    fn on_server(&self, id: &str) -> bool {
        self.server.iter().any(|entry| entry.id == id)
    }

    /// Every invariant a list must keep after any step.
    async fn check(&mut self) {
        let shown = self.read().await;
        let ids: Vec<&str> = shown.iter().map(|entry| entry.id.as_str()).collect();
        let unique: BTreeSet<&str> = ids.iter().copied().collect();
        assert_eq!(unique.len(), ids.len(), "a record shows twice: {ids:?}");

        let expected: BTreeSet<&str> = self
            .known
            .iter()
            .map(|entry| entry.id.as_str())
            .chain(self.pending.iter().map(|pending| pending.entry.id.as_str()))
            .collect();
        assert_eq!(
            unique, expected,
            "the list shows other records than it should"
        );

        for entry in &shown {
            // The newest queued create of an id is what the user typed last.
            let typed = self
                .pending
                .iter()
                .rev()
                .find(|pending| pending.entry.id == entry.id)
                .map(|pending| &pending.entry);
            let expected = typed
                .or_else(|| self.known.iter().find(|known| known.id == entry.id))
                .unwrap();
            assert_eq!(entry, expected, "a record shows a value nobody gave it");
        }

        // No flicker: a record that showed stays until the client gives it up.
        for before in &self.shown {
            assert!(
                unique.contains(before.id.as_str()) || self.refused.contains(&before.id),
                "{} went away without being given up",
                before.id
            );
        }

        let queued = self.engine.storage().load_mutation_queue().await.unwrap();
        assert_eq!(
            queued.iter().map(|entry| entry.id).collect::<Vec<_>>(),
            self.pending
                .iter()
                .map(|pending| pending.transaction)
                .collect::<Vec<_>>(),
            "the queue holds other creates than the client made"
        );
        self.shown = shown;
    }

    async fn claim(&mut self) -> Option<MutationClaimToken> {
        if self.claim.is_none() && !self.pending.is_empty() {
            let claimed = self
                .engine
                .claim_next_mutation(MutationClaimRequest {
                    owner: OWNER.into(),
                    now_ms: self.now,
                    lease_expires_at_ms: self.now + LEASE_MS,
                })
                .await
                .unwrap()
                .expect("the head create must be runnable");
            assert_eq!(claimed.queued.id, self.pending[0].transaction);
            self.claim = Some(MutationClaimToken {
                owner: OWNER.into(),
                generation: claimed.lease_generation,
            });
        }
        self.claim.clone()
    }

    /// The server applies a create at most once per id.
    fn apply_on_server(&mut self, entry: &Entry, canonical: u8) {
        if !self.on_server(&entry.id) {
            self.server.insert(
                0,
                Entry {
                    id: entry.id.clone(),
                    minutes: canonical,
                },
            );
        }
    }

    fn reply(&self, entry: &Entry) -> Json {
        let created = self
            .server
            .iter()
            .find(|server| server.id == entry.id)
            .unwrap();
        let entries: Vec<_> = self.server.iter().map(entry_json).collect();
        json!({"logTime": {
            "entry": entry_json(created),
            "task": {"__typename": "GraphqlSoupDocument", "id": "task-1",
                "timeEntries": {"entries": entries, "nextCursor": null}},
        }})
    }

    async fn step(&mut self, action: Action) {
        self.now += 1;
        match action {
            Action::Create { slot, minutes } => {
                let entry = Entry {
                    id: slot_id(slot),
                    minutes,
                };
                let queued = self
                    .pending
                    .iter()
                    .position(|pending| pending.entry.id == entry.id && !pending.superseded);
                // A new record never reuses an id the list knows or gave up.
                if queued.is_none()
                    && (self.on_server(&entry.id) || self.refused.contains(&entry.id))
                {
                    return;
                }
                let (transaction, _) = self
                    .engine
                    .begin_optimistic_write(
                        None,
                        BeginOptimisticWrite {
                            client_metadata: None,
                            identity_bindings: &[],
                            uuid: &entry.id,
                            query: CREATE,
                            operation_name: Some("LogTime"),
                            variables: &create_variables(&entry),
                            data: &json!({"logTime": {
                                "entry": entry_json(&entry),
                                "task": {"__typename": "GraphqlSoupDocument", "id": "task-1"},
                            }}),
                            link_patches: &[list_link(&entry)],
                            revalidations: &[],
                            created_at_ms: self.now,
                        },
                    )
                    .await
                    .unwrap();
                match queued {
                    // The one out with the server stays ahead of the new one.
                    Some(0) if self.claim.is_some() => self.pending[0].superseded = true,
                    Some(replaced) => {
                        self.pending.remove(replaced);
                    }
                    None => {}
                }
                self.pending.push(Pending {
                    transaction,
                    entry,
                    superseded: false,
                });
            }
            Action::Dispatch => {
                self.claim().await;
            }
            Action::Send {
                answered,
                canonical,
            } => {
                let Some(claim) = self.claim().await else {
                    return;
                };
                let pending = self.pending[0].clone();
                self.apply_on_server(&pending.entry, canonical);
                if answered {
                    self.engine
                        .commit_optimistic_write(
                            pending.transaction,
                            claim,
                            CREATE,
                            Some("LogTime"),
                            &create_variables(&pending.entry),
                            &self.reply(&pending.entry),
                        )
                        .await
                        .unwrap();
                    self.known = self.server.clone();
                    self.pending.remove(0);
                    self.claim = None;
                } else {
                    self.defer(pending.transaction, claim).await;
                }
            }
            Action::Refuse { applied } => {
                let Some(head) = self.pending.first().cloned() else {
                    return;
                };
                let claim = self.claim().await.unwrap();
                if applied {
                    self.apply_on_server(&head.entry, head.entry.minutes);
                }
                self.engine
                    .rollback_optimistic_write(head.transaction, claim)
                    .await
                    .unwrap();
                // A newer create under the id keeps the record on the list.
                if !head.superseded {
                    self.refused.insert(head.entry.id);
                }
                self.pending.remove(0);
                self.claim = None;
            }
            Action::Retry => {
                if let Some(claim) = self.claim().await {
                    self.defer(self.pending[0].transaction, claim).await;
                }
            }
            Action::Patch => self.write_server_list().await,
            Action::RemoteCreate { minutes } => {
                self.remote += 1;
                self.server.insert(
                    0,
                    Entry {
                        id: format!("remote-{}", self.remote),
                        minutes,
                    },
                );
                self.write_server_list().await;
            }
            Action::Reconnect => {
                if let Some(claim) = self.claim.take() {
                    self.expired = Some((self.pending[0].transaction, claim));
                    self.now += 2 * LEASE_MS;
                }
            }
            Action::LateReply => {
                let Some((transaction, expired)) = self.expired.clone() else {
                    return;
                };
                let head = self.pending.first().cloned();
                let Some(head) = head.filter(|head| head.transaction == transaction) else {
                    return;
                };
                // Only a reply to an attempt another one has replaced is late.
                let Some(current) = self.claim().await else {
                    return;
                };
                if current.generation == expired.generation {
                    return;
                }
                self.apply_on_server(&head.entry, head.entry.minutes);
                let result = self
                    .engine
                    .commit_optimistic_write(
                        transaction,
                        expired,
                        CREATE,
                        Some("LogTime"),
                        &create_variables(&head.entry),
                        &self.reply(&head.entry),
                    )
                    .await;
                assert!(
                    matches!(result, Err(EngineError::StaleMutationClaim(_))),
                    "a late reply was accepted: {result:?}"
                );
            }
            Action::Reload => {
                self.engine = Engine::new(self.engine.storage().clone());
                self.claim = None;
                self.now += 2 * LEASE_MS;
            }
        }
    }

    async fn defer(&mut self, transaction: u64, claim: MutationClaimToken) {
        let deferred = self
            .engine
            .defer_optimistic_write(transaction, claim, self.now + 2, "retry".into(), false)
            .await
            .unwrap();
        // A create a newer one replaced is dropped, never sent again.
        let superseded = self.pending[0].superseded;
        assert_eq!(
            matches!(deferred, DeferOptimisticWriteResult::DiscardedSuperseded(_)),
            superseded
        );
        if superseded {
            self.pending.remove(0);
        }
        self.claim = None;
        self.now += 3;
    }
}

async fn run(actions: Vec<Action>) {
    let mut scenario = Scenario::new().await;
    for action in actions {
        scenario.step(action).await;
        scenario.check().await;
    }
    // Every create left is sent until the server answers it.
    while !scenario.pending.is_empty() {
        scenario
            .step(Action::Send {
                answered: true,
                canonical: 1,
            })
            .await;
        scenario.check().await;
    }
    scenario.step(Action::Reload).await;
    scenario.check().await;
    // Settled, the list is the server's list, in the server's order.
    scenario.step(Action::Patch).await;
    scenario.check().await;
    assert_eq!(scenario.shown, scenario.server);
}

proptest! {
    #[test]
    fn a_created_record_shows_once_until_it_is_refused(
        actions in proptest::collection::vec(action(), 1..61),
    ) {
        block_on(run(actions));
    }
}
