#![recursion_limit = "256"]

//! A person or company someone adds reaches the lists their teammates have
//! open: through the real storage, access checks and Soup audiences, the
//! create's patch goes to everyone who can see the new record, and to no one
//! else. Each message is addressed to a person, so every device they have
//! open hears it, the creator's other ones included.

use std::sync::{Arc, Mutex};

use crm_core::{
    auth::CrmTeamReceipt,
    model::CrmError,
    record_visibility::{PrivateRecordsGate, RecordVisibility},
    service::{CrmService, CrmServiceImpl, NewCompany, NewContact},
};
use crm_outbound::{
    companies_repo::CompaniesRepositoryImpl, no_op_resolver::NoOpCompanyMetadataResolver,
};
use entity_access_core::{models::MemberTeamRole, service::EntityAccessServiceImpl};
use entity_access_outbound::PgAccessRepository;
use entity_kind::EntityType;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike as _, user_id::MacroUserIdStr};
use rootcause::Report;
use soup_realtime_core::{
    models::{Patch, SoupRealtimeMessage},
    ports::SoupRealtimePublisher,
    service::SoupRealtimeServiceImpl,
};
use soup_realtime_outbound::{
    crm_records::SoupCrmRecordChanges, entity_access::EntityAccessExpander,
};
use sqlx::PgPool;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

#[derive(Debug)]
struct PrivateRecordsOn;

#[async_trait::async_trait]
impl PrivateRecordsGate for PrivateRecordsOn {
    async fn enabled_for(&self, _: MacroUserIdStr<'_>) -> Result<bool, CrmError> {
        Ok(true)
    }
}

#[derive(Clone, Default)]
struct Published(Arc<Mutex<Vec<SoupRealtimeMessage>>>);

impl SoupRealtimePublisher for Published {
    async fn publish(&self, message: SoupRealtimeMessage) -> Result<(), Report> {
        self.0.lock().unwrap().push(message);
        Ok(())
    }
}

struct Crm {
    service: CrmServiceImpl<CompaniesRepositoryImpl, NoOpCompanyMetadataResolver>,
    access: EntityAccessServiceImpl<PgAccessRepository>,
    published: Published,
    tasks: TaskTracker,
}

impl Crm {
    fn new(pool: &PgPool) -> Self {
        let access = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
        let published = Published::default();
        let tasks = TaskTracker::new();
        let changes = SoupCrmRecordChanges::new(
            Arc::new(SoupRealtimeServiceImpl::new(
                EntityAccessExpander::new(access.clone()),
                published.clone(),
            )),
            Arc::new(EntityAccessExpander::new(access.clone())),
            tasks.clone(),
        );
        let service = CrmServiceImpl::new(
            CompaniesRepositoryImpl::new(pool.clone()),
            NoOpCompanyMetadataResolver,
        )
        .with_private_records_gate(Arc::new(PrivateRecordsOn))
        .with_record_changes(Arc::new(changes));
        Self {
            service,
            access,
            published,
            tasks,
        }
    }

    async fn creator(&self) -> CrmTeamReceipt<MemberTeamRole> {
        CrmTeamReceipt::for_user(
            &self.access,
            MacroUserIdStr::parse_from_str("macro|creator@example.com")
                .unwrap()
                .into_owned(),
        )
        .await
        .unwrap()
    }

    /// Who was told of which record since the last call, as
    /// (`kind:id`, person), sorted.
    async fn told(&self) -> Vec<(String, String)> {
        self.tasks.close();
        self.tasks.wait().await;
        self.tasks.reopen();
        let mut told = std::mem::take(&mut *self.published.0.lock().unwrap())
            .into_iter()
            .map(|message| {
                let Patch::Updated(entity) = message.patch else {
                    panic!("a create sends no deletion: {:?}", message.patch);
                };
                (
                    format!("{}:{}", entity.entity_type, entity.entity_id),
                    message.user_id.as_ref().to_owned(),
                )
            })
            .collect::<Vec<_>>();
        told.sort();
        told
    }
}

fn told_to(kind: EntityType, id: Uuid, people: &[&str]) -> Vec<(String, String)> {
    people
        .iter()
        .map(|person| {
            (
                format!("{kind}:{id}"),
                format!("macro|{person}@example.com"),
            )
        })
        .collect()
}

fn sorted(mut told: Vec<(String, String)>) -> Vec<(String, String)> {
    told.sort();
    told
}

/// Everyone in the team with CRM access sees a Team record.
const TEAM: &[&str] = &["admin", "creator", "teammate"];

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS", fixtures("record_creates/team.sql"))]
async fn a_team_company_reaches_every_teammate_and_a_just_me_one_only_its_owner(pool: PgPool) {
    let crm = Crm::new(&pool);
    let creator = crm.creator().await;

    let team = crm
        .service
        .create_company_with_request_id(
            &creator,
            NewCompany {
                name: "[dev-verify] Team company",
                domain: Some("team-company.example.com"),
                visibility: RecordVisibility::Team,
            },
            Some(Uuid::now_v7()),
        )
        .await
        .unwrap();
    assert_eq!(
        crm.told().await,
        told_to(EntityType::CrmCompany, team.company.id, TEAM)
    );

    let mine = crm
        .service
        .create_company_with_request_id(
            &creator,
            NewCompany {
                name: "[dev-verify] Own company",
                domain: Some("own-company.example.com"),
                visibility: RecordVisibility::Private,
            },
            Some(Uuid::now_v7()),
        )
        .await
        .unwrap();
    assert_eq!(
        crm.told().await,
        told_to(EntityType::CrmCompany, mine.company.id, &["creator"])
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS", fixtures("record_creates/team.sql"))]
async fn a_team_person_and_the_company_their_address_makes_reach_every_teammate(pool: PgPool) {
    let crm = Crm::new(&pool);
    let creator = crm.creator().await;

    let person = crm
        .service
        .create_team_contact_with_request_id(
            &creator,
            NewContact::team(
                "[dev-verify] Team person",
                Some("ada@new-company.example.com"),
            ),
            Some(Uuid::now_v7()),
        )
        .await
        .unwrap();
    let company = person
        .company_id
        .expect("filed under its address's company");
    assert_eq!(
        crm.told().await,
        sorted(
            told_to(EntityType::CrmCompany, company, TEAM)
                .into_iter()
                .chain(told_to(EntityType::CrmContact, person.id, TEAM))
                .collect()
        )
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS", fixtures("record_creates/team.sql"))]
async fn a_just_me_person_reaches_only_their_owner(pool: PgPool) {
    let crm = Crm::new(&pool);
    let creator = crm.creator().await;

    let person = crm
        .service
        .create_team_contact_with_request_id(
            &creator,
            NewContact {
                visibility: RecordVisibility::Private,
                ..NewContact::team("[dev-verify] Own person", Some("own@personal.example.com"))
            },
            Some(Uuid::now_v7()),
        )
        .await
        .unwrap();
    assert_eq!(person.company_id, None, "a private person makes no company");
    assert_eq!(
        crm.told().await,
        told_to(EntityType::CrmContact, person.id, &["creator"])
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS", fixtures("record_creates/team.sql"))]
async fn a_create_storage_refuses_tells_no_one(pool: PgPool) {
    let crm = Crm::new(&pool);
    let creator = crm.creator().await;
    let company = |name| NewCompany {
        name,
        domain: Some("taken.example.com"),
        visibility: RecordVisibility::Team,
    };
    crm.service
        .create_company_with_request_id(
            &creator,
            company("[dev-verify] First"),
            Some(Uuid::now_v7()),
        )
        .await
        .unwrap();
    crm.told().await;

    let refused = crm
        .service
        .create_company_with_request_id(
            &creator,
            company("[dev-verify] Second"),
            Some(Uuid::now_v7()),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(refused, CrmError::CompanyAlreadyExistsForTeam),
        "{refused:?}"
    );
    assert_eq!(crm.told().await, Vec::new());
}
