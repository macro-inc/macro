use super::{
    agent_fakes::*,
    fakes::{FakeAvailability, FakeProvider, FakeRepository},
};
use chrono::Utc;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use passwords_core::{
    agent::{DirectoryAgent, service::AgentVaultService},
    models::*,
    service::PasswordService,
};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize},
    },
};
use uuid::Uuid;

pub(crate) const TEAM: TeamId = TeamId(Uuid::from_u128(0x7e));
pub(crate) const AGENT: &str = "macro|agent@example.test";
pub(crate) const HUMAN: &str = "macro|human@example.test";
pub(crate) const ADMIN: &str = "macro|admin@example.test";

pub(crate) fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

/// One composed agent service over fakes, with the agent admitted, both
/// flags on and the provider configured.
pub(crate) struct Vault {
    pub(crate) service: AgentVaultService,
    pub(crate) items: Arc<FakeRepository>,
    pub(crate) provider: Arc<FakeProvider>,
    pub(crate) agents: Arc<FakeAgents>,
    pub(crate) directory: Arc<FakeDirectory>,
    pub(crate) availability: Arc<FakeAgentAvailability>,
    pub(crate) sink: Arc<FakeSink>,
    pub(crate) channels: Arc<FakeChannels>,
    pub(crate) changes: Arc<FakeChanges>,
}

pub(crate) fn vault() -> Vault {
    let items = Arc::new(FakeRepository::new());
    items.agents.lock().unwrap().insert(AGENT.into());
    items
        .agent_owners
        .lock()
        .unwrap()
        .insert((TEAM, AGENT.into()), HUMAN.into());
    items
        .memberships
        .lock()
        .unwrap()
        .insert(HUMAN.into(), vec![TEAM]);
    items
        .memberships
        .lock()
        .unwrap()
        .insert(ADMIN.into(), vec![TEAM]);
    items.admins.lock().unwrap().insert((ADMIN.into(), TEAM));
    let provider = Arc::new(FakeProvider::new());
    let agents = Arc::new(FakeAgents {
        items: items.clone(),
        rows: Mutex::new(HashMap::new()),
        audits: Mutex::new(vec![]),
        events: Mutex::new(vec![]),
        delivered: Mutex::new(vec![]),
        calls: AtomicUsize::new(0),
        admins: Mutex::new(vec![user(ADMIN)]),
        publishers: Mutex::new(HashMap::new()),
        retired: Mutex::new(vec![]),
        deferred: Mutex::new(vec![]),
        credential_events: Mutex::new(vec![]),
        credential_requests: Mutex::new(HashMap::new()),
        request_events: Mutex::new(vec![]),
    });
    let channels = Arc::new(FakeChannels {
        participants: Mutex::new(HashMap::new()),
        teams: Mutex::new(HashMap::new()),
    });
    let changes = Arc::new(FakeChanges::default());
    let directory = Arc::new(FakeDirectory {
        agent: Mutex::new(Some(DirectoryAgent {
            agent_user_id: user(AGENT),
            team_id: TEAM,
            owner_user_id: user(HUMAN),
            enabled: true,
            computer_live: true,
        })),
        calls: AtomicUsize::new(0),
        revoke_after: Mutex::new(None),
    });
    let availability = Arc::new(FakeAgentAvailability {
        enabled: AtomicBool::new(true),
        configured: AtomicBool::new(true),
        disabled_for: Mutex::new(vec![]),
        evaluated: Mutex::new(vec![]),
    });
    let sink = Arc::new(FakeSink {
        delivered: Mutex::new(vec![]),
        credential_hints: Mutex::new(vec![]),
        failing: Mutex::new(vec![]),
        request_facts: Mutex::new(vec![]),
    });
    let service = AgentVaultService {
        vault: Arc::new(PasswordService {
            setup: Arc::new(crate::test_support::fakes::NoSetup),
            changes: changes.clone(),
            repository: items.clone(),
            provider: provider.clone(),
            availability: Arc::new(FakeAvailability),
        }),
        agents: agents.clone(),
        requests: agents.clone(),
        channels: channels.clone(),
        directory: directory.clone(),
        availability: availability.clone(),
        events: sink.clone(),
        clock: Arc::new(Utc::now),
    };
    Vault {
        service,
        items,
        provider,
        agents,
        directory,
        availability,
        sink,
        channels,
        changes,
    }
}
