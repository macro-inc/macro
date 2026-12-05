use std::collections::{BTreeMap, HashMap, HashSet};
use std::convert::Infallible;
use std::sync::Mutex;

use chrono::{DateTime, TimeZone, Utc};

use super::*;
use crate::domain::model::{EntryWrite, MatchedLevel, PolicyEntry, SessionEntry};
use crate::domain::ports::{PolicyAgent, ResolutionInputs};
use crate::domain::resolve::test::{catalog, entity_kind, kind, method};
use crate::outbound::memory_catalog::MemoryCatalog;

const ALICE: &str = "macro|alice@macro.com";
const BOB: &str = "macro|bob@macro.com";

fn user(id: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap()
}

/// An agent nobody can use.
const STRANGER: BotId = BotId::new_from_uuid(macro_uuid::Uuid::from_u128(0x5));

#[derive(Default)]
struct State {
    /// Policy id to (owner, entries by target).
    policies: HashMap<PolicyId, (String, BTreeMap<Target, PolicyEntry>)>,
    /// (person, agent) to (policy, since).
    agents: HashMap<(String, BotId), (PolicyId, DateTime<Utc>)>,
    /// (session, person, method) to state.
    sessions: HashMap<(AgentSessionId, String, MethodKey), PermissionState>,
    /// Every write, so tests can see that reads write nothing.
    writes: usize,
    clock: i64,
}

impl State {
    fn tick(&mut self) -> DateTime<Utc> {
        self.clock += 1;
        Utc.timestamp_opt(1_800_000_000 + self.clock, 0).unwrap()
    }

    fn entries(&self, policy: PolicyId) -> Vec<PolicyEntry> {
        self.policies
            .get(&policy)
            .map(|(_, entries)| entries.values().cloned().collect())
            .unwrap_or_default()
    }

    fn new_policy(&mut self, user: &str) -> PolicyId {
        let policy = PolicyId::generate();
        self.policies
            .insert(policy, (user.to_owned(), BTreeMap::new()));
        self.writes += 1;
        policy
    }

    fn point(&mut self, user: &str, agent: BotId, policy: PolicyId) {
        let since = self.tick();
        self.agents
            .insert((user.to_owned(), agent), (policy, since));
        self.writes += 1;
    }

    fn shared(&self, policy: PolicyId, besides: BotId) -> bool {
        self.agents
            .iter()
            .any(|((_, agent), (on, _))| *on == policy && *agent != besides)
    }
}

/// The store's contract, in memory, scoped by person like the Postgres one.
#[derive(Default)]
struct FakeStore(Mutex<State>);

impl FakeStore {
    fn writes(&self) -> usize {
        self.0.lock().unwrap().writes
    }
}

impl PolicyStore for &'static FakeStore {
    type Err = Infallible;

    async fn resolution_inputs(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        session: Option<AgentSessionId>,
        methods: &[MethodKey],
    ) -> Result<ResolutionInputs, Infallible> {
        let state = self.0.lock().unwrap();
        let policy = state
            .agents
            .get(&(user.to_string(), agent))
            .map(|(policy, _)| state.entries(*policy))
            .unwrap_or_default();
        let session = methods
            .iter()
            .filter_map(|method| {
                let session = session?;
                state
                    .sessions
                    .get(&(session, user.to_string(), method.clone()))
                    .map(|state| SessionEntry {
                        method: method.clone(),
                        state: *state,
                    })
            })
            .collect();
        Ok(ResolutionInputs { policy, session })
    }

    async fn ensure_agent_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<PolicyId, Infallible> {
        let mut state = self.0.lock().unwrap();
        if let Some((policy, _)) = state.agents.get(&(user.to_string(), agent)) {
            return Ok(*policy);
        }
        let policy = state.new_policy(user.as_ref());
        state.point(user.as_ref(), agent, policy);
        Ok(policy)
    }

    async fn agent_policy(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<Option<StoredAgentPolicy>, Infallible> {
        let state = self.0.lock().unwrap();
        let Some((policy, _)) = state.agents.get(&(user.to_string(), agent)) else {
            return Ok(None);
        };
        let agents = state
            .agents
            .iter()
            .filter(|((owner, _), (on, _))| owner == user.as_ref() && on == policy)
            .map(|((_, agent), (_, since))| PolicyAgent {
                agent: *agent,
                since: *since,
            })
            .collect();
        Ok(Some(StoredAgentPolicy {
            policy_id: *policy,
            entries: state.entries(*policy),
            agents,
        }))
    }

    async fn write_entries<Plan>(
        &self,
        user: &MacroUserIdStr<'static>,
        policy: PolicyId,
        set_by: SetBy,
        plan: Plan,
    ) -> Result<WriteOutcome, Infallible>
    where
        Plan: FnOnce(&[PolicyEntry]) -> Result<Vec<EntryWrite>, PermissionError> + Send,
    {
        let mut state = self.0.lock().unwrap();
        let owned =
            matches!(state.policies.get(&policy), Some((owner, _)) if owner == user.as_ref());
        if !owned {
            return Ok(WriteOutcome::NotFound);
        }

        let writes = match plan(&state.entries(policy)) {
            Ok(writes) => writes,
            Err(error) => return Ok(WriteOutcome::Refused(error)),
        };
        let updated_at = state.tick();
        state.writes += 1;
        let Some((_, entries)) = state.policies.get_mut(&policy) else {
            return Ok(WriteOutcome::NotFound);
        };
        for write in writes {
            match write {
                EntryWrite::Set { target, state } => {
                    entries.insert(
                        target.clone(),
                        PolicyEntry {
                            target,
                            state,
                            set_by,
                            updated_at,
                        },
                    );
                }
                EntryWrite::Clear(target) => {
                    entries.remove(&target);
                }
            }
        }
        Ok(WriteOutcome::Written(state.entries(policy)))
    }

    async fn set_session_entries(
        &self,
        user: &MacroUserIdStr<'static>,
        session: AgentSessionId,
        methods: &[MethodKey],
        permission: PermissionState,
        _set_by: SetBy,
    ) -> Result<(), Infallible> {
        let mut state = self.0.lock().unwrap();
        state.writes += 1;
        for method in methods {
            state
                .sessions
                .insert((session, user.to_string(), method.clone()), permission);
        }
        Ok(())
    }

    async fn point_agent(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
        policy: PolicyId,
    ) -> Result<(), Infallible> {
        let mut state = self.0.lock().unwrap();
        let previous = state
            .agents
            .get(&(user.to_string(), agent))
            .map(|(policy, _)| *policy);
        if previous == Some(policy) {
            return Ok(());
        }
        state.point(user.as_ref(), agent, policy);
        if let Some(previous) = previous
            && !state.agents.values().any(|(on, _)| *on == previous)
        {
            state.policies.remove(&previous);
        }
        Ok(())
    }

    async fn detach_agent(
        &self,
        user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<PolicyId, Infallible> {
        let mut state = self.0.lock().unwrap();
        let Some((current, _)) = state.agents.get(&(user.to_string(), agent)).copied() else {
            let policy = state.new_policy(user.as_ref());
            state.point(user.as_ref(), agent, policy);
            return Ok(policy);
        };
        if !state.shared(current, agent) {
            return Ok(current);
        }
        let entries = state
            .policies
            .get(&current)
            .map(|(_, entries)| entries.clone())
            .unwrap_or_default();
        let copy = state.new_policy(user.as_ref());
        if let Some((_, copied)) = state.policies.get_mut(&copy) {
            *copied = entries;
        }
        state.point(user.as_ref(), agent, copy);
        Ok(copy)
    }
}

/// Everyone can use every agent but [`STRANGER`].
struct FakeAgents;

impl AgentDirectory for FakeAgents {
    type Err = Infallible;

    async fn usable(
        &self,
        _user: &MacroUserIdStr<'static>,
        agent: BotId,
    ) -> Result<bool, Infallible> {
        Ok(agent != STRANGER)
    }
}

type Service = AgentPermissionsService<&'static FakeStore, MemoryCatalog, FakeAgents>;

fn service() -> (Service, &'static FakeStore) {
    let store: &'static FakeStore = Box::leak(Box::default());
    (
        AgentPermissionsService::new(store, catalog(), FakeAgents),
        store,
    )
}

fn set(target: Target, state: PermissionState) -> EntrySet {
    EntrySet { target, state }
}

fn changes(set: Vec<EntrySet>, clear: Vec<Target>) -> EntryChanges {
    EntryChanges { set, clear }
}

fn scope(agent: BotId, session: Option<AgentSessionId>) -> ResolveScope {
    ResolveScope { agent, session }
}

async fn resolve_one(
    service: &Service,
    who: &'static str,
    agent: BotId,
    session: Option<AgentSessionId>,
    method: &str,
) -> (PermissionState, MatchedLevel) {
    let resolved = service
        .resolve(&user(who), scope(agent, session), &[method.to_owned()])
        .await
        .unwrap();
    (resolved[0].state, resolved[0].matched)
}

#[tokio::test]
async fn resolving_an_agent_without_a_policy_writes_nothing() {
    let (service, store) = service();

    let resolved = service
        .resolve(
            &user(ALICE),
            scope(BotId::TEST_A, Some(AgentSessionId::TEST_A)),
            &["Task.rename".to_owned(), "Task.archive".to_owned()],
        )
        .await
        .unwrap();

    assert_eq!(
        resolved
            .iter()
            .map(|r| (r.method.as_str(), r.state, r.matched))
            .collect::<Vec<_>>(),
        vec![
            ("Task.rename", PermissionState::Allow, MatchedLevel::Default),
            (
                "Task.archive",
                PermissionState::Deny,
                MatchedLevel::UnknownMethod
            ),
        ]
    );
    assert_eq!(store.writes(), 0);
}

#[tokio::test]
async fn an_allow_for_the_session_outranks_the_policy_in_that_session_only() {
    let (service, _) = service();
    let policy = service
        .agent_policy(&user(ALICE), BotId::TEST_A)
        .await
        .unwrap()
        .policy_id;
    service
        .edit_policy(
            &user(ALICE),
            SetBy::Person,
            policy,
            changes(vec![set(kind(Kind::Send), PermissionState::Ask)], vec![]),
        )
        .await
        .unwrap();

    service
        .allow_for_session(
            &user(ALICE),
            AgentSessionId::TEST_A,
            &["messages.send".to_owned()],
        )
        .await
        .unwrap();

    assert_eq!(
        resolve_one(
            &service,
            ALICE,
            BotId::TEST_A,
            Some(AgentSessionId::TEST_A),
            "messages.send"
        )
        .await,
        (PermissionState::Allow, MatchedLevel::Session)
    );
    assert_eq!(
        resolve_one(
            &service,
            ALICE,
            BotId::TEST_A,
            Some(AgentSessionId::TEST_B),
            "messages.send"
        )
        .await,
        (PermissionState::Ask, MatchedLevel::Kind)
    );
    // Someone else's resolution in the same session doesn't read Alice's answer.
    assert_eq!(
        resolve_one(
            &service,
            BOB,
            BotId::TEST_A,
            Some(AgentSessionId::TEST_A),
            "messages.send"
        )
        .await,
        (PermissionState::Allow, MatchedLevel::Default)
    );
}

#[tokio::test]
async fn allowing_an_unknown_method_for_the_session_is_refused() {
    let (service, store) = service();
    let refused = service
        .allow_for_session(
            &user(ALICE),
            AgentSessionId::TEST_A,
            &["messages.send".to_owned(), "Task.archive".to_owned()],
        )
        .await;
    assert!(matches!(
        refused,
        Err(PermissionError::UnknownTarget(targets)) if targets == vec![method("Task.archive")]
    ));
    assert_eq!(store.writes(), 0);
}

#[tokio::test]
async fn agents_sharing_a_policy_change_together() {
    let (service, _) = service();
    let alice = user(ALICE);

    service.agent_policy(&alice, BotId::TEST_A).await.unwrap();
    let follower = service
        .choose_policy(
            &alice,
            SetBy::Person,
            BotId::TEST_B,
            PolicyChoice::Follow(BotId::TEST_A),
        )
        .await
        .unwrap();
    assert_eq!(follower.shared_with, vec![BotId::TEST_A]);
    assert_eq!(follower.follows_agent_id, Some(BotId::TEST_A));

    let leader = service.agent_policy(&alice, BotId::TEST_A).await.unwrap();
    assert_eq!(leader.policy_id, follower.policy_id);
    assert_eq!(leader.shared_with, vec![BotId::TEST_B]);
    assert_eq!(leader.follows_agent_id, None);

    // A change through either agent's policy applies to both.
    service
        .edit_policy(
            &alice,
            SetBy::Person,
            follower.policy_id,
            changes(
                vec![set(method("Task.delete"), PermissionState::Deny)],
                vec![],
            ),
        )
        .await
        .unwrap();
    for agent in [BotId::TEST_A, BotId::TEST_B] {
        assert_eq!(
            resolve_one(&service, ALICE, agent, None, "Task.delete").await,
            (PermissionState::Deny, MatchedLevel::Method)
        );
    }

    // An agent tightening the shared policy tightens it for both too.
    service
        .tighten(
            &alice,
            BotId::TEST_B,
            vec![set(kind(Kind::Send), PermissionState::Ask)],
        )
        .await
        .unwrap();
    assert_eq!(
        resolve_one(&service, ALICE, BotId::TEST_A, None, "messages.send").await,
        (PermissionState::Ask, MatchedLevel::Kind)
    );
}

#[tokio::test]
async fn switching_to_its_own_policy_copies_what_it_followed() {
    let (service, _) = service();
    let alice = user(ALICE);

    let leader = service.agent_policy(&alice, BotId::TEST_A).await.unwrap();
    service
        .edit_policy(
            &alice,
            SetBy::Person,
            leader.policy_id,
            changes(vec![set(kind(Kind::Delete), PermissionState::Deny)], vec![]),
        )
        .await
        .unwrap();
    service
        .choose_policy(
            &alice,
            SetBy::Person,
            BotId::TEST_B,
            PolicyChoice::Follow(BotId::TEST_A),
        )
        .await
        .unwrap();

    let own = service
        .choose_policy(&alice, SetBy::Person, BotId::TEST_B, PolicyChoice::Own)
        .await
        .unwrap();
    assert_ne!(own.policy_id, leader.policy_id);
    assert_eq!(own.shared_with, Vec::<BotId>::new());
    assert_eq!(own.follows_agent_id, None);
    assert_eq!(
        own.entries
            .iter()
            .map(|e| (&e.target, e.state))
            .collect::<Vec<_>>(),
        vec![(&kind(Kind::Delete), PermissionState::Deny)]
    );

    // From now on they change apart.
    service
        .edit_policy(
            &alice,
            SetBy::Person,
            own.policy_id,
            changes(vec![], vec![kind(Kind::Delete)]),
        )
        .await
        .unwrap();
    assert_eq!(
        resolve_one(&service, ALICE, BotId::TEST_B, None, "Task.delete").await,
        (PermissionState::Allow, MatchedLevel::Default)
    );
    assert_eq!(
        resolve_one(&service, ALICE, BotId::TEST_A, None, "Task.delete").await,
        (PermissionState::Deny, MatchedLevel::Kind)
    );

    // Already its own: nothing changes.
    let again = service
        .choose_policy(&alice, SetBy::Person, BotId::TEST_B, PolicyChoice::Own)
        .await
        .unwrap();
    assert_eq!(again.policy_id, own.policy_id);
}

#[tokio::test]
async fn only_a_person_chooses_a_policy() {
    let (service, store) = service();
    let refused = service
        .choose_policy(
            &user(ALICE),
            SetBy::Agent,
            BotId::TEST_B,
            PolicyChoice::Follow(BotId::TEST_A),
        )
        .await;
    assert!(matches!(refused, Err(PermissionError::NeedsPerson)));

    let refused = service
        .choose_policy(
            &user(ALICE),
            SetBy::Person,
            BotId::TEST_A,
            PolicyChoice::Follow(BotId::TEST_A),
        )
        .await;
    assert!(matches!(refused, Err(PermissionError::Invalid(_))));
    assert_eq!(store.writes(), 0);
}

#[tokio::test]
async fn an_agent_nobody_can_use_has_no_policy_to_read_or_follow() {
    let (service, store) = service();
    let alice = user(ALICE);

    assert!(matches!(
        service.agent_policy(&alice, STRANGER).await,
        Err(PermissionError::NotFound)
    ));
    assert!(matches!(
        service
            .choose_policy(
                &alice,
                SetBy::Person,
                BotId::TEST_A,
                PolicyChoice::Follow(STRANGER)
            )
            .await,
        Err(PermissionError::NotFound)
    ));
    assert_eq!(store.writes(), 0);
}

#[tokio::test]
async fn each_person_has_their_own_policies() {
    let (service, _) = service();

    let alices = service
        .agent_policy(&user(ALICE), BotId::TEST_A)
        .await
        .unwrap();
    let bobs = service
        .agent_policy(&user(BOB), BotId::TEST_A)
        .await
        .unwrap();
    assert_ne!(alices.policy_id, bobs.policy_id);

    service
        .edit_policy(
            &user(ALICE),
            SetBy::Person,
            alices.policy_id,
            changes(vec![set(kind(Kind::Write), PermissionState::Deny)], vec![]),
        )
        .await
        .unwrap();
    assert_eq!(
        resolve_one(&service, BOB, BotId::TEST_A, None, "tasks.create").await,
        (PermissionState::Allow, MatchedLevel::Default)
    );

    // Bob can't edit Alice's policy by its id, as a person or an agent.
    for set_by in [SetBy::Person, SetBy::Agent] {
        let refused = service
            .edit_policy(
                &user(BOB),
                set_by,
                alices.policy_id,
                changes(vec![set(kind(Kind::Write), PermissionState::Deny)], vec![]),
            )
            .await;
        assert!(
            matches!(refused, Err(PermissionError::NotFound)),
            "{set_by:?}"
        );
    }
}

#[tokio::test]
async fn an_agent_tightens_but_never_loosens() {
    let (service, _) = service();
    let alice = user(ALICE);
    let policy = service
        .agent_policy(&alice, BotId::TEST_A)
        .await
        .unwrap()
        .policy_id;
    service
        .edit_policy(
            &alice,
            SetBy::Person,
            policy,
            changes(
                vec![
                    set(entity_kind("crm", Kind::Read), PermissionState::Deny),
                    set(method("Task.rename"), PermissionState::Allow),
                ],
                vec![],
            ),
        )
        .await
        .unwrap();

    let tightened = service
        .tighten(
            &alice,
            BotId::TEST_A,
            vec![set(method("Task.rename"), PermissionState::Ask)],
        )
        .await
        .unwrap();
    let rename = tightened
        .entries
        .iter()
        .find(|entry| entry.target == method("Task.rename"))
        .unwrap();
    assert_eq!(
        (rename.state, rename.set_by),
        (PermissionState::Ask, SetBy::Agent)
    );

    let refused = service
        .tighten(
            &alice,
            BotId::TEST_A,
            vec![set(method("crm.list"), PermissionState::Ask)],
        )
        .await;
    assert!(matches!(
        refused,
        Err(PermissionError::WouldLoosen(targets)) if targets == vec![method("crm.list")]
    ));

    let refused = service
        .edit_policy(
            &alice,
            SetBy::Agent,
            policy,
            changes(vec![], vec![method("Task.rename")]),
        )
        .await;
    assert!(matches!(refused, Err(PermissionError::NeedsPerson)));
    assert_eq!(
        resolve_one(&service, ALICE, BotId::TEST_A, None, "Task.rename").await,
        (PermissionState::Ask, MatchedLevel::Method)
    );
}

#[tokio::test]
async fn macro_resolves_through_one_row_under_either_id() {
    let (service, _) = service();
    let alice = user(ALICE);

    let view = service.agent_policy(&alice, MACRO_AI_BOT_ID).await.unwrap();
    assert_eq!(view.agent_id, MACRO_NEW_BOT_ID);
    service
        .edit_policy(
            &alice,
            SetBy::Person,
            view.policy_id,
            changes(vec![set(kind(Kind::Send), PermissionState::Deny)], vec![]),
        )
        .await
        .unwrap();

    for agent in [MACRO_AI_BOT_ID, MACRO_NEW_BOT_ID] {
        assert_eq!(
            resolve_one(&service, ALICE, agent, None, "messages.send").await,
            (PermissionState::Deny, MatchedLevel::Kind)
        );
    }
}

#[tokio::test]
async fn too_many_methods_are_refused() {
    let (service, _) = service();
    let methods = vec!["tasks.list".to_owned(); MAX_METHODS + 1];
    assert!(matches!(
        service
            .resolve(&user(ALICE), scope(BotId::TEST_A, None), &methods)
            .await,
        Err(PermissionError::Invalid(_))
    ));
}

#[test]
fn the_catalog_lists_every_kind_and_entity() {
    let (service, _) = service();
    let view = service.catalog();
    assert_eq!(
        view.kinds,
        vec![Kind::Read, Kind::Write, Kind::Send, Kind::Delete]
    );
    assert_eq!(
        view.entities
            .iter()
            .map(|entity| entity.entity.as_str())
            .collect::<HashSet<_>>(),
        HashSet::from(["tasks", "crm", "messages"])
    );
}
