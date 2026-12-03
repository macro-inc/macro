//! A HubSpot import against the real ledger and an in-memory CRM: plan,
//! approve, write, re-run, resume after a failure, and a teammate's import.

use std::collections::HashSet;
use std::time::Duration;

use async_trait::async_trait;
use import_hubspot::domain::{
    Activity, Company, CompanyLink, Contact, Deal, DealPipeline, HubspotConnections, HubspotError,
    Inventory, Owner, PipelineKey, Portal, ReadProgress, RecordId, Stage,
};

use super::*;
use crate::domain::models::{CrmLoss, CrmLossCount, NotionImportReport};
use crate::domain::models::{WrittenKind, WrittenObject};
use crate::domain::ports::ImportError;
use crate::domain::ports::{
    CrmCreateRequest, CrmCreated, CrmImportWriter, CrmMatch, CrmMember, CrmRecordKind,
    CrmRequested, CrmResolved, CrmTarget, CrmTeam, DealOutcome, NewCrmContact, NewCrmNote,
    NewDealEntry,
};
use crate::domain::service::WorkspaceImporter;

mod activities;
mod busy;
mod cancel;
mod contacts;
mod deals;
mod handoff;
mod parked;
mod recorded;
mod resume;
mod team;
mod teammates;

fn id(value: &str) -> RecordId {
    RecordId::try_from(value.to_owned()).unwrap()
}

fn key(value: &str) -> PipelineKey {
    PipelineKey::try_from(value.to_owned()).unwrap()
}

fn link(company: &str, primary: bool) -> CompanyLink {
    CompanyLink {
        company: id(company),
        primary,
    }
}

fn company(record: &str, name: &str, domain: Option<&str>) -> Company {
    Company {
        id: id(record),
        name: Some(name.into()),
        domain: domain.map(str::to_owned),
        website: None,
        additional_domains: Vec::new(),
        owner: None,
    }
}

fn contact(record: &str, email: Option<&str>, companies: Vec<CompanyLink>) -> Contact {
    Contact {
        id: id(record),
        first_name: Some(format!("Person {record}")),
        last_name: None,
        email: email.map(str::to_owned),
        additional_emails: Vec::new(),
        companies,
        owner: None,
    }
}

fn deal(record: &str, stage: &str, companies: Vec<CompanyLink>) -> Deal {
    Deal {
        id: id(record),
        name: Some(format!("Deal {record}")),
        pipeline: Some(key("default")),
        stage: Some(key(stage)),
        amount: Some(100.0),
        currency: None,
        close_date: Some("2026-03-01T00:00:00Z".into()),
        companies,
        owner: None,
    }
}

/// A small portal with one of each case the write must handle.
fn portal(owner_email: &str) -> Inventory {
    Inventory {
        portal: Portal {
            id: 248109388,
            currency: Some("USD".into()),
            ui_domain: Some("app.hubspot.com".into()),
        },
        owners: vec![
            Owner {
                id: id("1"),
                email: Some(owner_email.to_uppercase()),
                archived: false,
            },
            Owner {
                id: id("2"),
                email: Some("outsider@example.org".into()),
                archived: false,
            },
        ],
        pipelines: vec![DealPipeline {
            id: key("default"),
            label: "Sales Pipeline".into(),
            stages: vec![
                Stage {
                    id: key("open"),
                    label: "Open".into(),
                    closed: false,
                    probability: Some(0.2),
                },
                Stage {
                    id: key("won"),
                    label: "Closed won".into(),
                    closed: true,
                    probability: Some(1.0),
                },
                Stage {
                    id: key("lost"),
                    label: "Closed lost".into(),
                    closed: true,
                    probability: Some(0.0),
                },
            ],
        }],
        companies: vec![
            company("10", "Acme", Some("acme.example")),
            // Same domain: one Macro company.
            company("11", "Acme EU", Some("ACME.example")),
            // A personal provider: created by name only.
            company("12", "Gmail person", Some("gmail.com")),
            company("13", "No domain", None),
        ],
        contacts: vec![
            contact(
                "20",
                Some("ada@acme.example"),
                vec![link("10", true), link("13", false)],
            ),
            contact("21", None, vec![]),
            contact("22", Some("bob@acme.example"), vec![link("10", false)]),
            // Same primary address as 20: one CRM contact.
            contact("23", Some("ADA@acme.example"), vec![]),
            // Its further address is never used to match.
            Contact {
                additional_emails: vec!["carol.home@example.net".into()],
                ..contact("24", Some("carol@acme.example"), vec![link("10", true)])
            },
        ],
        deals: vec![
            Deal {
                owner: Some(id("1")),
                ..deal("30", "won", vec![link("13", false), link("10", true)])
            },
            Deal {
                owner: Some(id("2")),
                currency: Some("ISK".into()),
                ..deal("31", "lost", vec![link("12", true)])
            },
            // No company: skipped, counted.
            deal("32", "open", vec![]),
        ],
        custom_properties: Vec::new(),
        warnings: Vec::new(),
    }
}

/// A connected portal and its logged activities.
struct Reader(Inventory, Vec<Activity>);

#[async_trait]
impl HubspotConnections for Reader {
    async fn connected(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> std::result::Result<bool, HubspotError> {
        Ok(true)
    }
    async fn inventory(
        &self,
        _: &MacroUserIdStr<'static>,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> std::result::Result<Inventory, HubspotError> {
        progress(ReadProgress {
            companies: self.0.companies.len(),
            contacts: self.0.contacts.len(),
            deals: self.0.deals.len(),
            activities: 0,
        });
        Ok(self.0.clone())
    }
    async fn inventory_with_activities(
        &self,
        user: &MacroUserIdStr<'static>,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> std::result::Result<(Inventory, Vec<Activity>), HubspotError> {
        Ok((self.inventory(user, progress).await?, self.1.clone()))
    }
}

/// A user who has not connected HubSpot.
struct Disconnected;

#[async_trait]
impl HubspotConnections for Disconnected {
    async fn connected(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> std::result::Result<bool, HubspotError> {
        Ok(false)
    }
    async fn inventory(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> std::result::Result<Inventory, HubspotError> {
        Err(HubspotError::NotConnected)
    }
    async fn inventory_with_activities(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> std::result::Result<(Inventory, Vec<Activity>), HubspotError> {
        Err(HubspotError::NotConnected)
    }
}

/// Work a create runs first, once.
pub(super) type Hook = std::pin::Pin<Box<dyn Future<Output = ()> + Send>>;

/// A team's CRM in memory: natural keys behave like CRM's (one company per
/// domain, one contact per address).
#[derive(Default)]
pub(super) struct Crm {
    team: Option<CrmTeam>,
    pub(super) pipelines: Mutex<Vec<(Uuid, String, Vec<String>)>>,
    pub(super) companies: Mutex<Vec<(Uuid, String, Option<String>)>>,
    pub(super) contacts: Mutex<Vec<(Uuid, NewCrmContact)>>,
    pub(super) entries: Mutex<Vec<(Uuid, Uuid, NewDealEntry)>>,
    /// Notes by document id, as the documents service keeps them.
    pub(super) notes: Mutex<Vec<(Uuid, NewCrmNote)>>,
    /// Every call that asked for a note, whether or not it made one.
    note_requests: std::sync::atomic::AtomicUsize,
    /// Contacts with these names fail to be created, once each.
    failing_contacts: Mutex<HashSet<String>>,
    /// Companies with these names fail to be created.
    failing_companies: Mutex<HashSet<String>>,
    /// Records with these names are created, then the call fails, as a crash
    /// between creating and recording would; once each.
    crash_after_create: Mutex<HashSet<String>>,
    /// Every address contacts were looked up by.
    email_lookups: Mutex<Vec<String>>,
    /// Reads of a company's pipeline entries.
    entry_reads: std::sync::atomic::AtomicUsize,
    /// Creating the company with this name signals shutdown and fails, as a
    /// call cut short by the process stopping would.
    stop_on_create: Mutex<Option<(String, CancellationToken)>>,
    /// Creating the company with this name first settles this ledger row
    /// elsewhere, so the write finds it no longer importing.
    settle_on_create: Mutex<Option<(String, PgPool, String)>>,
    /// Run when the first pipeline is created, as a teammate's write
    /// finishing meanwhile would.
    pub(super) on_pipeline: Mutex<Option<Hook>>,
    /// Run when the first company is created, as a teammate's write
    /// finishing meanwhile would.
    pub(super) on_company: Mutex<Option<Hook>>,
    /// The record each create request made, as CRM keeps it: a repeated
    /// request gets that record back.
    requests: Mutex<std::collections::HashMap<CrmCreateRequest, Uuid>>,
    /// Requests CRM made the record of but did not finish (a contact's
    /// further addresses).
    unfinished: Mutex<HashSet<CrmCreateRequest>>,
    /// The user's team changed since the plan: every request is refused.
    team_changed: std::sync::atomic::AtomicBool,
    /// Companies and contacts merged away, by the survivor each became.
    pub(super) merged: Mutex<std::collections::HashMap<Uuid, Uuid>>,
    /// Creating a company or contact with one of these names first says so
    /// on the first notify and waits for the second, once each.
    pub(super) pauses: Mutex<std::collections::HashMap<String, (Arc<Notify>, Arc<Notify>)>>,
    /// Users from whom every recorded company is hidden.
    pub(super) hidden_from: Mutex<HashSet<String>>,
    /// Each user's team as CRM sees it: a resolve for any other team is a
    /// team change, as CRM's is.
    pub(super) memberships: Mutex<std::collections::HashMap<String, Uuid>>,
    /// The user and team of every resolve, in order.
    pub(super) resolved: Mutex<Vec<(String, Uuid)>>,
}

impl Crm {
    /// The record an earlier create with `request` made.
    fn made(&self, request: CrmCreateRequest) -> Option<Uuid> {
        self.requests.lock().unwrap().get(&request).copied()
    }

    fn record(&self, request: CrmCreateRequest, id: Uuid) {
        self.requests.lock().unwrap().insert(request, id);
    }

    /// Whether record `id` is still in this CRM.
    fn live(&self, id: Uuid) -> bool {
        self.companies
            .lock()
            .unwrap()
            .iter()
            .any(|(c, ..)| *c == id)
            || self.contacts.lock().unwrap().iter().any(|(c, _)| *c == id)
            || self
                .pipelines
                .lock()
                .unwrap()
                .iter()
                .any(|(p, ..)| *p == id)
            || self.entries.lock().unwrap().iter().any(|(e, ..)| *e == id)
    }

    /// What an earlier create with `request` made, as CRM resolves it.
    fn replay(&self, request: CrmCreateRequest) -> Option<CrmCreated> {
        let id = self.made(request)?;
        Some(if self.live(id) {
            CrmCreated::Replayed(id)
        } else {
            CrmCreated::Unavailable
        })
    }

    /// Hold a create of `name` until the test lets it go, when asked to.
    async fn pause(&self, name: &str) {
        let pause = self.pauses.lock().unwrap().remove(name);
        if let Some((reached, resume)) = pause {
            reached.notify_one();
            resume.notified().await;
        }
    }

    fn crash(&self, name: &str) -> anyhow::Result<()> {
        if self.crash_after_create.lock().unwrap().remove(name) {
            anyhow::bail!("the process stopped");
        }
        Ok(())
    }
}

#[async_trait]
impl CrmImportWriter for Crm {
    async fn crm_team(&self, _: &MacroUserIdStr<'static>) -> anyhow::Result<Option<CrmTeam>> {
        Ok(self.team.clone())
    }
    fn company_domain(&self, raw: &str) -> Option<String> {
        let domain = raw.trim().to_lowercase();
        (domain.contains('.') && domain != "gmail.com").then_some(domain)
    }
    fn supports_currency(&self, code: &str) -> bool {
        ["USD", "EUR", "GBP", "JPY"].contains(&code)
    }
    async fn company_by_domain(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
        domain: &str,
    ) -> anyhow::Result<CrmMatch> {
        if self.team_changed.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(CrmMatch::TeamChanged);
        }
        Ok(self
            .companies
            .lock()
            .unwrap()
            .iter()
            .find(|(_, _, d)| d.as_deref() == Some(domain))
            .map_or(CrmMatch::Missing, |(id, _, _)| CrmMatch::Existing(*id)))
    }
    async fn create_company(
        &self,
        _: &MacroUserIdStr<'static>,
        name: &str,
        domain: Option<&str>,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        self.pause(name).await;
        if let Some(made) = self.replay(request) {
            return Ok(made);
        }
        if self.failing_companies.lock().unwrap().contains(name) {
            anyhow::bail!("CRM refused the company");
        }
        let stop = self
            .stop_on_create
            .lock()
            .unwrap()
            .take_if(|(stop, _)| stop == name);
        if let Some((_, shutdown)) = stop {
            shutdown.cancel();
            anyhow::bail!("the process is stopping");
        }
        let settle = self
            .settle_on_create
            .lock()
            .unwrap()
            .take_if(|(settle, ..)| settle == name);
        if let Some((_, pool, key)) = settle {
            sqlx::query!(
                "UPDATE import_entity SET status = 'discarded' WHERE foreign_id = $1",
                key
            )
            .execute(&pool)
            .await?;
        }
        let hook = self.on_company.lock().unwrap().take();
        if let Some(hook) = hook {
            hook.await;
        }
        let id = Uuid::now_v7();
        self.companies
            .lock()
            .unwrap()
            .push((id, name.into(), domain.map(str::to_owned)));
        self.record(request, id);
        self.crash(name)?;
        Ok(CrmCreated::Created(id))
    }
    async fn contact_by_email(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
        email: &str,
    ) -> anyhow::Result<CrmMatch> {
        if self.team_changed.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(CrmMatch::TeamChanged);
        }
        self.email_lookups.lock().unwrap().push(email.to_owned());
        Ok(self
            .contacts
            .lock()
            .unwrap()
            .iter()
            .find(|(_, c)| c.emails.iter().any(|e| e == email))
            .map_or(CrmMatch::Missing, |(id, _)| CrmMatch::Existing(*id)))
    }
    async fn create_contact(
        &self,
        _: &MacroUserIdStr<'static>,
        contact: &NewCrmContact,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        self.pause(&contact.name).await;
        if let Some(made) = self.replay(request) {
            if let CrmCreated::Replayed(id) = made
                && self.unfinished.lock().unwrap().remove(&request)
            {
                let mut contacts = self.contacts.lock().unwrap();
                if let Some((_, existing)) = contacts.iter_mut().find(|(c, _)| *c == id) {
                    for email in &contact.emails {
                        if !existing.emails.contains(email) {
                            existing.emails.push(email.clone());
                        }
                    }
                }
                return Ok(CrmCreated::Resumed(id));
            }
            return Ok(made);
        }
        if self.failing_contacts.lock().unwrap().remove(&contact.name) {
            anyhow::bail!("CRM was unavailable");
        }
        let id = Uuid::now_v7();
        self.contacts.lock().unwrap().push((id, contact.clone()));
        self.record(request, id);
        self.crash(&contact.name)?;
        Ok(CrmCreated::Created(id))
    }
    async fn create_deal_pipeline(
        &self,
        _: &MacroUserIdStr<'static>,
        name: &str,
        stages: &[String],
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        if self.team_changed.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(CrmCreated::TeamChanged);
        }
        if let Some(made) = self.replay(request) {
            return Ok(made);
        }
        let hook = self.on_pipeline.lock().unwrap().take();
        if let Some(hook) = hook {
            hook.await;
        }
        let id = Uuid::now_v7();
        self.pipelines
            .lock()
            .unwrap()
            .push((id, name.into(), stages.to_vec()));
        self.record(request, id);
        self.crash(name)?;
        Ok(CrmCreated::Created(id))
    }
    async fn deal_entries(
        &self,
        _: &MacroUserIdStr<'static>,
        pipeline: Uuid,
        company: Uuid,
    ) -> anyhow::Result<std::collections::HashMap<String, Uuid>> {
        self.entry_reads
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self
            .entries
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, p, e)| *p == pipeline && e.company == company)
            .map(|(id, _, e)| (e.link.clone(), *id))
            .collect())
    }
    async fn add_deal_entry(
        &self,
        _: &MacroUserIdStr<'static>,
        pipeline: Uuid,
        deal: &NewDealEntry,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        if let Some(made) = self.replay(request) {
            return Ok(made);
        }
        let id = Uuid::now_v7();
        self.entries
            .lock()
            .unwrap()
            .push((id, pipeline, deal.clone()));
        self.record(request, id);
        self.crash(&deal.name)?;
        Ok(CrmCreated::Created(id))
    }
    async fn create_note(
        &self,
        _: &MacroUserIdStr<'static>,
        note: &NewCrmNote,
        request: CrmCreateRequest,
    ) -> anyhow::Result<CrmCreated> {
        self.note_requests
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if self.team_changed.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(CrmCreated::TeamChanged);
        }
        // The note's document id is the request's, so a repeated request
        // finds the document: it keeps its content and is filed again.
        let id = request.as_uuid();
        let mut notes = self.notes.lock().unwrap();
        if let Some((_, existing)) = notes.iter_mut().find(|(made, _)| *made == id) {
            // As the adapter does: what an earlier attempt filed it under
            // is replaced, an emptied list included.
            existing.companies = note.companies.clone();
            existing.contacts = note.contacts.clone();
            return Ok(CrmCreated::Replayed(id));
        }
        notes.push((id, note.clone()));
        drop(notes);
        self.crash(&note.name)?;
        Ok(CrmCreated::Created(id))
    }
    async fn requested(
        &self,
        _: &MacroUserIdStr<'static>,
        _: CrmRecordKind,
        request: CrmCreateRequest,
        _: Option<Uuid>,
    ) -> anyhow::Result<CrmRequested> {
        if self.team_changed.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(CrmRequested::TeamChanged);
        }
        Ok(match self.replay(request) {
            None => CrmRequested::Fresh,
            Some(CrmCreated::Replayed(id))
                if self.unfinished.lock().unwrap().contains(&request) =>
            {
                CrmRequested::Unfinished(id)
            }
            Some(CrmCreated::Replayed(id)) => CrmRequested::Made(id),
            Some(other) => {
                anyhow::ensure!(other == CrmCreated::Unavailable, "unexpected {other:?}");
                CrmRequested::Unavailable
            }
        })
    }
    async fn resolve(
        &self,
        user: &MacroUserIdStr<'static>,
        team: Uuid,
        target: CrmTarget,
    ) -> anyhow::Result<CrmResolved> {
        self.resolved
            .lock()
            .unwrap()
            .push((user.as_ref().to_owned(), team));
        let member_of = self.memberships.lock().unwrap().get(user.as_ref()).copied();
        if self.team_changed.load(std::sync::atomic::Ordering::SeqCst) || member_of != Some(team) {
            return Ok(CrmResolved::TeamChanged);
        }
        if matches!(target, CrmTarget::Company(_))
            && self.hidden_from.lock().unwrap().contains(user.as_ref())
        {
            return Ok(CrmResolved::Unavailable);
        }
        let live = match target {
            CrmTarget::Company(id) => {
                let now = self.merged.lock().unwrap().get(&id).copied().unwrap_or(id);
                let companies = self.companies.lock().unwrap();
                companies.iter().any(|(c, ..)| *c == now).then_some(now)
            }
            CrmTarget::Contact(id) => {
                let now = self.merged.lock().unwrap().get(&id).copied().unwrap_or(id);
                let contacts = self.contacts.lock().unwrap();
                contacts.iter().any(|(c, _)| *c == now).then_some(now)
            }
            CrmTarget::Pipeline(id) => {
                let pipelines = self.pipelines.lock().unwrap();
                pipelines.iter().any(|(p, ..)| *p == id).then_some(id)
            }
            CrmTarget::DealEntry { pipeline, entry } => {
                let entries = self.entries.lock().unwrap();
                entries
                    .iter()
                    .any(|(e, p, _)| *e == entry && *p == pipeline)
                    .then_some(entry)
            }
        };
        Ok(live.map_or(CrmResolved::Unavailable, CrmResolved::Live))
    }
}

fn hubspot_service(
    pool: &PgPool,
    inventory: Inventory,
    crm: Arc<Crm>,
    tracker: TaskTracker,
) -> Service {
    service(pool, Writer::default(), CancellationToken::new(), tracker)
        .with_hubspot(Arc::new(Reader(inventory, Vec::new())))
        .with_crm_writer(crm)
}

/// A review for `owner`'s HubSpot plan, as the agent presents it.
async fn present(pool: &PgPool, service: &Service, owner: &MacroUserIdStr<'static>) -> Uuid {
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        owner.as_ref(),
    )
    .execute(pool)
    .await
    .unwrap();
    let review = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
        review,
        session,
    )
    .execute(pool)
    .await
    .unwrap();
    service
        .attach_workspace_review(
            owner,
            ImportSource::Hubspot,
            review,
            AgentSessionId::new_from_uuid(session),
        )
        .await
        .unwrap();
    review
}

/// A planned and presented HubSpot import, not yet approved.
struct Planned {
    service: Service,
    tracker: TaskTracker,
    review: Uuid,
}

async fn plan(
    pool: &PgPool,
    inventory: Inventory,
    crm: Arc<Crm>,
    owner: &MacroUserIdStr<'static>,
) -> Planned {
    let tracker = TaskTracker::new();
    let service = hubspot_service(pool, inventory, crm, tracker.clone());
    let planned = service
        .prepare_workspace_import(owner, ImportSource::Hubspot, None, Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(pool, &service, owner).await;
    Planned {
        service,
        tracker,
        review,
    }
}

/// Approve with `choices` and wait for the write to end.
async fn finish(
    planned: Planned,
    owner: &MacroUserIdStr<'static>,
    choices: NotionWriteChoices,
) -> NotionImportReport {
    let Planned {
        service,
        tracker,
        review,
    } = planned;
    match service
        .start_workspace_write(owner, ImportSource::Hubspot, review, choices)
        .await
    {
        Ok(_) => {}
        // A re-run whose plan holds nothing new.
        Err(ImportError::NotReady(_)) => {}
        Err(error) => panic!("{error:?}"),
    }
    tracker.close();
    tracker.wait().await;
    service
        .workspace_import_report(owner, ImportSource::Hubspot)
        .await
        .unwrap()
}

/// Plan, present, approve and finish writing one HubSpot import.
async fn import(
    pool: &PgPool,
    inventory: Inventory,
    crm: Arc<Crm>,
    owner: &MacroUserIdStr<'static>,
) -> NotionImportReport {
    let planned = plan(pool, inventory, crm, owner).await;
    finish(planned, owner, NotionWriteChoices::default()).await
}

/// The ledger row planned for a HubSpot object.
async fn row_id(pool: &PgPool, owner: &MacroUserIdStr<'static>, key: &str) -> Uuid {
    PgImportRepo::new(pool.clone())
        .list(owner, Some(ImportSource::Hubspot), None)
        .await
        .unwrap()
        .into_iter()
        .find(|row| row.foreign_id == format!("248109388:{key}"))
        .unwrap()
        .id
}

pub(super) fn crm_for(team: Uuid, members: &[&MacroUserIdStr<'static>]) -> Arc<Crm> {
    Arc::new(Crm {
        team: Some(CrmTeam {
            team_id: team,
            members: members
                .iter()
                .map(|member| CrmMember {
                    email: member.as_ref().trim_start_matches("macro|").to_owned(),
                    user_id: member.as_ref().to_owned(),
                })
                .collect(),
        }),
        memberships: Mutex::new(
            members
                .iter()
                .map(|member| (member.as_ref().to_owned(), team))
                .collect(),
        ),
        ..Crm::default()
    })
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn writes_a_portal_into_the_crm_and_reruns_add_nothing(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-owner", team).await;
    let crm = crm_for(team, &[&owner]);
    let inventory = portal("hubspot-owner@example.com");

    let report = import(&pool, inventory.clone(), crm.clone(), &owner).await;

    // One pipeline with its stages in order.
    let pipelines = crm.pipelines.lock().unwrap().clone();
    assert_eq!(pipelines.len(), 1);
    assert_eq!(pipelines[0].1, "Sales Pipeline");
    assert_eq!(pipelines[0].2, ["Open", "Closed won", "Closed lost"]);

    // Two HubSpot companies on one domain become one CRM company; a personal
    // provider domain is dropped, never sent to CRM.
    let companies = crm.companies.lock().unwrap().clone();
    let mut written: Vec<_> = companies
        .iter()
        .map(|(_, name, domain)| (name.as_str(), domain.as_deref()))
        .collect();
    written.sort();
    // Whichever of the two Acme rows is written first names the company.
    assert_eq!(written.len(), 3, "{written:?}");
    assert!(written.contains(&("Gmail person", None)));
    assert!(written.contains(&("No domain", None)));
    let (acme, _, _) = companies
        .iter()
        .find(|(_, _, domain)| domain.as_deref() == Some("acme.example"))
        .unwrap()
        .clone();

    // Contacts are filed under their primary company.
    let contacts = crm.contacts.lock().unwrap().clone();
    assert_eq!(contacts.len(), 4);
    // Contacts are matched by their primary address only.
    let lookups = crm.email_lookups.lock().unwrap().clone();
    assert!(
        !lookups
            .iter()
            .any(|email| email == "carol.home@example.net"),
        "{lookups:?}"
    );
    let by_email = |email: &str| {
        contacts
            .iter()
            .find(|(_, c)| c.emails.first().map(String::as_str) == Some(email))
            .map(|(_, c)| c.clone())
            .unwrap()
    };
    assert_eq!(by_email("ada@acme.example").company, Some(acme));
    assert_eq!(by_email("ada@acme.example").emails, ["ada@acme.example"]);
    let unnamed: Vec<_> = contacts
        .iter()
        .filter(|(_, c)| c.emails.is_empty())
        .collect();
    assert_eq!(unnamed.len(), 1);
    assert_eq!(unnamed[0].1.company, None);
    assert_eq!(unnamed[0].1.name, "Person 21");

    // Deals: the won one tracks its primary company and its member owner; the
    // ISK one keeps no amount; the one without a company is not written.
    let entries = crm.entries.lock().unwrap().clone();
    assert_eq!(entries.len(), 2);
    let entry = |record: &str| {
        entries
            .iter()
            .find(|(_, _, e)| e.link.ends_with(&format!("/0-3/{record}")))
            .unwrap()
            .clone()
    };
    let (_, pipeline, won) = entry("30");
    assert_eq!(pipeline, pipelines[0].0);
    assert_eq!(won.company, acme);
    assert_eq!(won.stage.as_deref(), Some("Closed won"));
    assert_eq!(won.outcome, DealOutcome::Won);
    assert_eq!(won.amount, Some(100.0));
    assert_eq!(won.currency.as_deref(), Some("USD"));
    assert_eq!(won.close_date.as_deref(), Some("2026-03-01"));
    // The owner is stored as the member's Macro user id.
    assert_eq!(won.owner.as_deref(), Some(owner.as_ref()));
    assert_eq!(
        won.link,
        "https://app.hubspot.com/contacts/248109388/record/0-3/30"
    );
    let (_, _, lost) = entry("31");
    assert_eq!(lost.outcome, DealOutcome::Lost);
    assert_eq!(lost.amount, None);
    assert_eq!(lost.currency, None);
    assert_eq!(lost.owner, None);

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let hubspot = report.hubspot.unwrap();
    assert_eq!(
        (
            hubspot.pipelines,
            hubspot.companies,
            hubspot.contacts,
            hubspot.deals
        ),
        (1, 4, 5, 3)
    );
    // Company 11 shares Acme's domain and contact 23 shares Ada's address:
    // both link to the record their twin created.
    assert_eq!((hubspot.created, hubspot.linked), (10, 2));
    assert_eq!((hubspot.owners, hubspot.owners_matched), (2, 1));
    assert_eq!(
        hubspot.losses,
        [
            CrmLossCount {
                loss: CrmLoss::OwnerNotMember,
                count: 1
            },
            CrmLossCount {
                loss: CrmLoss::DealWithoutCompany,
                count: 1
            },
            CrmLossCount {
                loss: CrmLoss::ExtraCompanyLinks,
                count: 2
            },
            CrmLossCount {
                loss: CrmLoss::DomainRejected,
                count: 1
            },
            CrmLossCount {
                loss: CrmLoss::UnsupportedCurrency,
                count: 1
            },
            CrmLossCount {
                loss: CrmLoss::MergedCompany,
                count: 1
            },
            CrmLossCount {
                loss: CrmLoss::MergedContact,
                count: 1
            },
        ]
    );

    // A second run of the same portal creates nothing.
    import(&pool, inventory, crm.clone(), &owner).await;
    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
    assert_eq!(crm.companies.lock().unwrap().len(), 3);
    assert_eq!(crm.contacts.lock().unwrap().len(), 4);
    assert_eq!(crm.entries.lock().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_object_is_reported_and_the_next_run_writes_only_it(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-retry", team).await;
    let crm = crm_for(team, &[&owner]);
    crm.failing_contacts
        .lock()
        .unwrap()
        .insert("Person 22".into());
    let inventory = portal("hubspot-retry@example.com");

    let report = import(&pool, inventory.clone(), crm.clone(), &owner).await;
    assert_eq!(report.failures.len(), 1, "{report:?}");
    assert_eq!(
        report.error.as_deref(),
        Some("1 objects could not be imported. Plan again to retry them.")
    );
    assert_eq!(
        report.failures[0].reason.as_deref(),
        Some("CRM was unavailable")
    );
    assert_eq!(crm.contacts.lock().unwrap().len(), 3);

    let report = import(&pool, inventory, crm.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(crm.contacts.lock().unwrap().len(), 4);
    assert_eq!(crm.companies.lock().unwrap().len(), 3);
    assert_eq!(crm.entries.lock().unwrap().len(), 2);
    let emails: HashSet<_> = crm
        .contacts
        .lock()
        .unwrap()
        .iter()
        .flat_map(|(_, c)| c.emails.clone())
        .collect();
    assert_eq!(emails.len(), 4);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_crm_access_nothing_is_planned(pool: PgPool) {
    let owner = teammate(&pool, "hubspot-denied", Uuid::now_v7()).await;
    let service = hubspot_service(
        &pool,
        portal("hubspot-denied@example.com"),
        Arc::new(Crm::default()),
        TaskTracker::new(),
    );
    let result = service
        .prepare_workspace_import(&owner, ImportSource::Hubspot, None, Duration::from_secs(5))
        .await;
    assert!(
        matches!(result, Err(ImportError::CrmAccessRequired)),
        "{result:?}"
    );
    assert!(
        PgImportRepo::new(pool)
            .list(&owner, Some(ImportSource::Hubspot), None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_a_connection_the_user_is_asked_to_connect_and_no_import_fails(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-unconnected", team).await;
    let crm = crm_for(team, &[&owner]);
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_hubspot(Arc::new(Disconnected))
    .with_crm_writer(crm);

    let result = service
        .prepare_workspace_import(&owner, ImportSource::Hubspot, None, Duration::from_secs(5))
        .await;

    assert!(
        matches!(
            result,
            Err(ImportError::Hubspot(HubspotError::NotConnected))
        ),
        "{result:?}"
    );
    // No run was started, so nothing shows a failed import.
    let report = service
        .workspace_import_report(&owner, ImportSource::Hubspot)
        .await
        .unwrap();
    assert_eq!(report.status, None, "{report:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_staged_before_the_crm_import_was_shared_is_written(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "hubspot-stored-row", team).await;
    let crm = crm_for(team, &[&owner]);
    let planned = plan(
        &pool,
        portal("hubspot-stored-row@example.com"),
        crm.clone(),
        &owner,
    )
    .await;
    // The company row as a plan stored it before the plan and write moved out of the
    // HubSpot module.
    let stored = serde_json::json!({
        "title": "Acme (stored)",
        "url": "https://app.hubspot.com/contacts/248109388/record/0-2/10",
        "plan": {"path": [], "shared": true, "decision": "copy", "shareable": false},
        "object": {"type": "company", "value": {"domain": "stored.example"}},
        "losses": ["company_owner"]
    });
    let acme = row_id(&pool, &owner, "company:10").await;
    sqlx::query!(
        "UPDATE import_entity SET metadata = $1 WHERE id = $2",
        stored,
        acme
    )
    .execute(&pool)
    .await
    .unwrap();

    let report = finish(planned, &owner, NotionWriteChoices::default()).await;

    assert!(report.failures.is_empty(), "{:?}", report.failures);
    let companies = crm.companies.lock().unwrap();
    assert!(
        companies
            .iter()
            .any(|(_, name, domain)| name == "Acme (stored)"
                && domain.as_deref() == Some("stored.example")),
        "{companies:?}"
    );
}
