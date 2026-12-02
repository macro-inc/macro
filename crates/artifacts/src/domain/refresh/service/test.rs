use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use bot_id::BotId;
use chrono::{TimeDelta, TimeZone};
use entity_access::domain::models::EntityType;

use super::*;
use crate::domain::models::{Publisher, RuntimeVersion, VersionSummary};
use crate::domain::refresh::models::RunRefusal;

const DOCUMENT: &str = "0193e1a0-0000-7000-8000-0000000000f1";
const FEED: Uuid = Uuid::from_u128(0x7001);
const OTHER: Uuid = Uuid::from_u128(0x7002);
const TEAM: Uuid = Uuid::from_u128(0x7e);

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).unwrap()
}

fn ava() -> MacroUserIdStr<'static> {
    user("ava@example.com")
}

fn ben() -> MacroUserIdStr<'static> {
    user("ben@example.com")
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap()
}

/// Everything the fakes know.
#[derive(Default)]
struct World {
    /// The artifact's declarations, one per version, oldest first.
    versions: Vec<Declares>,
    /// Who owns the artifact; `None` for a team.
    owner: Option<MacroUserIdStr<'static>>,
    /// Grants, live and revoked, with their revocation reason.
    grants: Vec<(RoutineGrant, Option<RoutineRevokeReason>)>,
    /// Routines by id, as anyone who can see them sees them.
    routines: HashMap<Uuid, RoutineFacts>,
    /// What the scheduler answers a run request with.
    run_answer: Option<RunStart>,
    /// Runs asked for: (as whom, routine).
    runs: Vec<(String, Uuid)>,
    /// User → team.
    teams: HashMap<String, Uuid>,
    /// Notices sent: (owner, actor, names).
    notices: Vec<(String, Option<String>, Vec<String>)>,
}

type Shared = Arc<Mutex<World>>;

struct FakeStore(Shared);

impl RoutineGrantStore for FakeStore {
    async fn live_grants(&self, document_id: &str) -> Result<Vec<RoutineGrant>, ArtifactError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .grants
            .iter()
            .filter(|(grant, revoked)| grant.document_id == document_id && revoked.is_none())
            .map(|(grant, _)| grant.clone())
            .collect())
    }

    async fn live_grant(
        &self,
        document_id: &str,
        name: &str,
    ) -> Result<Option<RoutineGrant>, ArtifactError> {
        Ok(self
            .live_grants(document_id)
            .await?
            .into_iter()
            .find(|grant| grant.name == name))
    }

    async fn approve(&self, grant: &RoutineGrant) -> Result<(), ArtifactError> {
        let mut world = self.0.lock().unwrap();
        for (live, revoked) in &mut world.grants {
            if live.document_id == grant.document_id && live.name == grant.name && revoked.is_none()
            {
                *revoked = Some(RoutineRevokeReason::Replaced);
            }
        }
        world.grants.push((grant.clone(), None));
        Ok(())
    }

    async fn revoke(
        &self,
        grant_id: Uuid,
        reason: RoutineRevokeReason,
        _now: DateTime<Utc>,
    ) -> Result<bool, ArtifactError> {
        let mut world = self.0.lock().unwrap();
        Ok(world
            .grants
            .iter_mut()
            .find(|(grant, revoked)| grant.id == grant_id && revoked.is_none())
            .map(|(_, revoked)| *revoked = Some(reason))
            .is_some())
    }
}

struct FakeVersions(Shared);

impl ArtifactVersions for FakeVersions {
    async fn current_number(&self, _document_id: &str) -> Result<Option<u32>, ArtifactError> {
        let count = self.0.lock().unwrap().versions.len() as u32;
        Ok((count > 0).then_some(count))
    }

    async fn version(
        &self,
        document_id: &str,
        number: u32,
    ) -> Result<Option<ArtifactVersion>, ArtifactError> {
        let world = self.0.lock().unwrap();
        Ok(world
            .versions
            .get(number as usize - 1)
            .map(|declares| version(document_id, number, declares.clone(), ava(), None)))
    }

    async fn summaries(&self, _document_id: &str) -> Result<Vec<VersionSummary>, ArtifactError> {
        unimplemented!("refreshes read no history")
    }

    async fn insert_next(&self, _version: &ArtifactVersion) -> Result<bool, ArtifactError> {
        unimplemented!("refreshes save no versions")
    }
}

fn version(
    document_id: &str,
    number: u32,
    declares: Declares,
    user_id: MacroUserIdStr<'static>,
    bot_id: Option<BotId>,
) -> ArtifactVersion {
    ArtifactVersion {
        document_id: document_id.to_owned(),
        number,
        files: BTreeMap::new(),
        scenes: Vec::new(),
        runtime: RuntimeVersion::V1,
        declares,
        message: None,
        publisher: Publisher { user_id, bot_id },
        created_at: now(),
    }
}

struct FakeDocuments(Shared);

impl ArtifactDocuments for FakeDocuments {
    async fn create(
        &self,
        _principal: &model_owner::CreationPrincipal,
        _name: &str,
        _project_id: Option<Uuid>,
    ) -> Result<ArtifactDocument, ArtifactError> {
        unimplemented!("refreshes create no documents")
    }

    async fn discard(&self, _document_id: &str) {}

    async fn get(&self, document_id: &str) -> Result<Option<ArtifactDocument>, ArtifactError> {
        Ok((document_id == DOCUMENT).then(|| ArtifactDocument {
            document_id: DOCUMENT.to_owned(),
            name: "Feed".to_owned(),
            owner: self.0.lock().unwrap().owner.clone(),
            trashed: false,
        }))
    }

    async fn granted_level(
        &self,
        _document_id: &str,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<
        Option<models_permissions::share_permission::access_level::AccessLevel>,
        ArtifactError,
    > {
        unimplemented!("refreshes ask about no grants")
    }

    async fn turn_off_link(&self, _document_id: &str) -> Result<(), ArtifactError> {
        unimplemented!("refreshes turn off no links")
    }
}

struct FakeRoutines(Shared);

impl OwnerRoutines for FakeRoutines {
    async fn routine(
        &self,
        _owner: &MacroUserIdStr<'static>,
        routine_id: Uuid,
    ) -> Result<Option<RoutineFacts>, ArtifactError> {
        Ok(self.0.lock().unwrap().routines.get(&routine_id).cloned())
    }

    async fn run_now(
        &self,
        owner: &MacroUserIdStr<'static>,
        routine_id: Uuid,
    ) -> Result<RunStart, ArtifactError> {
        let mut world = self.0.lock().unwrap();
        world.runs.push((owner.as_ref().to_owned(), routine_id));
        Ok(world.run_answer.unwrap_or(RunStart::Started))
    }
}

struct FakePeople(Shared);

impl SharedReadPeople for FakePeople {
    async fn name(&self, user: &MacroUserIdStr<'static>) -> Result<String, ArtifactError> {
        Ok(user.as_ref().trim_start_matches("macro|").to_owned())
    }

    async fn team_of(&self, user: &MacroUserIdStr<'static>) -> Result<Option<Uuid>, ArtifactError> {
        Ok(self.0.lock().unwrap().teams.get(user.as_ref()).copied())
    }

    async fn artifact_audience(&self, _document_id: &str) -> Result<Vec<String>, ArtifactError> {
        unimplemented!("refreshes count no audience")
    }

    async fn database_audience(&self, _database_id: Uuid) -> Result<Vec<String>, ArtifactError> {
        unimplemented!("refreshes read no database")
    }
}

struct FakeNotices(Shared);

impl SharedReadNotices for FakeNotices {
    async fn waiting(
        &self,
        owner: &MacroUserIdStr<'static>,
        actor: Option<&MacroUserIdStr<'static>>,
        _document_id: &str,
        _document_name: &str,
        names: &[String],
    ) {
        self.0.lock().unwrap().notices.push((
            owner.as_ref().to_owned(),
            actor.map(|actor| actor.as_ref().to_owned()),
            names.to_vec(),
        ));
    }
}

type Service =
    RefreshService<FakeStore, FakeVersions, FakeDocuments, FakeRoutines, FakePeople, FakeNotices>;

fn declaring(refreshes: &[(&str, Uuid, u32)]) -> Declares {
    Declares {
        refresh: refreshes
            .iter()
            .map(|(name, routine, gap_seconds)| {
                (
                    (*name).to_owned(),
                    RefreshDeclaration {
                        routine: *routine,
                        gap_seconds: *gap_seconds,
                    },
                )
            })
            .collect(),
        ..Declares::default()
    }
}

fn routine(owner: MacroUserIdStr<'static>, last_started_at: Option<DateTime<Utc>>) -> RoutineFacts {
    RoutineFacts {
        name: "Sync charges".to_owned(),
        owner: Some(owner),
        enabled: true,
        revision: 3,
        apps: vec!["Stripe".to_owned()],
        has_agent_step: false,
        last_started_at,
        running: false,
    }
}

/// Ava owns the artifact and the Feed routine, which last ran an hour ago;
/// the artifact declares `feed` over it with a five-minute gap.
fn world() -> (Shared, Service) {
    let world: Shared = Arc::new(Mutex::new(World {
        versions: vec![declaring(&[("feed", FEED, 300)])],
        owner: Some(ava()),
        routines: HashMap::from([
            (FEED, routine(ava(), Some(now() - TimeDelta::hours(1)))),
            (OTHER, routine(ben(), None)),
        ]),
        teams: HashMap::from([(ava().as_ref().to_owned(), TEAM)]),
        ..World::default()
    }));
    let service = RefreshService::new(
        FakeStore(world.clone()),
        FakeVersions(world.clone()),
        FakeDocuments(world.clone()),
        FakeRoutines(world.clone()),
        FakePeople(world.clone()),
        FakeNotices(world.clone()),
    );
    (world, service)
}

fn owner_receipt(user: MacroUserIdStr<'static>) -> EntityAccessReceipt<OwnerAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(user, DOCUMENT, EntityType::Document)
}

fn viewer(user: MacroUserIdStr<'static>) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(user, DOCUMENT, EntityType::Document)
}

async fn approved(service: &Service) -> RefreshState {
    service
        .approve(&owner_receipt(ava()), "feed", FEED, 300, now())
        .await
        .expect("the owner lets pages run her own routine")
}

#[tokio::test]
async fn a_declared_refresh_waits_until_its_owner_approves_it() {
    let (world, service) = world();

    let refused = service.request(&viewer(ben()), "feed", now()).await;
    assert!(matches!(
        refused,
        Err(ArtifactError::RefreshWaiting { ref owner, .. }) if owner.as_deref() == Some("ava@example.com")
    ));
    assert!(matches!(
        service.request(&viewer(ben()), "other", now()).await,
        Err(ArtifactError::RefreshNotDeclared(_))
    ));
    assert!(world.lock().unwrap().runs.is_empty());

    let overview = service.overview(&viewer(ben())).await.unwrap();
    assert!(!overview.caller_is_owner);
    assert_eq!(overview.refreshes.len(), 1);
    assert_eq!(overview.refreshes[0].status, RefreshStatus::Waiting);
}

#[tokio::test]
async fn an_approved_refresh_runs_as_its_approver_once_per_gap() {
    let (world, service) = world();
    let state = approved(&service).await;
    assert_eq!(state.status, RefreshStatus::Approved);
    assert_eq!(state.grant.as_ref().unwrap().config.revision, 3);

    // The routine last ran an hour ago: Ben's page starts a run as Ava.
    let answer = service
        .request(&viewer(ben()), "feed", now())
        .await
        .unwrap();
    assert_eq!(answer.outcome, RefreshOutcome::Started);
    assert_eq!(
        world.lock().unwrap().runs,
        vec![(ava().as_ref().to_owned(), FEED)]
    );

    // Within the gap of its latest run, whatever started it, nothing starts.
    world
        .lock()
        .unwrap()
        .routines
        .get_mut(&FEED)
        .unwrap()
        .last_started_at = Some(now() - TimeDelta::minutes(2));
    let answer = service
        .request(&viewer(ben()), "feed", now())
        .await
        .unwrap();
    assert_eq!(answer.outcome, RefreshOutcome::Fresh);
    assert_eq!(answer.last_run_at, Some(now() - TimeDelta::minutes(2)));
    assert_eq!(world.lock().unwrap().runs.len(), 1);

    // A run in progress is waited for, not started again.
    {
        let mut world = world.lock().unwrap();
        let feed = world.routines.get_mut(&FEED).unwrap();
        feed.last_started_at = Some(now() - TimeDelta::hours(1));
        feed.running = true;
    }
    let answer = service
        .request(&viewer(ben()), "feed", now())
        .await
        .unwrap();
    assert_eq!(answer.outcome, RefreshOutcome::Running);
    assert_eq!(world.lock().unwrap().runs.len(), 1);
}

#[tokio::test]
async fn the_schedulers_answers_carry_through() {
    let (world, service) = world();
    approved(&service).await;

    world.lock().unwrap().run_answer = Some(RunStart::AlreadyRunning);
    let answer = service
        .request(&viewer(ben()), "feed", now())
        .await
        .unwrap();
    assert_eq!(answer.outcome, RefreshOutcome::Running);

    world.lock().unwrap().run_answer = Some(RunStart::Refused(RunRefusal::AppsNotConnected));
    assert!(matches!(
        service.request(&viewer(ben()), "feed", now()).await,
        Err(ArtifactError::RefreshRefused(RunRefusal::AppsNotConnected))
    ));
}

#[tokio::test]
async fn a_paused_or_changed_routine_runs_nothing_until_resumed_or_approved_again() {
    let (world, service) = world();
    approved(&service).await;

    world
        .lock()
        .unwrap()
        .routines
        .get_mut(&FEED)
        .unwrap()
        .enabled = false;
    assert!(matches!(
        service.request(&viewer(ben()), "feed", now()).await,
        Err(ArtifactError::RefreshStopped {
            stop: RefreshStop::Paused,
            ..
        })
    ));
    let overview = service.overview(&viewer(ava())).await.unwrap();
    assert_eq!(overview.refreshes[0].status, RefreshStatus::Paused);

    {
        let mut world = world.lock().unwrap();
        let feed = world.routines.get_mut(&FEED).unwrap();
        feed.enabled = true;
        feed.revision = 4;
    }
    assert!(matches!(
        service.request(&viewer(ben()), "feed", now()).await,
        Err(ArtifactError::RefreshStopped {
            stop: RefreshStop::RoutineChanged,
            ..
        })
    ));
    assert!(world.lock().unwrap().runs.is_empty());

    // Approving again pins the new revision.
    let state = approved(&service).await;
    assert_eq!(state.grant.unwrap().config.revision, 4);
    let answer = service
        .request(&viewer(ben()), "feed", now())
        .await
        .unwrap();
    assert_eq!(answer.outcome, RefreshOutcome::Started);
}

#[tokio::test]
async fn only_the_recorded_owner_approves_and_only_her_own_routine() {
    let (world, service) = world();

    assert!(matches!(
        service
            .approve(&owner_receipt(ben()), "feed", FEED, 300, now())
            .await,
        Err(ArtifactError::NotArtifactOwner)
    ));

    // What the owner approves is what the version declares today.
    assert!(matches!(
        service
            .approve(&owner_receipt(ava()), "feed", FEED, 60, now())
            .await,
        Err(ArtifactError::RefreshDeclarationChanged(_))
    ));

    // A routine Ben owns can't be lent through Ava's artifact.
    world
        .lock()
        .unwrap()
        .versions
        .push(declaring(&[("feed", OTHER, 300)]));
    assert!(matches!(
        service
            .approve(&owner_receipt(ava()), "feed", OTHER, 300, now())
            .await,
        Err(ArtifactError::RoutineNotOwned)
    ));
    assert!(matches!(
        service.preview(&owner_receipt(ava()), "feed").await,
        Err(ArtifactError::RoutineNotOwned)
    ));
}

#[tokio::test]
async fn a_changed_declaration_waits_while_the_approved_routine_keeps_serving() {
    let (world, service) = world();
    approved(&service).await;
    world
        .lock()
        .unwrap()
        .versions
        .push(declaring(&[("feed", FEED, 60)]));

    let overview = service.overview(&viewer(ava())).await.unwrap();
    assert_eq!(overview.refreshes[0].status, RefreshStatus::Changed);
    // The approved five-minute gap still holds.
    world
        .lock()
        .unwrap()
        .routines
        .get_mut(&FEED)
        .unwrap()
        .last_started_at = Some(now() - TimeDelta::minutes(2));
    let answer = service
        .request(&viewer(ben()), "feed", now())
        .await
        .unwrap();
    assert_eq!(answer.outcome, RefreshOutcome::Fresh);
}

#[tokio::test]
async fn a_refresh_stops_when_its_approver_leaves_the_team_or_loses_the_routine() {
    let (left, service) = world();
    approved(&service).await;
    left.lock().unwrap().teams.clear();
    assert!(matches!(
        service.request(&viewer(ben()), "feed", now()).await,
        Err(ArtifactError::RefreshWaiting { .. })
    ));
    assert_eq!(
        left.lock().unwrap().grants[0].1,
        Some(RoutineRevokeReason::LeftTeam)
    );

    let (world, service) = world();
    approved(&service).await;
    world.lock().unwrap().routines.remove(&FEED);
    assert!(
        service
            .request(&viewer(ben()), "feed", now())
            .await
            .is_err()
    );
    assert_eq!(
        world.lock().unwrap().grants[0].1,
        Some(RoutineRevokeReason::AccessLost)
    );
    assert!(world.lock().unwrap().runs.is_empty());
}

#[tokio::test]
async fn a_revoked_refresh_runs_nothing() {
    let (world, service) = world();
    approved(&service).await;
    service
        .revoke(&owner_receipt(ava()), "feed", now())
        .await
        .unwrap();
    assert!(matches!(
        service.request(&viewer(ben()), "feed", now()).await,
        Err(ArtifactError::RefreshWaiting { .. })
    ));
    assert!(world.lock().unwrap().runs.is_empty());
}

#[tokio::test]
async fn the_status_tells_a_waiting_page_when_the_run_ends() {
    let (world, service) = world();
    approved(&service).await;
    world
        .lock()
        .unwrap()
        .routines
        .get_mut(&FEED)
        .unwrap()
        .running = true;
    let status = service.status(&viewer(ben()), "feed", now()).await.unwrap();
    assert!(status.running);
    world
        .lock()
        .unwrap()
        .routines
        .get_mut(&FEED)
        .unwrap()
        .running = false;
    let status = service.status(&viewer(ben()), "feed", now()).await.unwrap();
    assert!(!status.running);
    assert_eq!(status.last_run_at, Some(now() - TimeDelta::hours(1)));
}

#[tokio::test]
async fn the_owner_is_told_when_someone_else_asks_to_run_a_routine() {
    let (world, service) = world();
    let base = version(DOCUMENT, 1, Declares::default(), ava(), None);

    let own = version(DOCUMENT, 2, declaring(&[("feed", FEED, 300)]), ava(), None);
    service.saved(Some(&base), &own).await;
    assert!(world.lock().unwrap().notices.is_empty());

    // An editor does, as the sender. So does an agent acting for Ava, with
    // no sender: the inbox drops a notice whose sender is its recipient.
    for (user_id, bot_id) in [(ben(), None), (ava(), Some(BotId::TEST_A))] {
        let theirs = version(
            DOCUMENT,
            2,
            declaring(&[("feed", FEED, 300)]),
            user_id,
            bot_id,
        );
        service.saved(Some(&base), &theirs).await;
    }
    assert_eq!(
        world.lock().unwrap().notices,
        vec![
            (
                ava().as_ref().to_owned(),
                Some(ben().as_ref().to_owned()),
                vec!["feed".to_owned()]
            ),
            (ava().as_ref().to_owned(), None, vec!["feed".to_owned()]),
        ]
    );
    world.lock().unwrap().notices.clear();

    approved(&service).await;
    let unchanged = version(DOCUMENT, 3, declaring(&[("feed", FEED, 300)]), ben(), None);
    service.saved(Some(&base), &unchanged).await;
    assert!(world.lock().unwrap().notices.is_empty());
}
