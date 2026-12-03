use super::*;
use agent_credentials::FakeAgentCreators;
use hosted_runtimes::domain::ids::ComputerId;
use macro_user_id::cowlike::CowLike;
use team_agents::domain::admission::AgentAccountFacts;
use uuid::Uuid;

const TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

#[derive(Debug, thiserror::Error)]
#[error("storage is down")]
struct Down;

struct FakeAccounts {
    facts: Option<AgentAccountFacts>,
    down: bool,
}

impl AgentAccounts for FakeAccounts {
    type Err = Down;

    async fn account_facts(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<AgentAccountFacts>, Down> {
        if self.down {
            return Err(Down);
        }
        Ok(self.facts.clone())
    }
}

struct FakeComputers {
    live: bool,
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
        Ok(self.live)
    }
    async fn live_computer_of_agent(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, Down> {
        unreachable!("admission asks only whether one is live")
    }
}

fn directory(
    facts: Option<AgentAccountFacts>,
    down: bool,
    live: bool,
) -> AdmittedAgentDirectory<FakeAccounts, FakeComputers, FakeAgentCreators> {
    AdmittedAgentDirectory::new(AgentAdmission::new(
        FakeAccounts { facts, down },
        FakeComputers { live },
        FakeAgentCreators::default(),
    ))
}

#[tokio::test]
async fn an_admitted_agent_is_listed_on_its_team_with_its_creator_as_owner() {
    let agent = user("macro|sam-rivera-abc123@agents.macro.invalid");
    let facts = AgentAccountFacts {
        team_id: TEAM,
        is_agent: true,
        member: true,
        created_by: Some(user("macro|admin@example.com")),
        created_by_is_agent: false,
    };

    let listed = directory(Some(facts), false, true)
        .resolve(&agent)
        .await
        .unwrap()
        .unwrap();

    assert_eq!(listed.agent_user_id.as_ref(), agent.as_ref());
    assert_eq!(listed.team_id, TeamId(TEAM));
    assert_eq!(listed.owner_user_id.as_ref(), "macro|admin@example.com");
    assert!(listed.enabled);
    assert!(listed.computer_live);
}

#[tokio::test]
async fn an_agent_without_a_live_computer_is_not_listed() {
    let agent = user("macro|sam-rivera-abc123@agents.macro.invalid");
    let facts = AgentAccountFacts {
        team_id: TEAM,
        is_agent: true,
        member: true,
        created_by: Some(user("macro|admin@example.com")),
        created_by_is_agent: false,
    };

    let listed = directory(Some(facts), false, false)
        .resolve(&agent)
        .await
        .unwrap();

    assert!(listed.is_none());
}

#[tokio::test]
async fn an_account_that_is_not_an_agent_teammate_is_not_listed() {
    let person = user("macro|person@example.com");

    let listed = directory(None, false, true).resolve(&person).await.unwrap();

    assert!(listed.is_none());
}

#[tokio::test]
async fn a_failed_admission_read_is_unavailable() {
    let agent = user("macro|sam-rivera-abc123@agents.macro.invalid");

    let outcome = directory(None, true, true).resolve(&agent).await;

    assert!(matches!(outcome, Err(Error::Unavailable)));
}

#[tokio::test]
async fn an_agent_whose_creator_is_deleted_is_owned_by_its_team_owner() {
    let agent = user("macro|sam-rivera-abc123@agents.macro.invalid");
    let facts = AgentAccountFacts {
        team_id: TEAM,
        is_agent: true,
        member: true,
        created_by: None,
        created_by_is_agent: false,
    };
    let mut creators = FakeAgentCreators::default();
    creators.set(agent.clone(), user("macro|owner@example.com"));
    let directory = AdmittedAgentDirectory::new(AgentAdmission::new(
        FakeAccounts {
            facts: Some(facts),
            down: false,
        },
        FakeComputers { live: true },
        creators,
    ));

    let listed = directory.resolve(&agent).await.unwrap().unwrap();

    assert_eq!(listed.owner_user_id.as_ref(), "macro|owner@example.com");
    assert_eq!(listed.team_id, TeamId(TEAM));
}
