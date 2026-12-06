//! The agents commands over one agent in memory: reads answer ids and
//! states only, writes check what the operator read and typed.

use std::sync::Mutex;

use chrono::TimeZone;
use hosted_runtimes::domain::agent_redelivery::{AgentRedeliveries, AgentRedelivery};
use hosted_runtimes::domain::computer_admin::ComputerQuery;
use hosted_runtimes::domain::enrollment::EnrollmentGeneration;
use hosted_runtimes::domain::ids::HostId;
use hosted_runtimes::domain::models::ComputerStatusKind;
use hosted_runtimes::domain::moves::ComputerMove;
use hosted_runtimes::domain::service::ComputerError;
use macro_user_id::cowlike::CowLike;
use uuid::Uuid;

use super::*;
use crate::domain::browser_network::key::BrowserNetworkKey;
use crate::domain::browser_network::{
    AgentBrowserNetwork, LeaseRenewed, ProxyCountry, ProxyFailed, ProxyUpstream, RenewLease,
};
use crate::domain::browser_proxies::{
    BrowserNetworkEvents, ComputerCaller, EventCursor, ImportReport, ImportedProxy, PoolCounts,
    RoundReport,
};
use crate::domain::models::{
    ComputerDetails, ComputerPurchase, ComputerState, CreatedAccount, NewAgentAccount, PersonaSeed,
};
use crate::domain::oversight::{
    MailList, MailPageRequest, TeamAgentMail, TeamAgentMailCursor, TeamAgentMailEntry,
    TeamAgentMailIndexPage, TeamAgentMailbox,
};

const OWNER: &str = "macro|owner@example.com";
const AGENT: &str = "macro|ada-1@agents.macro.invalid";
const TEAM: Uuid = Uuid::from_u128(0xaa);

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn computer() -> ComputerId {
    ComputerId::new_from_uuid(Uuid::from_u128(0xc1))
}

/// Ada, on `TEAM`, invited by `OWNER`, on `computer()` in `state`; and
/// every write the commands made.
struct World {
    state: Mutex<ComputerState>,
    seated: Mutex<bool>,
    journal: Mutex<Vec<String>>,
}

impl World {
    fn new(state: ComputerState) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(state),
            seated: Mutex::new(true),
            journal: Mutex::new(Vec::new()),
        })
    }

    fn journal(&self) -> Vec<String> {
        self.journal.lock().unwrap().clone()
    }

    fn record(&self) -> Option<TeamAgentRecord> {
        (*self.seated.lock().unwrap()).then(|| TeamAgentRecord {
            user_id: user(AGENT),
            team_id: TEAM,
            created_by: Some(user(OWNER)),
            persona_seed: PersonaSeed {
                creator_id: Some(user(OWNER)),
                name: "Ada".to_owned(),
                job_description: String::new(),
                personality: String::new(),
                voice: None,
                portrait: None,
            },
            created_at: Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(),
            first_online_at: Some(Utc.with_ymd_and_hms(2026, 11, 1, 0, 5, 0).unwrap()),
            activity: None,
            browser_country: ProxyCountry::default(),
        })
    }
}

/// The world's agent rows.
struct Agents(Arc<World>);

impl TeamAgentRepository for Agents {
    type Err = std::convert::Infallible;

    async fn create_account(&self, _: &NewAgentAccount) -> Result<CreatedAccount, Self::Err> {
        unreachable!("the control plane never creates an agent")
    }
    async fn delete_account(&self, _: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        unreachable!("removal runs in the service that owns accounts")
    }
    async fn remove_seat(&self, _: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        unreachable!("removal runs in the service that owns accounts")
    }
    async fn get(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<TeamAgentRecord>, Self::Err> {
        Ok(self.0.record().filter(|_| user_id.as_ref() == AGENT))
    }
    async fn list_for_team(&self, team: Uuid) -> Result<Vec<TeamAgentRecord>, Self::Err> {
        Ok(self
            .0
            .record()
            .into_iter()
            .filter(|_| team == TEAM)
            .collect())
    }
    async fn update_profile(
        &self,
        _: &MacroUserIdStr<'_>,
        _: Uuid,
        _: &crate::domain::models::TeamAgentProfileChange,
    ) -> Result<bool, Self::Err> {
        unreachable!("the control plane never edits a profile")
    }
    async fn mark_online(&self, _: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        unreachable!("the control plane never marks an agent online")
    }
    async fn set_browser_country(
        &self,
        _: &MacroUserIdStr<'_>,
        _: ProxyCountry,
    ) -> Result<(), Self::Err> {
        unreachable!("the control plane never sets a country")
    }
    async fn set_browser_network_key(
        &self,
        _: &MacroUserIdStr<'_>,
        _: Option<crate::domain::browser_network::key::BrowserNetworkKeyHash>,
    ) -> Result<(), Self::Err> {
        unreachable!("the control plane never sets a key")
    }
}

impl AgentDirectory for Agents {
    type Err = std::convert::Infallible;

    async fn invited_by(
        &self,
        owner: &MacroUserIdStr<'_>,
    ) -> Result<Vec<TeamAgentRecord>, Self::Err> {
        Ok(self
            .0
            .record()
            .into_iter()
            .filter(|_| owner.as_ref() == OWNER)
            .collect())
    }
}

/// The world's computer.
struct Machines(Arc<World>);

impl Computers for Machines {
    async fn purchase(&self, _: ComputerPurchase) -> Result<ComputerId, TeamAgentError> {
        unreachable!("the control plane never buys a computer")
    }
    async fn computer_for_agent(
        &self,
        _: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<ComputerId>, TeamAgentError> {
        Ok((agent.as_ref() == AGENT).then(computer))
    }
    async fn agent_of(
        &self,
        computer_id: ComputerId,
    ) -> Result<Option<MacroUserIdStr<'static>>, TeamAgentError> {
        Ok((computer_id == computer()).then(|| user(AGENT)))
    }
    async fn state(&self, _: Uuid, _: ComputerId) -> Result<ComputerState, TeamAgentError> {
        Ok(*self.0.state.lock().unwrap())
    }
    async fn details(&self, _: Uuid, _: ComputerId) -> Result<ComputerDetails, TeamAgentError> {
        unreachable!("only the ready notice reads details")
    }
    async fn require_purchase_rollout(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<(), TeamAgentError> {
        unreachable!("the control plane never buys a computer")
    }
    async fn release(&self, _: Uuid, _: ComputerId) -> Result<(), TeamAgentError> {
        unreachable!("removal runs in the service that owns accounts")
    }
    async fn agent_online(&self, _: Uuid, _: ComputerId) -> Result<(), TeamAgentError> {
        unreachable!("only the agent reports itself online")
    }
}

/// The service that owns accounts: removing takes the seat.
struct Removals(Arc<World>);

impl AgentRemovals for Removals {
    async fn finish_removal(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        self.0.journal.lock().unwrap().push(format!(
            "finish_removal {team_id} {}",
            agent_credentials::telemetry_id(agent.as_ref())
        ));
        *self.0.seated.lock().unwrap() = false;
        Ok(())
    }
}

/// The service that owns accounts: `OWNER` is `role` of `TEAM`, and an
/// invite as them creates `AGENT` there.
struct Invites {
    world: Arc<World>,
    role: TeamRole,
}

impl AgentInvites for Invites {
    async fn owner_team(
        &self,
        owner: &MacroUserIdStr<'_>,
    ) -> Result<Option<OwnerTeam>, TeamAgentError> {
        Ok((owner.as_ref() == OWNER).then_some(OwnerTeam {
            team_id: TEAM,
            role: self.role,
        }))
    }
    async fn invite(
        &self,
        owner: &MacroUserIdStr<'_>,
        request: CreateTeamAgent,
    ) -> Result<TeamAgent, AgentInviteError> {
        self.world.journal.lock().unwrap().push(format!(
            "invite as {} {} {:?} {}",
            agent_credentials::telemetry_id(owner.as_ref()),
            request.name,
            request.job_description,
            request.purchase_key
        ));
        Ok(TeamAgent {
            user_id: user(AGENT),
            team_id: TEAM,
            name: request.name,
            job_description: request.job_description,
            personality: request.personality,
            created_by: Some(owner.clone().into_owned()),
            computer_id: Some(computer()),
            status: TeamAgentStatus::Provisioning,
            activity: None,
            portrait: None,
            created_at: Utc.with_ymd_and_hms(2026, 12, 5, 0, 0, 0).unwrap(),
        })
    }
}

/// A mailbox that is being made.
struct Mail;

impl AgentMailboxReader for Mail {
    async fn mailbox(&self, _: &MacroUserIdStr<'_>) -> Result<TeamAgentMailbox, TeamAgentError> {
        Ok(TeamAgentMailbox {
            address: None,
            notice: None,
            setup: TeamAgentMailboxSetup::Pending,
        })
    }
    async fn messages(
        &self,
        _: &MacroUserIdStr<'_>,
        _: &MailPageRequest,
    ) -> Result<MailList, TeamAgentError> {
        unreachable!("the control plane reads no mail")
    }
    async fn message(
        &self,
        _: &MacroUserIdStr<'_>,
        _: &str,
    ) -> Result<Option<TeamAgentMail>, TeamAgentError> {
        unreachable!("the control plane reads no mail")
    }
    async fn index(
        &self,
        _: &MacroUserIdStr<'_>,
        _: Option<&TeamAgentMailCursor>,
    ) -> Result<TeamAgentMailIndexPage, TeamAgentError> {
        unreachable!("the control plane reads no mail")
    }
    async fn index_entry(
        &self,
        _: &MacroUserIdStr<'_>,
        _: &str,
    ) -> Result<Option<TeamAgentMailEntry>, TeamAgentError> {
        unreachable!("the control plane reads no mail")
    }
}

/// A pool with no proxies.
struct Pool;

impl BrowserProxyService for Pool {
    async fn computer(&self, _: &BrowserNetworkKey) -> Result<ComputerCaller, TeamAgentError> {
        unreachable!("not a pool route")
    }
    async fn own_network(&self, _: ComputerCaller) -> Result<AgentBrowserNetwork, TeamAgentError> {
        unreachable!("not a pool route")
    }
    async fn renew(
        &self,
        _: ComputerCaller,
        _: RenewLease,
    ) -> Result<LeaseRenewed, TeamAgentError> {
        unreachable!("not a pool route")
    }
    async fn report_failed(&self, _: ComputerCaller, _: ProxyFailed) -> Result<(), TeamAgentError> {
        unreachable!("not a pool route")
    }
    async fn exit_of(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<ProxyUpstream>, TeamAgentError> {
        Ok(None)
    }
    async fn import(&self, _: Vec<ImportedProxy>) -> Result<ImportReport, TeamAgentError> {
        unreachable!("not a pool route")
    }
    async fn drain(&self) -> Result<u32, TeamAgentError> {
        unreachable!("not a pool route")
    }
    async fn round(&self) -> RoundReport {
        unreachable!("not a pool route")
    }
    async fn counts(&self) -> Result<PoolCounts, TeamAgentError> {
        unreachable!("not a pool route")
    }
    async fn events(
        &self,
        _: entity_access::domain::models::EntityAccessReceipt<
            entity_access::domain::models::AdminTeamRole,
        >,
        _: &MacroUserIdStr<'_>,
        _: Option<EventCursor>,
        _: u16,
    ) -> Result<BrowserNetworkEvents, TeamAgentError> {
        unreachable!("not a pool route")
    }
}

/// The computer operator: the world's computer wakes as `found`.
struct Operator {
    world: Arc<World>,
    found: WakeFound,
}

impl AgentRedeliveries for Operator {
    async fn redeliver_agent(
        &self,
        computer_id: ComputerId,
    ) -> Result<AgentRedelivery, AgentRedeliveryError> {
        self.world
            .journal
            .lock()
            .unwrap()
            .push(format!("redeliver {computer_id}"));
        Ok(AgentRedelivery::new(
            computer_id,
            EnrollmentGeneration::new(2),
            true,
        ))
    }
    async fn redeliver_agent_of(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<AgentRedelivery, AgentRedeliveryError> {
        unreachable!("restart names the computer")
    }
}

impl ComputerOperations for Operator {
    async fn list(&self, _: &ComputerQuery) -> Result<Vec<ComputerFacts>, ComputerError> {
        unreachable!("agents never list computers")
    }
    async fn show(&self, computer_id: ComputerId) -> Result<Option<ComputerFacts>, ComputerError> {
        Ok(Some(ComputerFacts {
            id: computer_id,
            team_id: TEAM,
            host: Some(HostId::new(Uuid::from_u128(0xd1))),
            status: ComputerStatusKind::Ready,
            image: Some("macro-box-agent/2026-12-01".to_owned()),
            runtime_version: Some("3.0.148".to_owned()),
            runtime_bundle: Some("4444444444444444444444444444444444444444".to_owned()),
            enrollment_generation: Some(EnrollmentGeneration::new(2)),
            hibernated: false,
            enrolled_at: None,
            created_at: None,
            setup: None,
        }))
    }
    async fn start_move(
        &self,
        _: ComputerId,
        _: HostId,
        _: &str,
    ) -> Result<ComputerMove, ComputerError> {
        unreachable!("agents never move a computer")
    }
    async fn moves_of(&self, _: ComputerId) -> Result<Vec<ComputerMove>, ComputerError> {
        unreachable!("agents never read moves")
    }
    async fn retry(&self, _: ComputerId) -> Result<ComputerStatusKind, ComputerError> {
        unreachable!("agents never retry a computer")
    }
    async fn wake_agent(&self, _: &MacroUserIdStr<'static>) -> Result<WakeFound, ComputerError> {
        self.world.journal.lock().unwrap().push("wake".to_owned());
        Ok(self.found)
    }
}

type Admin = AgentAdmin<Agents, Machines, Invites, Removals, Mail, Pool, Operator>;

fn admin(world: &Arc<World>, found: WakeFound) -> Admin {
    admin_with_owner_as(world, found, TeamRole::Owner)
}

/// [`admin`], where `OWNER` is `role` of `TEAM`.
fn admin_with_owner_as(world: &Arc<World>, found: WakeFound, role: TeamRole) -> Admin {
    AgentAdmin {
        repository: Agents(Arc::clone(world)),
        computers: Machines(Arc::clone(world)),
        invites: Invites {
            world: Arc::clone(world),
            role,
        },
        removals: Removals(Arc::clone(world)),
        mail: Mail,
        pool: Arc::new(Pool),
        operations: Some(Arc::new(Operator {
            world: Arc::clone(world),
            found,
        })),
    }
}

fn by_computer() -> AgentRef {
    AgentRef::Computer {
        computer: computer(),
    }
}

fn running() -> AgentRead {
    AgentRead {
        status: TeamAgentStatus::Running,
        computer: Some(computer()),
    }
}

fn remove(read: AgentRead, confirm: String, dry_run: bool) -> AgentCommand {
    AgentCommand::Remove {
        agent: by_computer(),
        expected: ExpectedAgent::Read { read },
        reason: RemovalReason::SeatEnded,
        confirm,
        dry_run,
    }
}

#[tokio::test]
async fn a_list_shows_ids_and_states_never_the_user_id() {
    let world = World::new(ComputerState::Ready);
    let admin = admin(&world, WakeFound::Awake);

    let by_team = admin
        .run(AgentCommand::List {
            of: AgentsOf::Team { team: TEAM },
        })
        .await
        .unwrap();
    let by_owner = admin
        .run(AgentCommand::List {
            of: AgentsOf::Owner {
                user_id: OWNER.to_owned(),
            },
        })
        .await
        .unwrap();

    assert_eq!(by_team, by_owner);
    let AgentOutcome::Agents { agents } = by_team else {
        panic!("not a list");
    };
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0].id, agent_credentials::telemetry_id(AGENT));
    assert_eq!(agents[0].read(), running());
    let shown = serde_json::to_string(&agents).unwrap();
    assert!(!shown.contains("ada") && !shown.contains('@'), "{shown}");
}

#[tokio::test]
async fn show_answers_the_computer_mailbox_and_network() {
    let world = World::new(ComputerState::Ready);

    let outcome = admin(&world, WakeFound::Awake)
        .run(AgentCommand::Show {
            agent: AgentRef::Agent {
                user_id: AGENT.to_owned(),
            },
        })
        .await
        .unwrap();

    let AgentOutcome::Agent { agent } = outcome else {
        panic!("not an agent");
    };
    assert_eq!(agent.agent.read(), running());
    assert_eq!(
        agent.computer.unwrap().runtime_version.as_deref(),
        Some("3.0.148")
    );
    assert_eq!(agent.mailbox, MailboxState::Pending);
    assert!(!agent.residential);
    assert_eq!(agent.generation, None);
}

#[tokio::test]
async fn a_dry_run_plans_the_removal_and_changes_nothing() {
    let world = World::new(ComputerState::Ready);

    let outcome = admin(&world, WakeFound::Awake)
        .run(remove(running(), computer().to_string(), true))
        .await
        .unwrap();

    let AgentOutcome::WouldRemove { plan } = outcome else {
        panic!("not a plan");
    };
    assert_eq!(plan.computer, Some(computer()));
    assert!(plan.keys && plan.repository && plan.seat);
    assert!(
        !plan.mailbox,
        "a mailbox still being made has nothing to delete"
    );
    assert!(world.journal().is_empty());
}

#[tokio::test]
async fn a_removal_from_what_was_read_runs_the_owners_removal() {
    let world = World::new(ComputerState::Ready);

    let outcome = admin(&world, WakeFound::Awake)
        .run(remove(running(), computer().to_string(), false))
        .await
        .unwrap();

    assert!(matches!(outcome, AgentOutcome::Removed { .. }));
    assert_eq!(
        world.journal(),
        vec![format!(
            "finish_removal {TEAM} {}",
            agent_credentials::telemetry_id(AGENT)
        )]
    );
}

#[tokio::test]
async fn a_removal_from_a_stale_read_is_refused() {
    let world = World::new(ComputerState::Paused);

    let error = admin(&world, WakeFound::Awake)
        .run(remove(running(), computer().to_string(), false))
        .await
        .unwrap_err();

    let AgentAdminError::Changed(now) = error else {
        panic!("not a conflict: {error}");
    };
    assert_eq!(now.status, TeamAgentStatus::Paused);
    assert!(world.journal().is_empty());
}

#[tokio::test]
async fn a_removal_needs_the_typed_id() {
    let world = World::new(ComputerState::Ready);

    let unconfirmed = admin(&world, WakeFound::Awake)
        .run(remove(running(), AGENT.to_owned(), false))
        .await
        .unwrap_err();

    assert!(matches!(unconfirmed, AgentAdminError::Unconfirmed));
    assert!(!unconfirmed.to_string().contains('@'));
    assert!(world.journal().is_empty());
}

#[test]
fn a_creation_and_a_removal_give_the_audit_log_a_reason() {
    let removal = remove(running(), computer().to_string(), false);
    let creation = create(None, OWNER, false);
    let restart = AgentCommand::Restart {
        agent: by_computer(),
        confirm: computer().to_string(),
    };

    assert_eq!(removal.reason(), Some("seatEnded"));
    assert_eq!(creation.reason(), Some("recreate"));
    assert_eq!(restart.reason(), None);
}

fn create(team: Option<Uuid>, confirm: &str, dry_run: bool) -> AgentCommand {
    create_for(OWNER, "operator-1", team, confirm, dry_run)
}

fn create_for(
    owner: &str,
    purchase_key: &str,
    team: Option<Uuid>,
    confirm: &str,
    dry_run: bool,
) -> AgentCommand {
    AgentCommand::Create {
        owner: owner.to_owned(),
        team,
        name: "Ada".to_owned(),
        job_description: "Triage the inbox".to_owned(),
        reason: CreationReason::Recreate,
        purchase_key: purchase_key.to_owned(),
        confirm: confirm.to_owned(),
        dry_run,
    }
}

#[tokio::test]
async fn a_dry_run_creation_answers_the_owners_team_and_invites_nobody() {
    let world = World::new(ComputerState::Ready);

    let outcome = admin(&world, WakeFound::Awake)
        .run(create(Some(TEAM), OWNER, true))
        .await
        .unwrap();

    assert_eq!(
        outcome,
        AgentOutcome::WouldCreate {
            plan: CreationPlan {
                team_id: TEAM,
                name: "Ada".to_owned(),
                purchase_key: "operator-1".to_owned(),
            }
        }
    );
    assert!(world.journal().is_empty());
}

#[tokio::test]
async fn a_creation_sends_the_owners_invite_as_them() {
    let world = World::new(ComputerState::Ready);

    let outcome = admin(&world, WakeFound::Awake)
        .run(create(None, OWNER, false))
        .await
        .unwrap();

    assert_eq!(
        world.journal(),
        vec![format!(
            "invite as {} Ada \"Triage the inbox\" operator-1",
            agent_credentials::telemetry_id(OWNER)
        )]
    );
    let AgentOutcome::Created { agent } = outcome else {
        panic!("not created: {outcome:?}");
    };
    assert_eq!(agent.id, agent_credentials::telemetry_id(AGENT));
    assert_eq!(agent.team_id, TEAM);
    assert_eq!(agent.computer, Some(computer()));
    assert_eq!(agent.status, TeamAgentStatus::Provisioning);
    assert_eq!(agent.purchase_key, "operator-1");
    let shown = serde_json::to_string(&agent).unwrap();
    assert!(!shown.contains('@'), "{shown}");
}

#[tokio::test]
async fn a_creation_needs_the_owners_typed_user_id() {
    let world = World::new(ComputerState::Ready);

    let error = admin(&world, WakeFound::Awake)
        .run(create(None, "macro|someone@example.com", false))
        .await
        .unwrap_err();

    assert!(matches!(error, AgentAdminError::Unconfirmed), "{error}");
    assert!(world.journal().is_empty());
}

#[tokio::test]
async fn a_creation_for_another_team_than_the_owners_is_refused() {
    let world = World::new(ComputerState::Ready);
    let other = Uuid::from_u128(0xbb);

    let error = admin(&world, WakeFound::Awake)
        .run(create(Some(other), OWNER, false))
        .await
        .unwrap_err();

    assert!(matches!(error, AgentAdminError::OtherTeam(team) if team == TEAM));
    assert!(world.journal().is_empty());
}

#[tokio::test]
async fn a_creation_for_a_member_or_a_teamless_owner_is_refused() {
    let world = World::new(ComputerState::Ready);

    let member = admin_with_owner_as(&world, WakeFound::Awake, TeamRole::Member)
        .run(create(None, OWNER, true))
        .await
        .unwrap_err();
    let teamless = admin(&world, WakeFound::Awake)
        .run(create_for(
            "macro|nobody@example.com",
            "operator-1",
            None,
            "macro|nobody@example.com",
            true,
        ))
        .await
        .unwrap_err();

    assert!(matches!(member, AgentAdminError::OwnerNotAdmin), "{member}");
    assert!(
        matches!(teamless, AgentAdminError::OwnerWithoutTeam),
        "{teamless}"
    );
    assert!(world.journal().is_empty());
}

#[tokio::test]
async fn a_creation_the_invite_would_refuse_is_refused_before_it_is_sent() {
    let world = World::new(ComputerState::Ready);

    let error = admin(&world, WakeFound::Awake)
        .run(create_for(OWNER, "has space", None, OWNER, false))
        .await
        .unwrap_err();

    assert!(
        matches!(error, AgentAdminError::Invite(AgentInviteError::Invalid(_))),
        "{error}"
    );
    assert!(world.journal().is_empty());
}

#[tokio::test]
async fn restarting_an_awake_agent_hands_it_its_environment_again() {
    let world = World::new(ComputerState::Ready);

    let outcome = admin(&world, WakeFound::Awake)
        .run(AgentCommand::Restart {
            agent: by_computer(),
            confirm: computer().to_string(),
        })
        .await
        .unwrap();

    assert_eq!(
        outcome,
        AgentOutcome::Restarted {
            found: WakeFound::Awake,
            redelivered: Some(true),
            revocation: Some(Revocation::Pending),
        }
    );
    assert_eq!(
        world.journal(),
        vec!["wake".to_owned(), format!("redeliver {}", computer())]
    );
}

#[tokio::test]
async fn restarting_a_sleeping_agent_only_wakes_it() {
    let world = World::new(ComputerState::Paused);

    let outcome = admin(&world, WakeFound::Woken)
        .run(AgentCommand::Restart {
            agent: by_computer(),
            confirm: computer().to_string(),
        })
        .await
        .unwrap();

    assert_eq!(
        outcome,
        AgentOutcome::Restarted {
            found: WakeFound::Woken,
            redelivered: None,
            revocation: None,
        }
    );
    assert_eq!(world.journal(), vec!["wake".to_owned()]);
}

#[test]
fn a_command_naming_a_user_id_traces_its_telemetry_id() {
    let command = AgentCommand::Show {
        agent: AgentRef::Agent {
            user_id: AGENT.to_owned(),
        },
    };

    assert_eq!(
        command.target(),
        Some(agent_credentials::telemetry_id(AGENT))
    );
}
