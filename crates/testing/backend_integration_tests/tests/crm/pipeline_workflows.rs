#![recursion_limit = "256"]

//! Pipeline workflows as an agent drives them: records and fields by name,
//! through the real pipeline, CRM and access services.

use crm_core::model::TeamStage;
use entity_access_outbound::PgAccessRepository;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker_core::NoopMacroEventBroker;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use properties_outbound::properties_pg_repo::PropertiesPgRepo;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;
use {
    crm_core::auth::CrmTeamReceipt, crm_core::model::CrmError, crm_core::pipeline_workflows::*,
    crm_core::pipelines::PipelineError, crm_core::pipelines::PipelineRecordType,
    crm_core::pipelines::PipelineService, crm_core::pipelines::PipelineServiceImpl,
    crm_core::pipelines::PipelineSharing, crm_core::service::CrmServiceImpl, crm_core::stages::*,
};
use {
    crm_outbound::companies_repo::CompaniesRepositoryImpl,
    crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
    crm_outbound::pipelines::PgPipelineRepo,
};
use {databases_core::models::DatabaseError, databases_core::models::Viewer};
use {
    databases_outbound::gateway_event_publisher::NoOpTableEventPublisher,
    databases_outbound::pg_cell_store::PgCellStore,
};
use {databases_outbound::wiring::PgDatabasesService, databases_outbound::wiring::build_service};
use {
    entity_access_core::models::*, entity_access_core::ports::EntityAccessService,
    entity_access_core::service::EntityAccessServiceImpl,
};

const OWNER: &str = "macro|workflow-owner@macro.com";
const MEMBER: &str = "macro|workflow-member@macro.com";
type Access = EntityAccessServiceImpl<PgAccessRepository>;
type DatabaseService = PgDatabasesService<NoOpTableEventPublisher, NoopMacroEventBroker, Access>;
type Pipelines = PipelineServiceImpl<
    PgPipelineRepo<PgCellStore<PropertiesPgRepo>>,
    DatabaseService,
    Access,
    Stages,
>;
type Crm = CrmServiceImpl<CompaniesRepositoryImpl, NoOpCompanyMetadataResolver>;
type Workflows = PipelineWorkflowServiceImpl<Pipelines, Crm, Access>;

/// The team's stage template: new pipelines copy it.
struct Stages;
impl DefaultStageStore for Stages {
    async fn default_stages(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Option<Vec<TeamStage>>, CrmError> {
        Ok(Some(vec![
            TeamStage {
                id: Uuid::nil(),
                label: "Prospect".into(),
            },
            TeamStage {
                id: Uuid::nil(),
                label: "Demo".into(),
            },
            TeamStage {
                id: Uuid::nil(),
                label: "Won".into(),
            },
        ]))
    }
}

fn viewer(id: &str) -> Viewer {
    Viewer {
        user_id: MacroUserIdStr::parse_from_str(id).unwrap().into_owned(),
        acting_bot: Some(bot_id::MACRO_AI_BOT_ID),
    }
}

struct Fixture {
    workflows: Workflows,
    pipelines: Arc<Pipelines>,
    crm: Arc<Crm>,
    access: Arc<Access>,
    acme: Uuid,
    globex: Uuid,
    sam: Uuid,
}

async fn fixture(pool: &PgPool) -> Fixture {
    for id in [OWNER, MEMBER] {
        let uid = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1,$2,$2,$2)",
            uid,
            id
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1,$1,$2)"#,
            id,
            uid
        )
        .execute(pool)
        .await
        .unwrap();
    }
    let team = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Sales', $2)",
        team,
        OWNER
    )
    .execute(pool)
    .await
    .unwrap();
    for id in [OWNER, MEMBER] {
        sqlx::query!(
            "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
            team,
            id
        )
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query!(
        "INSERT INTO team_crm_settings (team_id, crm_enabled) VALUES ($1, true)",
        team
    )
    .execute(pool)
    .await
    .unwrap();
    let company = async |name: &str, domain: &str| {
        let id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO crm_companies (id, team_id, custom_name, first_interaction, last_interaction)
             VALUES ($1, $2, $3, now(), now())",
            id,
            team,
            name
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query!(
            "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, $3)",
            id,
            team,
            domain
        )
        .execute(pool)
        .await
        .unwrap();
        id
    };
    let acme = company("Acme", "acme.com").await;
    let globex = company("Globex", "globex.com").await;
    let sam = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, company_id, email, name, first_interaction, last_interaction)
         VALUES ($1, $2, 'sam@acme.example.com', 'Sam Lee', now(), now())",
        sam,
        acme
    )
    .execute(pool)
    .await
    .unwrap();

    let access = Arc::new(Access::new(PgAccessRepository::new(pool.clone())));
    let databases = Arc::new(build_service(
        pool.clone(),
        access.clone(),
        NoOpTableEventPublisher,
        NoopMacroEventBroker,
    ));
    let pipelines = Arc::new(Pipelines::new(
        PgPipelineRepo::new(
            pool.clone(),
            PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
        ),
        databases,
        access.clone(),
        Stages,
    ));
    let crm = Arc::new(Crm::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    ));
    Fixture {
        workflows: Workflows::new(pipelines.clone(), crm.clone(), access.clone()),
        pipelines,
        crm,
        access,
        acme,
        globex,
        sam,
    }
}

fn one(value: &str) -> FieldInput {
    FieldInput::One(value.into())
}

fn set(field: &str, value: &str) -> (String, FieldInput) {
    (field.into(), one(value))
}

fn field<'a>(entry: &'a PipelineEntryView, name: &str) -> Option<&'a FieldValue> {
    entry
        .fields
        .iter()
        .find(|(field, _)| field == name)
        .map(|(_, value)| value)
}

fn labels(value: &str) -> Option<FieldValue> {
    Some(FieldValue::Labels(vec![value.into()]))
}

async fn sales(workflows: &Workflows, sharing: PipelineSharing) -> PipelineOverview {
    workflows
        .create(
            &viewer(OWNER),
            NewPipeline {
                name: "Sales".into(),
                record_type: Some(PipelineRecordType::Company),
                sharing,
                stages: Vec::new(),
                fields: Vec::new(),
            },
        )
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deals_are_added_found_moved_and_removed_by_name(pool: PgPool) {
    let Fixture {
        workflows,
        acme,
        globex,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let sales = sales(&workflows, PipelineSharing::Team).await;
    let id = sales.pipeline.pipeline.id;
    assert_eq!(
        sales
            .fields
            .iter()
            .map(|f| f.name.as_str())
            .collect::<Vec<_>>(),
        [
            "Company",
            "Stage",
            "Outcome",
            "Owner",
            "Revenue",
            "Revenue currency",
            "Last Interaction",
        ]
    );

    let added = workflows
        .add(
            &owner,
            id,
            vec![
                EntryAddition {
                    record: Some(RecordTarget::Id(acme)),
                    set: vec![
                        set("stage", "prospect"),
                        set("Owner", "me"),
                        set("Revenue", "$48,000"),
                    ],
                },
                EntryAddition {
                    record: Some(RecordTarget::Id(globex)),
                    set: Vec::new(),
                },
            ],
            false,
        )
        .await
        .unwrap();
    assert_eq!(added.added.len(), 2);
    let acme_entry = &added.added[0];
    assert_eq!(
        acme_entry.record.as_ref().unwrap().name.as_deref(),
        Some("Acme")
    );
    assert_eq!(
        acme_entry.record.as_ref().unwrap().detail.as_deref(),
        Some("acme.com")
    );
    assert_eq!(field(acme_entry, "Stage"), labels("Prospect").as_ref());
    assert_eq!(
        field(acme_entry, "Owner"),
        Some(&FieldValue::References(vec![OWNER.into()]))
    );
    assert_eq!(
        field(acme_entry, "Revenue"),
        Some(&FieldValue::Number(48_000.0))
    );

    // A record already in the pipeline is reported, not added twice.
    let again = workflows
        .add(
            &owner,
            id,
            vec![EntryAddition {
                record: Some(RecordTarget::Id(acme)),
                set: Vec::new(),
            }],
            false,
        )
        .await
        .unwrap();
    assert!(again.added.is_empty());
    assert_eq!(again.already_present[0].entry_id, acme_entry.entry_id);

    let query = |filters, search: Option<&str>| EntryQuery {
        filters,
        search: search.map(Into::into),
        limit: 50,
        ..Default::default()
    };
    let prospects = workflows
        .find(&owner, id, query(vec![set("Stage", "Prospect")], None))
        .await
        .unwrap();
    assert_eq!(prospects.matched, 1);
    assert!(prospects.complete);
    assert_eq!(prospects.entries[0].record.as_ref().unwrap().id, acme);
    let all = workflows
        .find(&owner, id, query(Vec::new(), None))
        .await
        .unwrap();
    assert_eq!(all.matched, 2);
    let stages = all.counts.iter().find(|c| c.field == "Stage").unwrap();
    assert_eq!(
        stages.counts,
        [
            (String::from("Prospect"), 1),
            (String::from("Demo"), 0),
            (String::from("Won"), 0)
        ]
    );
    assert_eq!(stages.empty, 1);
    assert_eq!(
        all.totals,
        [crm_core::pipeline_workflows::FieldTotal {
            field: "Revenue".into(),
            currency: Some("USD".into()),
            sum: 48_000.0
        }]
    );
    let found = workflows
        .find(&owner, id, query(Vec::new(), Some("GLOB")))
        .await
        .unwrap();
    assert_eq!(found.entries.len(), 1);
    assert_eq!(found.entries[0].record.as_ref().unwrap().id, globex);
    let mine = workflows
        .find(&owner, id, query(vec![set("Owner", "me")], None))
        .await
        .unwrap();
    assert_eq!(mine.matched, 1);
    assert!(matches!(
        workflows.find(&owner, id, query(vec![set("Stage", "Closed")], None)).await,
        Err(WorkflowError::Invalid(message)) if message.contains("Prospect, Demo, Won")
    ));

    // Move Acme by the record it tracks; the change reports before and after.
    let moved = workflows
        .update(
            &owner,
            id,
            vec![EntryUpdate {
                target: EntryTarget::Record(acme),
                set: vec![set("Stage", "Won")],
            }],
            None,
        )
        .await
        .unwrap();
    let change = &moved.updated[0].changes[0];
    assert_eq!(change.before, labels("Prospect"));
    assert_eq!(change.after, labels("Won"));
    assert_eq!(
        moved.updated[0].record.as_ref().unwrap().name.as_deref(),
        Some("Acme")
    );
    // Every write is the user's, made by the agent acting for them.
    let changes = sqlx::query!(
        "SELECT actor, acting_bot FROM database_changes WHERE database_id = $1",
        sales.pipeline.pipeline.database_id.into_uuid()
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(!changes.is_empty());
    for change in changes {
        assert_eq!(change.actor.as_deref(), Some(OWNER));
        assert_eq!(change.acting_bot, Some(bot_id::MACRO_AI_BOT_ID.to_string()));
    }
    // A write based on a stale read is refused.
    assert!(matches!(
        workflows
            .update(
                &owner,
                id,
                vec![EntryUpdate {
                    target: EntryTarget::Record(acme),
                    set: vec![set("Stage", "Demo")],
                }],
                Some(all.pipeline.version),
            )
            .await,
        Err(WorkflowError::Pipeline(PipelineError::Database(
            DatabaseError::VersionConflict
        )))
    ));
    assert!(matches!(
        workflows
            .update(
                &owner,
                id,
                vec![EntryUpdate {
                    target: EntryTarget::Record(acme),
                    set: vec![set("Company", "anything")],
                }],
                None,
            )
            .await,
        Err(WorkflowError::Invalid(_))
    ));

    // The record's entries across pipelines, by id or by name.
    let everywhere = workflows.record_entries(&owner, &[acme]).await.unwrap();
    assert_eq!(everywhere.len(), 1);
    assert_eq!(
        field(&everywhere[0].entries[0], "Stage"),
        labels("Won").as_ref()
    );
    let by_name = workflows.search_entries(&owner, "acme", 50).await.unwrap();
    assert_eq!(by_name.len(), 1);
    assert_eq!(by_name[0].entries[0].record.as_ref().unwrap().id, acme);
    assert!(
        workflows
            .search_entries(&owner, "nobody", 50)
            .await
            .unwrap()
            .is_empty()
    );

    let removed = workflows
        .remove(&owner, id, vec![EntryTarget::Record(globex)])
        .await
        .unwrap();
    assert_eq!(removed.removed[0].record.as_ref().unwrap().id, globex);
    let left = workflows
        .find(&owner, id, query(Vec::new(), None))
        .await
        .unwrap();
    assert_eq!(left.matched, 1);
    assert!(matches!(
        workflows
            .update(
                &owner,
                id,
                vec![EntryUpdate {
                    target: EntryTarget::Record(globex),
                    set: vec![set("Stage", "Won")],
                }],
                None,
            )
            .await,
        Err(WorkflowError::Invalid(message)) if message.contains("AddToPipeline")
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_old_id_reaches_the_entries_of_the_company_it_was_merged_into(pool: PgPool) {
    let Fixture {
        workflows, acme, ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let id = sales(&workflows, PipelineSharing::Team)
        .await
        .pipeline
        .pipeline
        .id;
    let merged = Uuid::now_v7();
    let merge = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_merges (
             id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result
         )
         SELECT $1, team_id, $2, 'company', $1, '', id, ARRAY[$3]::uuid[], '{}' FROM crm_companies WHERE id = $4",
        merge,
        OWNER,
        merged,
        acme,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_company_aliases (retired_id, company_id, merge_id) VALUES ($1, $2, $3)",
        merged,
        acme,
        merge,
    )
    .execute(&pool)
    .await
    .unwrap();

    let added = workflows
        .add(
            &owner,
            id,
            vec![EntryAddition {
                record: Some(RecordTarget::Id(merged)),
                set: vec![set("stage", "prospect")],
            }],
            false,
        )
        .await
        .unwrap();
    let entry = added.added[0].entry_id;
    let tracked = |entries: &[PipelineEntryView]| {
        entries
            .iter()
            .map(|entry| (entry.entry_id, entry.record.as_ref().unwrap().id))
            .collect::<Vec<_>>()
    };
    assert_eq!(tracked(&added.added), [(entry, acme)]);

    // The entry is the company's own, so adding it under either id again
    // finds it, and so does every lookup by the old one.
    for record in [merged, acme] {
        let again = workflows
            .add(
                &owner,
                id,
                vec![EntryAddition {
                    record: Some(RecordTarget::Id(record)),
                    set: Vec::new(),
                }],
                false,
            )
            .await
            .unwrap();
        assert!(again.added.is_empty());
    }
    let found = workflows
        .find(
            &owner,
            id,
            EntryQuery {
                records: vec![merged],
                limit: 10,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(tracked(&found.entries), [(entry, acme)]);
    let everywhere = workflows.record_entries(&owner, &[merged]).await.unwrap();
    assert_eq!(tracked(&everywhere[0].entries), [(entry, acme)]);

    workflows
        .update(
            &owner,
            id,
            vec![EntryUpdate {
                target: EntryTarget::Record(merged),
                set: vec![set("stage", "demo")],
            }],
            None,
        )
        .await
        .unwrap();
    // Naming the company by both ids removes its one entry once.
    workflows
        .remove(
            &owner,
            id,
            vec![EntryTarget::Record(merged), EntryTarget::Record(acme)],
        )
        .await
        .unwrap();
    assert!(
        workflows
            .record_entries(&owner, &[acme])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_old_id_reaches_the_entries_of_the_contact_it_was_merged_into(pool: PgPool) {
    let Fixture { workflows, sam, .. } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let id = workflows
        .create(
            &owner,
            NewPipeline {
                name: "Partners".into(),
                record_type: Some(PipelineRecordType::Contact),
                sharing: PipelineSharing::Team,
                stages: Vec::new(),
                fields: Vec::new(),
            },
        )
        .await
        .unwrap()
        .pipeline
        .pipeline
        .id;
    let merged = Uuid::now_v7();
    let merge = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_merges (
             id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result
         )
         SELECT $1, team_id, $2, 'contact', $1, '', id, ARRAY[$3]::uuid[], '{}' FROM crm_contacts WHERE id = $4",
        merge,
        OWNER,
        merged,
        sam,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_contact_aliases (retired_id, contact_id, merge_id) VALUES ($1, $2, $3)",
        merged,
        sam,
        merge,
    )
    .execute(&pool)
    .await
    .unwrap();

    let added = workflows
        .add(
            &owner,
            id,
            vec![EntryAddition {
                record: Some(RecordTarget::Id(merged)),
                set: Vec::new(),
            }],
            false,
        )
        .await
        .unwrap();
    let entry = added.added[0].entry_id;
    let tracked = |entries: &[PipelineEntryView]| {
        entries
            .iter()
            .map(|entry| (entry.entry_id, entry.record.as_ref().unwrap().id))
            .collect::<Vec<_>>()
    };
    assert_eq!(tracked(&added.added), [(entry, sam)]);

    // The entry is the contact's own, so adding it under either id again
    // finds it, and so does every lookup by the old one.
    for record in [merged, sam] {
        let again = workflows
            .add(
                &owner,
                id,
                vec![EntryAddition {
                    record: Some(RecordTarget::Id(record)),
                    set: Vec::new(),
                }],
                false,
            )
            .await
            .unwrap();
        assert!(again.added.is_empty());
    }
    let found = workflows
        .find(
            &owner,
            id,
            EntryQuery {
                records: vec![merged],
                limit: 10,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(tracked(&found.entries), [(entry, sam)]);
    let everywhere = workflows.record_entries(&owner, &[merged]).await.unwrap();
    assert_eq!(tracked(&everywhere[0].entries), [(entry, sam)]);

    // Naming the contact by both ids removes its one entry once.
    workflows
        .remove(
            &owner,
            id,
            vec![EntryTarget::Record(merged), EntryTarget::Record(sam)],
        )
        .await
        .unwrap();
    assert!(
        workflows
            .record_entries(&owner, &[sam])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn contacts_are_added_by_email_and_a_record_with_two_deals_needs_an_entry_id(pool: PgPool) {
    let Fixture {
        workflows,
        acme,
        sam,
        ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let people = workflows
        .create(
            &owner,
            NewPipeline {
                name: "Partners".into(),
                record_type: Some(PipelineRecordType::Contact),
                sharing: PipelineSharing::Private,
                stages: Vec::new(),
                fields: Vec::new(),
            },
        )
        .await
        .unwrap();
    let added = workflows
        .add(
            &owner,
            people.pipeline.pipeline.id,
            vec![EntryAddition {
                record: Some(RecordTarget::Email("SAM@acme.example.com".into())),
                set: Vec::new(),
            }],
            false,
        )
        .await
        .unwrap();
    assert_eq!(added.added[0].record.as_ref().unwrap().id, sam);
    assert_eq!(
        added.added[0].record.as_ref().unwrap().name.as_deref(),
        Some("Sam Lee")
    );

    // In a company pipeline, a contact's email adds its company.
    let sales = sales(&workflows, PipelineSharing::Private).await;
    let id = sales.pipeline.pipeline.id;
    let email = || EntryAddition {
        record: Some(RecordTarget::Email("sam@acme.example.com".into())),
        set: Vec::new(),
    };
    let added = workflows
        .add(&owner, id, vec![email()], false)
        .await
        .unwrap();
    assert_eq!(added.added[0].record.as_ref().unwrap().id, acme);
    let second = workflows
        .add(&owner, id, vec![email()], true)
        .await
        .unwrap();
    assert_eq!(second.added.len(), 1);
    assert!(matches!(
        workflows
            .update(
                &owner,
                id,
                vec![EntryUpdate {
                    target: EntryTarget::Record(acme),
                    set: vec![set("Stage", "Demo")],
                }],
                None,
            )
            .await,
        Err(WorkflowError::Invalid(message)) if message.contains("entryId")
    ));
    workflows
        .update(
            &owner,
            id,
            vec![EntryUpdate {
                target: EntryTarget::Entry(second.added[0].entry_id),
                set: vec![set("Stage", "Demo")],
            }],
            None,
        )
        .await
        .unwrap();
    assert!(matches!(
        workflows
            .add(
                &owner,
                id,
                vec![EntryAddition {
                    record: Some(RecordTarget::Id(Uuid::now_v7())),
                    set: Vec::new(),
                }],
                false,
            )
            .await,
        Err(WorkflowError::Invalid(message)) if message.contains("ListCompanies")
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pipelines_are_created_with_stages_and_edited_by_name(pool: PgPool) {
    let Fixture { workflows, .. } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let hiring = workflows
        .create(
            &owner,
            NewPipeline {
                name: "Hiring".into(),
                record_type: Some(PipelineRecordType::Contact),
                sharing: PipelineSharing::Team,
                stages: vec!["Sourced".into(), "Interview".into(), "Hired".into()],
                fields: vec![
                    NewField {
                        name: "Notes".into(),
                        kind: NewFieldKind::Text,
                        options: Vec::new(),
                    },
                    NewField {
                        name: "Priority".into(),
                        kind: NewFieldKind::Select,
                        options: vec!["High".into(), "Low".into()],
                    },
                ],
            },
        )
        .await
        .unwrap();
    let id = hiring.pipeline.pipeline.id;
    let options = |overview: &PipelineOverview, name: &str| -> Vec<String> {
        overview
            .field(name)
            .unwrap()
            .options
            .iter()
            .map(|(_, label)| label.clone())
            .collect()
    };
    assert_eq!(options(&hiring, "Stage"), ["Sourced", "Interview", "Hired"]);
    assert_eq!(options(&hiring, "Priority"), ["High", "Low"]);

    let edited = workflows
        .edit(
            &owner,
            id,
            PipelineEdit {
                name: Some("Hiring 2026".into()),
                rename_fields: vec![("notes".into(), "Summary".into())],
                add_options: vec![("Stage".into(), vec!["Offer".into()])],
                rename_options: vec![("Stage".into(), "hired".into(), "Joined".into())],
                remove_options: vec![("Stage".into(), "Interview".into())],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(edited.pipeline.pipeline.name, "Hiring 2026");
    assert_eq!(options(&edited, "Stage"), ["Sourced", "Joined", "Offer"]);
    assert!(edited.field("Summary").is_ok());
    assert!(matches!(
        workflows
            .edit(
                &owner,
                id,
                PipelineEdit {
                    remove_fields: vec!["Contact".into()],
                    ..Default::default()
                },
            )
            .await,
        Err(WorkflowError::Invalid(_))
    ));

    // A team member may edit a shared pipeline, but only its owner shares it.
    let member = viewer(MEMBER);
    assert_eq!(workflows.pipelines(&member).await.unwrap().len(), 1);
    assert!(matches!(
        workflows
            .edit(
                &member,
                id,
                PipelineEdit {
                    name: Some("Renamed by a member".into()),
                    add_options: vec![("Stage".into(), vec!["Rejected".into()])],
                    sharing: Some(PipelineSharing::Private),
                    ..Default::default()
                },
            )
            .await,
        Err(WorkflowError::Invalid(message)) if message.contains("owner")
    ));
    // The refusal comes before any write: nothing of that edit landed.
    let unchanged = &workflows.pipelines(&member).await.unwrap()[0];
    assert_eq!(unchanged.pipeline.pipeline.name, "Hiring 2026");
    assert_eq!(options(unchanged, "Stage"), ["Sourced", "Joined", "Offer"]);
    workflows
        .edit(
            &owner,
            id,
            PipelineEdit {
                sharing: Some(PipelineSharing::Private),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(workflows.pipelines(&member).await.unwrap().is_empty());
    assert!(
        workflows
            .find(&member, id, EntryQuery::default())
            .await
            .is_err()
    );
}

#[path = "pipeline_workflows/commercial.rs"]
mod commercial;

#[path = "pipeline_workflows/requirements.rs"]
mod requirements;

#[path = "pipeline_workflows/csv_private_domains.rs"]
mod csv_private_domains;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_generic_pipeline_takes_entries_by_their_fields(pool: PgPool) {
    let Fixture { workflows, .. } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let launch = workflows
        .create(
            &owner,
            NewPipeline {
                name: "Launch".into(),
                record_type: None,
                sharing: PipelineSharing::Private,
                stages: vec!["Planned".into(), "Done".into()],
                fields: Vec::new(),
            },
        )
        .await
        .unwrap();
    let id = launch.pipeline.pipeline.id;
    let names: Vec<&str> = launch.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Name", "Stage"]);
    assert_eq!(launch.field("Name").unwrap().kind, FieldKind::Text);
    assert!(!launch.field("Name").unwrap().required);

    let site = |name: &str| EntryAddition {
        record: None,
        set: vec![
            ("Name".into(), FieldInput::One(name.into())),
            ("Stage".into(), FieldInput::One("Planned".into())),
        ],
    };
    let added = workflows
        .add(
            &owner,
            id,
            vec![site("Site"), site("Site"), site("Docs")],
            false,
        )
        .await
        .unwrap();
    assert_eq!(added.added.len(), 3, "rows name no record, so none repeats");
    assert_eq!(added.added[0].record, None);
    assert_eq!(
        added.added[0].fields[0],
        ("Name".to_owned(), FieldValue::Text("Site".into()))
    );

    assert!(matches!(
        workflows
            .add(
                &owner,
                id,
                vec![EntryAddition {
                    record: Some(RecordTarget::Id(Uuid::now_v7())),
                    set: site("Site").set,
                }],
                false,
            )
            .await,
        Err(WorkflowError::Invalid(_))
    ));
    let blank = workflows
        .add(
            &owner,
            id,
            vec![EntryAddition {
                record: None,
                set: Vec::new(),
            }],
            false,
        )
        .await
        .unwrap();
    assert_eq!(
        blank.added.len(),
        1,
        "a row may start empty, as in the editor"
    );

    let found = workflows
        .find(
            &owner,
            id,
            EntryQuery {
                search: Some("doc".into()),
                limit: 10,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(found.matched, 1);
    let docs = found.entries[0].entry_id;

    let updated = workflows
        .update(
            &owner,
            id,
            vec![EntryUpdate {
                target: EntryTarget::Entry(docs),
                set: vec![("Stage".into(), FieldInput::One("Done".into()))],
            }],
            None,
        )
        .await
        .unwrap();
    assert_eq!(updated.updated[0].record, None);

    let removed = workflows
        .remove(&owner, id, vec![EntryTarget::Entry(docs)])
        .await
        .unwrap();
    assert_eq!(removed.removed.len(), 1);

    let listed = workflows.pipelines(&owner).await.unwrap();
    assert!(listed.iter().any(|o| o.pipeline.pipeline.id == id));
    let edited = workflows
        .edit(
            &owner,
            id,
            PipelineEdit {
                remove_fields: vec!["Name".into()],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(edited.field("Name").is_err());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_tracked_pipeline_still_requires_a_record(pool: PgPool) {
    let Fixture { workflows, .. } = fixture(&pool).await;
    let deals = sales(&workflows, PipelineSharing::Private).await;
    assert!(matches!(
        workflows
            .add(
                &viewer(OWNER),
                deals.pipeline.pipeline.id,
                vec![EntryAddition {
                    record: None,
                    set: vec![("Stage".into(), FieldInput::One("Lead".into()))],
                }],
                false,
            )
            .await,
        Err(WorkflowError::Invalid(_))
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn updating_writable_fields_succeeds_when_activity_lookup_fails(pool: PgPool) {
    let Fixture {
        workflows, acme, ..
    } = fixture(&pool).await;
    let owner = viewer(OWNER);
    let deals = sales(&workflows, PipelineSharing::Private).await;
    let id = deals.pipeline.pipeline.id;
    let added = workflows
        .add(
            &owner,
            id,
            vec![EntryAddition {
                record: Some(RecordTarget::Id(acme)),
                set: vec![("Stage".into(), FieldInput::One("Prospect".into()))],
            }],
            false,
        )
        .await
        .unwrap();
    let entry = added.added[0].entry_id;
    // Inject an activity lookup failure; updating a writable field must not depend on it.
    sqlx::raw_sql(
        "ALTER TABLE crm_companies RENAME COLUMN last_interaction TO unavailable_activity",
    )
    .execute(&pool)
    .await
    .unwrap();
    let updated = workflows
        .update(
            &owner,
            id,
            vec![EntryUpdate {
                target: EntryTarget::Entry(entry),
                set: vec![("Stage".into(), FieldInput::One("Demo".into()))],
            }],
            None,
        )
        .await
        .expect("writable-field update must not fail when activity lookup is unavailable");
    assert_eq!(updated.updated.len(), 1);
    assert_eq!(updated.updated[0].changes[0].before, labels("Prospect"));
    assert_eq!(updated.updated[0].changes[0].after, labels("Demo"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn finding_entries_sorted_by_record_field_orders_by_resolved_name_and_hides_unreadable(
    pool: PgPool,
) {
    let Fixture { workflows, .. } = fixture(&pool).await;
    let team: Uuid = sqlx::query_scalar!("SELECT id FROM team LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE team_user SET team_role = 'owner' WHERE team_id = $1 AND user_id = $2",
        team,
        OWNER
    )
    .execute(&pool)
    .await
    .unwrap();

    let make_company = async |name: Option<&str>, domain: Option<&str>, hidden: bool| {
        let id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO crm_companies (id, team_id, custom_name, hidden, first_interaction, last_interaction)
             VALUES ($1, $2, $3, $4, now(), now())",
            id,
            team,
            name,
            hidden
        )
        .execute(&pool)
        .await
        .unwrap();
        if let Some(d) = domain {
            sqlx::query!(
                "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, $3)",
                id,
                team,
                d
            )
            .execute(&pool)
            .await
            .unwrap();
        }
        id
    };

    let c_zebra = make_company(Some("The Zebra"), None, false).await;
    let c_hidden = make_company(Some("000 Archived Secret"), Some("arch.example.com"), true).await;
    let c_eclair_acc = make_company(Some("Éclair"), None, false).await;
    let c_domain = make_company(None, Some("beta.example.com"), false).await;
    let c_ezra = make_company(Some("ezra"), None, false).await;
    let c_apple = make_company(Some("apple"), None, false).await;
    let c_eclair = make_company(Some("eclair"), None, false).await;

    let deals = sales(&workflows, PipelineSharing::Team).await;
    let deal_id = deals.pipeline.pipeline.id;
    workflows
        .add(
            &viewer(OWNER),
            deal_id,
            [
                c_zebra,
                c_hidden,
                c_eclair_acc,
                c_domain,
                c_ezra,
                c_apple,
                c_eclair,
            ]
            .into_iter()
            .map(|id| EntryAddition {
                record: Some(RecordTarget::Id(id)),
                set: vec![],
            })
            .collect(),
            false,
        )
        .await
        .unwrap();

    let asc = workflows
        .find(
            &viewer(MEMBER),
            deal_id,
            EntryQuery {
                sort: Some(("Company".into(), false)),
                limit: 50,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        asc.entries
            .iter()
            .map(|e| e.record.as_ref().and_then(|r| r.name.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            Some("apple"),
            Some("beta.example.com"),
            Some("eclair"),
            Some("Éclair"),
            Some("ezra"),
            Some("The Zebra"),
            None, // hidden company sorts last and its name never leaks
        ]
    );

    let desc = workflows
        .find(
            &viewer(MEMBER),
            deal_id,
            EntryQuery {
                sort: Some(("Company".into(), true)),
                limit: 50,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        desc.entries
            .iter()
            .map(|e| e.record.as_ref().and_then(|r| r.name.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            Some("The Zebra"),
            Some("ezra"),
            Some("Éclair"),
            Some("eclair"),
            Some("beta.example.com"),
            Some("apple"),
            None, // hidden company still sorts last
        ]
    );

    // Also test a Contact pipeline (`sort: ("Contact", false)`):
    let hiring = workflows
        .create(
            &viewer(OWNER),
            NewPipeline {
                name: "Hiring".into(),
                record_type: Some(PipelineRecordType::Contact),
                sharing: PipelineSharing::Team,
                stages: vec!["Screen".into()],
                fields: vec![],
            },
        )
        .await
        .unwrap();
    let make_contact = async |name: Option<&str>, email: &str, hidden: bool| {
        let id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO crm_contacts (id, team_id, name, email, hidden, first_interaction, last_interaction)
             VALUES ($1, $2, $3, $4, $5, now(), now())",
            id,
            team,
            name,
            email,
            hidden
        )
        .execute(&pool)
        .await
        .unwrap();
        id
    };
    let p_zoe = make_contact(Some("Zoe"), "zoe@example.com", false).await;
    let p_hidden = make_contact(Some("000 Hidden"), "hidden@example.com", true).await;
    let p_email = make_contact(None, "cara@example.com", false).await;
    let p_ada = make_contact(Some("Ada"), "ada@example.com", false).await;
    workflows
        .add(
            &viewer(OWNER),
            hiring.pipeline.pipeline.id,
            [p_zoe, p_hidden, p_email, p_ada]
                .into_iter()
                .map(|id| EntryAddition {
                    record: Some(RecordTarget::Id(id)),
                    set: vec![],
                })
                .collect(),
            false,
        )
        .await
        .unwrap();

    let people_asc = workflows
        .find(
            &viewer(MEMBER),
            hiring.pipeline.pipeline.id,
            EntryQuery {
                sort: Some(("Contact".into(), false)),
                limit: 50,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        people_asc
            .entries
            .iter()
            .map(|e| e.record.as_ref().and_then(|r| r.name.as_deref()))
            .collect::<Vec<_>>(),
        vec![Some("Ada"), Some("cara@example.com"), Some("Zoe"), None]
    );
}

#[path = "pipeline_workflows/http.rs"]
mod http;

#[path = "pipeline_workflows/sort_race.rs"]
mod sort_race;

#[path = "pipeline_workflows/member_access.rs"]
mod member_access;

#[path = "pipeline_workflows/imports.rs"]
mod imports;

#[path = "pipeline_workflows/record_imports.rs"]
mod record_imports;

#[path = "pipeline_workflows/record_resolves.rs"]
mod record_resolves;

#[path = "pipeline_workflows/record_import_team.rs"]
mod record_import_team;

#[path = "pipeline_workflows/import_membership.rs"]
mod import_membership;
