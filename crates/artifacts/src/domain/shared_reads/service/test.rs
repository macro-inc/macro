use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use bot_id::BotId;
use chrono::TimeZone;
use entity_access::domain::models::{BotReceiptScope, EntityType};

use super::*;
use crate::domain::models::{
    PublicLinkFacts, Publisher, RuntimeVersion, SharedReadDeclaration, TeamArtifactSettings,
    VersionSummary,
};
use crate::domain::shared_reads::models::{Answer, PublicVisitor, QueryTarget};

const DOCUMENT: &str = "0193e1a0-0000-7000-8000-000000000001";
const QUOTAS: Uuid = Uuid::from_u128(0x51);
const OTHER_QUERY: Uuid = Uuid::from_u128(0x52);
const SALES: Uuid = Uuid::from_u128(0xdb01);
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
    Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap()
}

fn answer(rows: u64) -> Answer {
    Answer {
        result: serde_json::json!({ "rows": rows }),
        row_count: rows,
    }
}

/// Everything the fakes know.
#[derive(Default)]
struct World {
    /// The artifact's declarations, one per version, oldest first.
    versions: Vec<Declares>,
    /// Who owns the artifact; `None` for a team.
    owner: Option<MacroUserIdStr<'static>>,
    /// Grants, live and revoked, with their revocation reason.
    grants: Vec<(SharedReadGrant, Option<RevokeReason>)>,
    /// Stored answers and their due time.
    answers: HashMap<Uuid, (StoredAnswer, Option<DateTime<Utc>>)>,
    /// Query → the database it reads.
    queries: HashMap<Uuid, Uuid>,
    /// What each query answers.
    answers_by_query: HashMap<Uuid, u64>,
    /// Whether every answer is over `MAX_ANSWER_BYTES`.
    oversized: bool,
    /// (user, database) → owner?
    database_grants: HashMap<(String, Uuid), bool>,
    /// User → team.
    teams: HashMap<String, Uuid>,
    /// Who the artifact is shared with.
    artifact_audience: Vec<String>,
    /// Whether the artifact's public page serves.
    public_link: bool,
    /// Notices sent: (owner, actor, names).
    notices: Vec<(String, Option<String>, Vec<String>)>,
}

type Shared = Arc<Mutex<World>>;

struct FakeStore(Shared);

impl FakeStore {
    fn live(&self) -> Vec<SharedReadGrant> {
        self.0
            .lock()
            .unwrap()
            .grants
            .iter()
            .filter(|(_, revoked)| revoked.is_none())
            .map(|(grant, _)| grant.clone())
            .collect()
    }

    fn set_revoked(&self, grant_id: Uuid, reason: RevokeReason) -> bool {
        let mut world = self.0.lock().unwrap();
        let Some(entry) = world
            .grants
            .iter_mut()
            .find(|(grant, revoked)| grant.id == grant_id && revoked.is_none())
        else {
            return false;
        };
        entry.1 = Some(reason);
        world.answers.remove(&grant_id);
        true
    }
}

impl SharedReadStore for FakeStore {
    async fn live_grants(&self, document_id: &str) -> Result<Vec<SharedReadGrant>, ArtifactError> {
        Ok(self
            .live()
            .into_iter()
            .filter(|grant| grant.document_id == document_id)
            .collect())
    }

    async fn live_grant(
        &self,
        document_id: &str,
        name: &str,
    ) -> Result<Option<SharedReadGrant>, ArtifactError> {
        Ok(self
            .live()
            .into_iter()
            .find(|grant| grant.document_id == document_id && grant.name == name))
    }

    async fn answer(&self, grant_id: Uuid) -> Result<Option<StoredAnswer>, ArtifactError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .answers
            .get(&grant_id)
            .map(|(answer, _)| answer.clone()))
    }

    async fn approve(
        &self,
        grant: &SharedReadGrant,
        answer: &StoredAnswer,
        due: Option<DateTime<Utc>>,
    ) -> Result<(), ArtifactError> {
        if let Some(previous) = self.live_grant(&grant.document_id, &grant.name).await? {
            self.set_revoked(previous.id, RevokeReason::Replaced);
        }
        let mut world = self.0.lock().unwrap();
        world.grants.push((grant.clone(), None));
        world.answers.insert(grant.id, (answer.clone(), due));
        Ok(())
    }

    async fn revoke(
        &self,
        grant_id: Uuid,
        reason: RevokeReason,
        _now: DateTime<Utc>,
    ) -> Result<bool, ArtifactError> {
        Ok(self.set_revoked(grant_id, reason))
    }

    async fn store_refresh(
        &self,
        grant_id: Uuid,
        answer: &StoredAnswer,
        due: DateTime<Utc>,
    ) -> Result<bool, ArtifactError> {
        let mut world = self.0.lock().unwrap();
        Ok(world
            .answers
            .insert(grant_id, (answer.clone(), Some(due)))
            .is_some())
    }

    async fn defer_refresh(&self, grant_id: Uuid, due: DateTime<Utc>) -> Result<(), ArtifactError> {
        if let Some(entry) = self.0.lock().unwrap().answers.get_mut(&grant_id) {
            entry.1 = Some(due);
        }
        Ok(())
    }

    async fn database_changed(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<u64, ArtifactError> {
        let ids: Vec<Uuid> = self
            .live()
            .into_iter()
            .filter(|grant| grant.database_id == database_id && !grant.config.frozen)
            .map(|grant| grant.id)
            .collect();
        for id in &ids {
            self.defer_refresh(*id, now).await?;
        }
        Ok(ids.len() as u64)
    }

    async fn database_deleted(
        &self,
        database_id: Uuid,
        _now: DateTime<Utc>,
    ) -> Result<u64, ArtifactError> {
        let ids: Vec<Uuid> = self
            .live()
            .into_iter()
            .filter(|grant| grant.database_id == database_id)
            .map(|grant| grant.id)
            .collect();
        for id in &ids {
            self.set_revoked(*id, RevokeReason::DatabaseDeleted);
        }
        Ok(ids.len() as u64)
    }

    async fn claim_due(
        &self,
        now: DateTime<Utc>,
        _lease_until: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<SharedReadGrant>, ArtifactError> {
        let answers = self.0.lock().unwrap().answers.clone();
        Ok(self
            .live()
            .into_iter()
            .filter(|grant| {
                answers
                    .get(&grant.id)
                    .and_then(|(_, due)| *due)
                    .is_some_and(|due| due <= now)
            })
            .take(limit as usize)
            .collect())
    }

    async fn exposing(&self, database_id: Uuid) -> Result<Vec<ExposingArtifact>, ArtifactError> {
        let reads: Vec<String> = self
            .live()
            .into_iter()
            .filter(|grant| grant.database_id == database_id)
            .map(|grant| grant.name)
            .collect();
        Ok(if reads.is_empty() {
            Vec::new()
        } else {
            vec![ExposingArtifact {
                document_id: DOCUMENT.to_owned(),
                name: "Board".to_owned(),
                reads,
            }]
        })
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
        unimplemented!("shared reads read no history")
    }

    async fn insert_next(&self, _version: &ArtifactVersion) -> Result<bool, ArtifactError> {
        unimplemented!("shared reads save no versions")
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
        unimplemented!("shared reads create no documents")
    }

    async fn discard(&self, _document_id: &str) {}

    async fn get(&self, document_id: &str) -> Result<Option<ArtifactDocument>, ArtifactError> {
        Ok((document_id == DOCUMENT).then(|| ArtifactDocument {
            document_id: DOCUMENT.to_owned(),
            name: "Board".to_owned(),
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
        unimplemented!("shared reads ask about no grants")
    }

    async fn turn_off_link(&self, _document_id: &str) -> Result<(), ArtifactError> {
        unimplemented!("shared reads turn off no links")
    }
}

struct FakeQueries(Shared);

impl FakeQueries {
    fn grant(&self, user: &MacroUserIdStr<'static>, database: Uuid) -> Option<bool> {
        self.0
            .lock()
            .unwrap()
            .database_grants
            .get(&(user.as_ref().to_owned(), database))
            .copied()
    }
}

impl SharedQueries for FakeQueries {
    async fn target(
        &self,
        user: &MacroUserIdStr<'static>,
        query_id: Uuid,
    ) -> Result<Option<QueryTarget>, ArtifactError> {
        let database = self.0.lock().unwrap().queries.get(&query_id).copied();
        Ok(database
            .filter(|database| self.grant(user, *database).is_some())
            .map(|database_id| QueryTarget {
                database_id,
                database_name: "Sales".to_owned(),
            }))
    }

    async fn run(
        &self,
        user: &MacroUserIdStr<'static>,
        query_id: Uuid,
    ) -> Result<QueryRun, ArtifactError> {
        if self.target(user, query_id).await?.is_none() {
            return Ok(QueryRun::NoAccess);
        }
        let world = self.0.lock().unwrap();
        let rows = world.answers_by_query[&query_id];
        if world.oversized {
            return Ok(QueryRun::Answered(Answer {
                result: serde_json::json!({ "rows": "x".repeat(MAX_ANSWER_BYTES) }),
                row_count: rows,
            }));
        }
        Ok(QueryRun::Answered(answer(rows)))
    }

    async fn owns_database(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
    ) -> Result<bool, ArtifactError> {
        Ok(self.grant(user, database_id) == Some(true))
    }

    async fn can_view_database(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
    ) -> Result<bool, ArtifactError> {
        Ok(self.grant(user, database_id).is_some())
    }

    async fn database_name(&self, _database_id: Uuid) -> Result<Option<String>, ArtifactError> {
        Ok(Some("Sales".to_owned()))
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
        Ok(self.0.lock().unwrap().artifact_audience.clone())
    }

    async fn database_audience(&self, database_id: Uuid) -> Result<Vec<String>, ArtifactError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .database_grants
            .keys()
            .filter(|(_, database)| *database == database_id)
            .map(|(user, _)| user.clone())
            .collect())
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

type Service = SharedReadsService<
    FakeStore,
    FakeVersions,
    FakeDocuments,
    FakeQueries,
    FakePeople,
    FakeNotices,
    FakePolicies,
>;

/// Whether the artifact's public page serves.
struct FakePolicies(Shared);

impl ArtifactPolicies for FakePolicies {
    async fn public_link(
        &self,
        _document_id: &str,
    ) -> Result<Option<PublicLinkFacts>, ArtifactError> {
        let public = self.0.lock().unwrap().public_link;
        Ok(Some(PublicLinkFacts {
            link_is_public: public,
            team_allows: public,
        }))
    }

    async fn team_settings(&self, _team_id: Uuid) -> Result<TeamArtifactSettings, ArtifactError> {
        Ok(TeamArtifactSettings::default())
    }

    async fn set_team_settings(
        &self,
        _team_id: Uuid,
        settings: TeamArtifactSettings,
    ) -> Result<TeamArtifactSettings, ArtifactError> {
        Ok(settings)
    }

    async fn in_owner_team(
        &self,
        _document_id: &str,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<bool, ArtifactError> {
        Ok(false)
    }

    async fn owned_in_team(
        &self,
        _document_id: &str,
        _team_id: Uuid,
    ) -> Result<bool, ArtifactError> {
        Ok(false)
    }
}

fn declaring(reads: &[(&str, Uuid)]) -> Declares {
    Declares {
        shared: reads
            .iter()
            .map(|(name, query)| {
                (
                    (*name).to_owned(),
                    SharedReadDeclaration {
                        saved_query: *query,
                    },
                )
            })
            .collect(),
        ..Declares::default()
    }
}

/// Ava owns the artifact and Sales; the artifact declares `quotas` over
/// Sales and is shared with Ben, who cannot open Sales.
fn world() -> (Shared, Service) {
    let world: Shared = Arc::new(Mutex::new(World {
        versions: vec![declaring(&[("quotas", QUOTAS)])],
        owner: Some(ava()),
        queries: HashMap::from([(QUOTAS, SALES), (OTHER_QUERY, SALES)]),
        answers_by_query: HashMap::from([(QUOTAS, 6), (OTHER_QUERY, 9)]),
        database_grants: HashMap::from([((ava().as_ref().to_owned(), SALES), true)]),
        teams: HashMap::from([(ava().as_ref().to_owned(), TEAM)]),
        artifact_audience: vec![ava().as_ref().to_owned(), ben().as_ref().to_owned()],
        ..World::default()
    }));
    let service = SharedReadsService::new(
        FakeStore(world.clone()),
        FakeVersions(world.clone()),
        FakeDocuments(world.clone()),
        FakeQueries(world.clone()),
        FakePeople(world.clone()),
        FakeNotices(world.clone()),
        FakePolicies(world.clone()),
    );
    (world, service)
}

fn owner_receipt(user: MacroUserIdStr<'static>) -> EntityAccessReceipt<OwnerAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(user, DOCUMENT, EntityType::Document)
}

fn viewer(user: MacroUserIdStr<'static>) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(user, DOCUMENT, EntityType::Document)
}

fn kept(frozen: bool) -> GrantConfig {
    GrantConfig {
        frozen,
        ..GrantConfig::default()
    }
}

async fn approved(service: &Service, frozen: bool) -> SharedReadState {
    service
        .approve(&owner_receipt(ava()), "quotas", QUOTAS, kept(frozen), now())
        .await
        .expect("the owner shares her own database")
}

#[tokio::test]
async fn a_declared_read_waits_until_its_owner_approves_it() {
    let (_, service) = world();

    let error = service
        .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
        .await
        .unwrap_err();
    assert!(
        matches!(
            &error,
            ArtifactError::SharedReadWaiting { name, owner: Some(owner) }
                if name == "quotas" && owner == "ava@example.com"
        ),
        "{error:?}"
    );
    assert!(matches!(
        service
            .serve(SharedReadReader::Viewer(&viewer(ben())), "deals")
            .await,
        Err(ArtifactError::SharedReadNotShared(_))
    ));
}

#[tokio::test]
async fn an_approved_read_serves_its_stored_answer_to_viewers_and_visitors() {
    let (_, service) = world();
    let state = approved(&service, false).await;
    assert_eq!(state.status, SharedReadStatus::Approved);
    assert_eq!(state.row_count, Some(6));

    let viewer_receipt = viewer(ben());
    let visitor = PublicVisitor::verified_for(DOCUMENT);
    for reader in [
        SharedReadReader::Viewer(&viewer_receipt),
        SharedReadReader::Visitor(&visitor),
    ] {
        let served = service.serve(reader, "quotas").await.unwrap();
        assert_eq!(served.answer, answer(6));
        assert_eq!(served.shared_by.name, "ava@example.com");
        assert_eq!(served.refreshed_at, now());
        assert!(!served.frozen);
    }
}

#[tokio::test]
async fn only_the_recorded_owner_in_person_approves() {
    let (world, service) = world();
    // Ben holds Owner on Sales and Owner on the artifact through a share, but
    // is not its recorded owner.
    world
        .lock()
        .unwrap()
        .database_grants
        .insert((ben().as_ref().to_owned(), SALES), true);
    let bot_for_ava = EntityAccessReceipt::<OwnerAccessLevel>::dangerously_assert_bot(
        BotId::TEST_A.into_storage_id(),
        BotReceiptScope::User { acting_user: ava() },
        DOCUMENT,
        EntityType::Document,
    );
    for receipt in [owner_receipt(ben()), bot_for_ava] {
        assert!(matches!(
            service
                .approve(&receipt, "quotas", QUOTAS, kept(false), now())
                .await,
            Err(ArtifactError::NotArtifactOwner)
        ));
    }

    world.lock().unwrap().owner = None;
    assert!(matches!(
        service
            .approve(&owner_receipt(ava()), "quotas", QUOTAS, kept(false), now())
            .await,
        Err(ArtifactError::NotArtifactOwner)
    ));
    assert!(world.lock().unwrap().grants.is_empty());
}

#[tokio::test]
async fn approving_needs_owner_on_the_database_and_todays_declaration() {
    let (world, service) = world();
    world
        .lock()
        .unwrap()
        .database_grants
        .insert((ava().as_ref().to_owned(), SALES), false);
    assert!(matches!(
        service
            .approve(&owner_receipt(ava()), "quotas", QUOTAS, kept(false), now())
            .await,
        Err(ArtifactError::DatabaseNotOwned)
    ));

    world
        .lock()
        .unwrap()
        .database_grants
        .insert((ava().as_ref().to_owned(), SALES), true);
    assert!(matches!(
        service
            .approve(
                &owner_receipt(ava()),
                "quotas",
                OTHER_QUERY,
                kept(false),
                now()
            )
            .await,
        Err(ArtifactError::DeclarationChanged(_))
    ));
    assert!(world.lock().unwrap().grants.is_empty());
}

#[tokio::test]
async fn a_changed_declaration_waits_while_the_approved_query_keeps_serving() {
    let (world, service) = world();
    approved(&service, false).await;
    world
        .lock()
        .unwrap()
        .versions
        .push(declaring(&[("quotas", OTHER_QUERY)]));

    let overview = service.overview(&viewer(ben())).await.unwrap();
    assert_eq!(overview.reads.len(), 1);
    assert_eq!(overview.reads[0].status, SharedReadStatus::Changed);
    assert_eq!(overview.reads[0].declared_query, Some(OTHER_QUERY));
    assert!(!overview.caller_is_owner);
    assert_eq!(overview.audience, 2);
    assert_eq!(
        service
            .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
            .await
            .unwrap()
            .answer,
        answer(6)
    );

    // Approving the change replaces the grant and keeps the old one as the
    // audit trail.
    service
        .approve(
            &owner_receipt(ava()),
            "quotas",
            OTHER_QUERY,
            kept(false),
            now(),
        )
        .await
        .unwrap();
    let reasons: Vec<Option<RevokeReason>> = world
        .lock()
        .unwrap()
        .grants
        .iter()
        .map(|(_, reason)| *reason)
        .collect();
    assert_eq!(reasons, vec![Some(RevokeReason::Replaced), None]);
    assert_eq!(
        service
            .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
            .await
            .unwrap()
            .answer,
        answer(9)
    );
}

#[tokio::test]
async fn the_preview_counts_who_cannot_open_the_database_today() {
    let (_, service) = world();
    let preview = service
        .preview(&owner_receipt(ava()), "quotas")
        .await
        .unwrap();
    assert_eq!(preview.answer, answer(6));
    assert_eq!(preview.database_name, "Sales");
    assert_eq!(
        preview.exposure,
        Exposure {
            cannot_open: 1,
            audience: 2,
        }
    );
}

#[tokio::test]
async fn a_revoked_read_stops_serving() {
    let (world, service) = world();
    approved(&service, false).await;
    service
        .revoke(&owner_receipt(ava()), "quotas", now())
        .await
        .unwrap();
    assert!(matches!(
        service
            .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
            .await,
        Err(ArtifactError::SharedReadWaiting { .. })
    ));
    assert_eq!(
        world.lock().unwrap().grants[0].1,
        Some(RevokeReason::Revoked)
    );
}

#[tokio::test]
async fn a_due_read_is_rerun_as_its_approver() {
    let (world, service) = world();
    approved(&service, false).await;
    world.lock().unwrap().answers_by_query.insert(QUOTAS, 7);

    assert_eq!(service.database_changed(SALES, now()).await.unwrap(), 1);
    let later = now() + chrono::TimeDelta::minutes(1);
    assert_eq!(service.refresh_due(later, 10).await.unwrap(), 1);

    let served = service
        .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
        .await
        .unwrap();
    assert_eq!(served.answer, answer(7));
    assert_eq!(served.refreshed_at, later);
}

#[tokio::test]
async fn an_answer_over_the_limit_is_never_stored() {
    let (world, service) = world();
    world.lock().unwrap().oversized = true;
    let too_large = |result: Result<_, ArtifactError>| {
        matches!(
            result,
            Err(ArtifactError::SharedReadTooLarge { bytes, limit })
                if bytes > MAX_ANSWER_BYTES && limit == MAX_ANSWER_BYTES
        )
    };
    assert!(too_large(
        service
            .preview(&owner_receipt(ava()), "quotas")
            .await
            .map(|_| ())
    ));
    assert!(too_large(
        service
            .approve(&owner_receipt(ava()), "quotas", QUOTAS, kept(false), now())
            .await
            .map(|_| ())
    ));
    assert!(world.lock().unwrap().answers.is_empty());

    // A read that grows past the limit keeps serving its last answer, and is
    // tried again on the usual schedule rather than every few minutes.
    world.lock().unwrap().oversized = false;
    approved(&service, false).await;
    world.lock().unwrap().oversized = true;
    let later = now() + chrono::TimeDelta::minutes(1);
    assert!(too_large(
        service
            .refresh(&owner_receipt(ava()), "quotas", later)
            .await
            .map(|_| ())
    ));
    assert_eq!(service.database_changed(SALES, later).await.unwrap(), 1);
    assert_eq!(service.refresh_due(later, 10).await.unwrap(), 1);
    let served = service
        .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
        .await
        .unwrap();
    assert_eq!(served.answer, answer(6));
    assert_eq!(served.refreshed_at, now());
    let due = world.lock().unwrap().answers.values().next().unwrap().1;
    assert_eq!(due, Some(later + REFRESH_INTERVAL));
}

#[tokio::test]
async fn a_read_stops_when_its_approver_loses_access_or_leaves_the_team() {
    for (change, reason) in [
        (
            Box::new(|world: &mut World| {
                world.database_grants.clear();
            }) as Box<dyn Fn(&mut World)>,
            RevokeReason::AccessLost,
        ),
        (
            Box::new(|world: &mut World| {
                world.teams.clear();
            }),
            RevokeReason::LeftTeam,
        ),
    ] {
        for frozen in [false, true] {
            let (world, service) = world();
            approved(&service, frozen).await;
            change(&mut world.lock().unwrap());

            let due = now() + REFRESH_INTERVAL;
            assert_eq!(service.refresh_due(due, 10).await.unwrap(), 1);
            assert_eq!(world.lock().unwrap().grants[0].1, Some(reason), "{frozen}");
            assert!(matches!(
                service
                    .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
                    .await,
                Err(ArtifactError::SharedReadWaiting { .. })
            ));
        }
    }
}

#[tokio::test]
async fn a_public_link_holds_a_kept_up_to_date_read_unless_the_owner_chose_otherwise() {
    let (world, service) = world();
    approved(&service, false).await;
    world.lock().unwrap().public_link = true;
    world.lock().unwrap().answers_by_query.insert(QUOTAS, 7);

    // The database changed, but the public page holds the rows it had.
    assert_eq!(service.database_changed(SALES, now()).await.unwrap(), 1);
    let later = now() + chrono::TimeDelta::minutes(1);
    assert_eq!(service.refresh_due(later, 10).await.unwrap(), 1);
    let served = service
        .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
        .await
        .unwrap();
    assert_eq!(served.answer, answer(6));

    // The owner's own refresh shares today's rows once.
    service
        .refresh(&owner_receipt(ava()), "quotas", later)
        .await
        .unwrap();
    let served = service
        .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
        .await
        .unwrap();
    assert_eq!(served.answer, answer(7));

    // Approved to stay current on the public link, it is re-run as before.
    service
        .approve(
            &owner_receipt(ava()),
            "quotas",
            QUOTAS,
            GrantConfig {
                frozen: false,
                current_on_public_link: true,
            },
            later,
        )
        .await
        .unwrap();
    world.lock().unwrap().answers_by_query.insert(QUOTAS, 8);
    assert_eq!(service.database_changed(SALES, later).await.unwrap(), 1);
    let latest = later + chrono::TimeDelta::minutes(1);
    assert_eq!(service.refresh_due(latest, 10).await.unwrap(), 1);
    let served = service
        .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
        .await
        .unwrap();
    assert_eq!(served.answer, answer(8));

    // Frozen, keeping it current means nothing.
    let state = service
        .approve(
            &owner_receipt(ava()),
            "quotas",
            QUOTAS,
            GrantConfig {
                frozen: true,
                current_on_public_link: true,
            },
            latest,
        )
        .await
        .unwrap();
    assert!(!state.grant.unwrap().config.current_on_public_link);
}

#[tokio::test]
async fn a_frozen_read_is_never_rerun() {
    let (world, service) = world();
    approved(&service, true).await;
    world.lock().unwrap().answers_by_query.insert(QUOTAS, 7);

    assert_eq!(service.database_changed(SALES, now()).await.unwrap(), 0);
    assert_eq!(
        service
            .refresh_due(now() + REFRESH_INTERVAL, 10)
            .await
            .unwrap(),
        1
    );
    let served = service
        .serve(SharedReadReader::Viewer(&viewer(ben())), "quotas")
        .await
        .unwrap();
    assert_eq!(served.answer, answer(6));
    assert!(served.frozen);
}

#[tokio::test]
async fn a_deleted_database_stops_its_reads() {
    let (world, service) = world();
    approved(&service, false).await;
    assert_eq!(service.database_deleted(SALES, now()).await.unwrap(), 1);
    assert_eq!(
        world.lock().unwrap().grants[0].1,
        Some(RevokeReason::DatabaseDeleted)
    );
}

#[tokio::test]
async fn the_owner_is_told_when_someone_else_asks_to_share() {
    let (world, service) = world();
    let base = version(DOCUMENT, 1, Declares::default(), ava(), None);

    // Ava adding a read herself tells nobody.
    let own = version(DOCUMENT, 2, declaring(&[("quotas", QUOTAS)]), ava(), None);
    service.saved(Some(&base), &own).await;
    assert!(world.lock().unwrap().notices.is_empty());

    // An editor does, as the sender. So does an agent acting for Ava, with
    // no sender: the inbox drops a notice whose sender is its recipient.
    for (user_id, bot_id) in [(ben(), None), (ava(), Some(BotId::TEST_A))] {
        let theirs = version(
            DOCUMENT,
            2,
            declaring(&[("quotas", QUOTAS)]),
            user_id.clone(),
            bot_id,
        );
        service.saved(Some(&base), &theirs).await;
    }
    let notices = std::mem::take(&mut world.lock().unwrap().notices);
    assert_eq!(
        notices,
        vec![
            (
                ava().as_ref().to_owned(),
                Some(ben().as_ref().to_owned()),
                vec!["quotas".to_owned()]
            ),
            (ava().as_ref().to_owned(), None, vec!["quotas".to_owned()]),
        ]
    );

    // A read already approved as declared waits for nothing.
    approved(&service, false).await;
    let unchanged = version(DOCUMENT, 3, declaring(&[("quotas", QUOTAS)]), ben(), None);
    service.saved(Some(&base), &unchanged).await;
    assert!(world.lock().unwrap().notices.is_empty());
}

#[tokio::test]
async fn a_database_lists_the_artifacts_exposing_it_to_its_viewers() {
    let (_, service) = world();
    approved(&service, false).await;
    let exposing = service.exposing(&ava(), SALES).await.unwrap();
    assert_eq!(exposing.len(), 1);
    assert_eq!(exposing[0].reads, vec!["quotas".to_owned()]);
    assert!(matches!(
        service.exposing(&ben(), SALES).await,
        Err(ArtifactError::NotFound)
    ));
}
