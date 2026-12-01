use std::sync::{Arc, Mutex};

use super::*;
use agent_credentials::FakeAgentCreators;
use hosted_runtimes::domain::ids::ComputerId;

const TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);
const OTHER_TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00bb);

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn agent() -> MacroUserIdStr<'static> {
    user("macro|sam-rivera-abc123@agents.macro.invalid")
}

fn admin() -> MacroUserIdStr<'static> {
    user("macro|admin@example.com")
}

fn facts() -> AgentAccountFacts {
    AgentAccountFacts {
        team_id: TEAM,
        is_agent: true,
        member: true,
        created_by: Some(admin()),
        created_by_is_agent: false,
    }
}

#[derive(Debug, thiserror::Error)]
#[error("storage is down")]
struct Down;

#[derive(Clone, Default)]
struct FakeAccounts {
    facts: Option<AgentAccountFacts>,
    down: bool,
    reads: Arc<Mutex<u32>>,
}

impl AgentAccounts for FakeAccounts {
    type Err = Down;

    async fn account_facts(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<AgentAccountFacts>, Down> {
        *self.reads.lock().unwrap() += 1;
        if self.down {
            return Err(Down);
        }
        Ok(self.facts.clone())
    }
}

#[derive(Clone, Default)]
struct FakeComputers {
    live: bool,
    down: bool,
    calls: Arc<Mutex<u32>>,
}

impl ComputerAgents for FakeComputers {
    type Error = Down;

    async fn agent_of(&self, _: ComputerId) -> Result<Option<MacroUserIdStr<'static>>, Down> {
        unreachable!("admission looks computers up by agent")
    }

    async fn computer_for_agent(
        &self,
        _: Uuid,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, Down> {
        unreachable!("admission asks only whether one is live")
    }

    async fn has_live_computer(&self, _: Uuid, _: &MacroUserIdStr<'_>) -> Result<bool, Down> {
        *self.calls.lock().unwrap() += 1;
        if self.down {
            return Err(Down);
        }
        Ok(self.live)
    }

    async fn live_computer_of_agent(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, Down> {
        unreachable!("admission asks only whether one is live")
    }
}

fn admission(
    accounts: FakeAccounts,
    computers: FakeComputers,
) -> AgentAdmission<FakeAccounts, FakeComputers, FakeAgentCreators> {
    AgentAdmission::new(accounts, computers, FakeAgentCreators::default())
}

fn running() -> FakeComputers {
    FakeComputers {
        live: true,
        ..FakeComputers::default()
    }
}

#[tokio::test]
async fn an_agent_of_the_team_with_a_running_computer_is_admitted_with_its_creator() {
    let admitted = admission(
        FakeAccounts {
            facts: Some(facts()),
            down: false,
            reads: Arc::default(),
        },
        running(),
    )
    .admit(&agent(), TEAM)
    .await
    .unwrap();

    assert_eq!(
        admitted,
        AdmittedAgent {
            agent_user_id: agent(),
            team_id: TEAM,
            responsible_human_user_id: admin(),
        }
    );
}

#[test]
fn each_missing_fact_is_its_own_refusal() {
    let decided = |account: Option<AgentAccountFacts>, live: bool| {
        decide(&agent(), TEAM, account, None, live)
    };
    let ready = true;
    let cases = [
        (None, ready, NotAdmitted::NotAnAgent),
        (
            Some(AgentAccountFacts {
                is_agent: false,
                ..facts()
            }),
            ready,
            NotAdmitted::NotAnAgent,
        ),
        (
            Some(AgentAccountFacts {
                team_id: OTHER_TEAM,
                ..facts()
            }),
            ready,
            NotAdmitted::OtherTeam,
        ),
        (
            Some(AgentAccountFacts {
                member: false,
                ..facts()
            }),
            ready,
            NotAdmitted::NotAMember,
        ),
        (
            Some(AgentAccountFacts {
                created_by: None,
                ..facts()
            }),
            ready,
            NotAdmitted::NoResponsibleHuman,
        ),
        (
            Some(AgentAccountFacts {
                created_by_is_agent: true,
                ..facts()
            }),
            ready,
            NotAdmitted::NoResponsibleHuman,
        ),
        (Some(facts()), false, NotAdmitted::NoLiveComputer),
    ];
    for (account, computer, refused) in cases {
        assert_eq!(decided(account, computer), Err(refused));
    }
}

#[tokio::test]
async fn an_account_that_is_not_admitted_is_refused_before_any_computer_lookup() {
    let computers = running();
    let refused = admission(
        FakeAccounts {
            facts: Some(AgentAccountFacts {
                team_id: OTHER_TEAM,
                ..facts()
            }),
            down: false,
            reads: Arc::default(),
        },
        computers.clone(),
    )
    .admit(&agent(), TEAM)
    .await;

    assert!(matches!(
        refused,
        Err(AdmissionError::NotAdmitted(NotAdmitted::OtherTeam))
    ));
    assert_eq!(*computers.calls.lock().unwrap(), 0);
}

#[tokio::test]
async fn any_dependency_failing_is_unavailable_never_admitted() {
    let up = FakeAccounts {
        facts: Some(facts()),
        down: false,
        reads: Arc::default(),
    };
    let cases = [
        (
            FakeAccounts {
                facts: Some(facts()),
                down: true,
                reads: Arc::default(),
            },
            running(),
        ),
        (
            up,
            FakeComputers {
                down: true,
                ..running()
            },
        ),
    ];
    for (accounts, computers) in cases {
        assert!(matches!(
            admission(accounts, computers).admit(&agent(), TEAM).await,
            Err(AdmissionError::Unavailable)
        ));
    }
}

#[tokio::test]
async fn resolving_an_account_admits_it_to_its_own_team_or_finds_no_agent() {
    let up = |facts: Option<AgentAccountFacts>| FakeAccounts {
        facts,
        down: false,
        reads: Arc::default(),
    };

    let resolved = admission(up(Some(facts())), running())
        .resolve(&agent())
        .await
        .unwrap();
    assert_eq!(
        resolved,
        Some(AdmittedAgent {
            agent_user_id: agent(),
            team_id: TEAM,
            responsible_human_user_id: admin(),
        })
    );

    assert_eq!(
        admission(up(None), running())
            .resolve(&agent())
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        admission(up(Some(facts())), FakeComputers::default())
            .resolve(&agent())
            .await
            .unwrap(),
        None
    );
    assert!(matches!(
        admission(
            FakeAccounts {
                facts: Some(facts()),
                down: true,
                reads: Arc::default(),
            },
            running()
        )
        .resolve(&agent())
        .await,
        Err(AdmissionError::Unavailable)
    ));
}

#[tokio::test]
async fn resolving_reads_the_account_once() {
    let accounts = FakeAccounts {
        facts: Some(facts()),
        down: false,
        reads: Arc::default(),
    };
    let reads = accounts.reads.clone();

    let resolved = admission(accounts, running()).resolve(&agent()).await;

    assert!(matches!(resolved, Ok(Some(_))));
    assert_eq!(*reads.lock().unwrap(), 1);
}

fn owner() -> MacroUserIdStr<'static> {
    user("macro|owner@example.com")
}

fn creator_deleted() -> FakeAccounts {
    FakeAccounts {
        facts: Some(AgentAccountFacts {
            created_by: None,
            ..facts()
        }),
        down: false,
        reads: Arc::default(),
    }
}

#[tokio::test]
async fn a_deleted_creator_leaves_the_team_owner_answering_for_the_agent() {
    let mut creators = FakeAgentCreators::default();
    creators.set(agent(), owner());

    let resolved = AgentAdmission::new(creator_deleted(), running(), creators)
        .resolve(&agent())
        .await
        .unwrap();

    assert_eq!(
        resolved,
        Some(AdmittedAgent {
            agent_user_id: agent(),
            team_id: TEAM,
            responsible_human_user_id: owner(),
        })
    );
}

#[tokio::test]
async fn a_deleted_creator_and_no_team_owner_is_not_admitted() {
    let resolved = AgentAdmission::new(creator_deleted(), running(), FakeAgentCreators::default())
        .resolve(&agent())
        .await
        .unwrap();

    assert_eq!(resolved, None);
}

#[tokio::test]
async fn an_agent_creator_is_not_replaced_by_the_team_owner() {
    let mut creators = FakeAgentCreators::default();
    creators.set(agent(), owner());
    let accounts = FakeAccounts {
        facts: Some(AgentAccountFacts {
            created_by_is_agent: true,
            ..facts()
        }),
        down: false,
        reads: Arc::default(),
    };

    let resolved = AgentAdmission::new(accounts, running(), creators)
        .resolve(&agent())
        .await
        .unwrap();

    assert_eq!(resolved, None);
}

struct DownCreators;

impl AgentCreators for DownCreators {
    async fn creator_of(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<MacroUserIdStr<'static>>, rootcause::Report> {
        Err(rootcause::report!("storage is down"))
    }
}

#[tokio::test]
async fn a_failed_team_owner_read_is_unavailable() {
    let resolved = AgentAdmission::new(creator_deleted(), running(), DownCreators)
        .resolve(&agent())
        .await;

    assert!(matches!(resolved, Err(AdmissionError::Unavailable)));
}
