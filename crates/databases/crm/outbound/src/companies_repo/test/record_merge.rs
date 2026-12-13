//! Company merges through the Postgres repository and the real owners of the
//! rows a merge moves: properties, pipelines, discussions, favorites, lists,
//! activity and teammates' sharing rules.

use std::collections::HashSet;
use std::sync::Arc;

use databases_core::models::Viewer;
use entity_access_outbound::PgAccessRepository;
use entity_kind::EntityType;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker_core::NoopMacroEventBroker;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use model_notifications::{CrmDiscussionMetadata, CrmDiscussionReason};
use notification_outbound::repository::NotificationDbOps;
use properties_outbound::properties_pg_repo::PropertiesPgRepo;
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;
use {
    databases_outbound::gateway_event_publisher::NoOpTableEventPublisher,
    databases_outbound::pg_cell_store::PgCellStore,
};
use {databases_outbound::wiring::PgDatabasesService, databases_outbound::wiring::build_service};
use {
    entity_access_core::models::MemberTeamRole,
    entity_access_core::service::EntityAccessServiceImpl,
};
use {
    notification_core::models::SendNotificationRequestBuilder,
    notification_core::models::TaggedContent,
};

use super::helpers::*;
use crate::{
    companies_repo::{CompaniesRepositoryImpl, ContactWriteGate},
    no_op_resolver::NoOpCompanyMetadataResolver,
    pipelines::PgPipelineRepo,
    record_merge::PgRecordMergeRepository,
};
use crm_core::auth::CrmTeamReceipt;
use crm_core::email_rules::{EmailInclusionRule, EmailRuleSet};
use crm_core::model::CrmError;
use crm_core::model::TeamStage;
use crm_core::pipeline_workflows::*;
use crm_core::pipelines::{PipelineRecordType, PipelineServiceImpl, PipelineSharing};
use crm_core::record_merge::{
    DroppedLinkedin, DroppedRole, LinkedinConflict, MAX_PEOPLE_MERGES, MergeBlock, MergeCommand,
    MergeError, MergePreview, MergeRecordType, MergeScope, MergeTargets, OtherCompanyPerson,
    PeopleGroupBlock, PeopleMergeChoice, RoleConflict, SharingRulesChoice,
    service::{RecordMergeRepository, SharingOwner},
};
use crm_core::service::{CrmService, CrmServiceImpl};
use crm_core::stages::DefaultStageStore;

const OWNER: &str = "macro|merge-owner@example.com";
const SHARER: &str = "macro|merge-sharer@example.com";

type Access = EntityAccessServiceImpl<PgAccessRepository>;
type Databases = PgDatabasesService<NoOpTableEventPublisher, NoopMacroEventBroker, Access>;
type Pipelines =
    PipelineServiceImpl<PgPipelineRepo<PgCellStore<PropertiesPgRepo>>, Databases, Access, Stages>;
type Workflows = PipelineWorkflowServiceImpl<
    Pipelines,
    CrmServiceImpl<CompaniesRepositoryImpl, NoOpCompanyMetadataResolver>,
    Access,
>;

struct Stages;

impl DefaultStageStore for Stages {
    async fn default_stages(
        &self,
        _: &CrmTeamReceipt<MemberTeamRole>,
    ) -> Result<Option<Vec<TeamStage>>, CrmError> {
        Ok(Some(vec![TeamStage {
            id: Uuid::nil(),
            label: "Lead".into(),
        }]))
    }
}

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

struct World {
    pool: PgPool,
    team: Uuid,
    merges: PgRecordMergeRepository<Databases>,
    workflows: Workflows,
}

impl World {
    async fn new(pool: PgPool) -> Self {
        let team = Uuid::now_v7();
        seed_team(&pool, team, OWNER).await.unwrap();
        enable_crm_for_team(&pool, team).await.unwrap();
        sqlx::query("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'admin')")
            .bind(team)
            .bind(OWNER)
            .execute(&pool)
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
            databases.clone(),
            access.clone(),
            Stages,
        ));
        let crm = Arc::new(CrmServiceImpl::new(
            CompaniesRepositoryImpl::new(pool.clone()),
            NoOpCompanyMetadataResolver,
        ));
        Self {
            merges: PgRecordMergeRepository::new(pool.clone(), databases),
            workflows: Workflows::new(pipelines, crm, access),
            pool,
            team,
        }
    }

    fn scope(&self) -> MergeScope {
        MergeScope {
            team_id: self.team,
            actor: user(OWNER),
        }
    }

    async fn company(&self, name: &str, email_sync: bool, domains: &[&str]) -> Uuid {
        let id = insert_company(&self.pool, self.team, email_sync, domains)
            .await
            .unwrap();
        sqlx::query("UPDATE crm_companies SET custom_name = $2 WHERE id = $1")
            .bind(id)
            .bind(name)
            .execute(&self.pool)
            .await
            .unwrap();
        id
    }

    async fn person(&self, company: Uuid, email: &str, archived: bool) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO crm_contacts (id, team_id, company_id, email, hidden, first_interaction, last_interaction)
             VALUES ($1, $2, $3, $4, $5, now(), now())",
        )
        .bind(id)
        .bind(self.team)
        .bind(company)
        .bind(email)
        .bind(archived)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn definition(&self, name: &str, personal: bool) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO property_definitions (id, display_name, data_type, is_multi_select, team_id, user_id)
             VALUES ($1, $2, 'STRING', false, $3, $4)",
        )
        .bind(id)
        .bind(name)
        .bind((!personal).then_some(self.team))
        .bind(personal.then_some(OWNER))
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn value(
        &self,
        entity_id: &str,
        entity_type: &str,
        definition: Uuid,
        values: Value,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
             VALUES ($1, $2, $3::property_entity_type, $4, $5)",
        )
        .bind(id)
        .bind(entity_id)
        .bind(entity_type)
        .bind(definition)
        .bind(values)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    /// A teammate who shares only the mail their rules select.
    async fn sharer(&self, rules: &EmailRuleSet) {
        let macro_user = Uuid::now_v7();
        sqlx::query("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)")
            .bind(macro_user)
            .bind(SHARER)
            .execute(&self.pool)
            .await
            .unwrap();
        sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#)
            .bind(SHARER)
            .bind(macro_user)
            .execute(&self.pool)
            .await
            .unwrap();
        let link = insert_email_link(&self.pool, SHARER, "merge-sharer@example.com")
            .await
            .unwrap();
        consent_to_mailbox(&self.pool, self.team, link)
            .await
            .unwrap();
        let mut tx = self.pool.begin().await.unwrap();
        let revision = CompaniesRepositoryImpl::insert_rule_revision(
            &mut tx,
            self.team,
            SHARER,
            crm_core::email_privacy::EmailConsentOwnerKind::Member,
            link,
            rules,
        )
        .await
        .unwrap();
        sqlx::query(
            "UPDATE crm_email_consent SET enabled = FALSE WHERE team_id = $1 AND user_id = $2",
        )
        .bind(self.team)
        .bind(SHARER)
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE crm_email_consent SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = $3
             WHERE team_id = $1 AND user_id = $2",
        )
        .bind(self.team)
        .bind(SHARER)
        .bind(revision)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }

    async fn active_rules(&self) -> (i64, EmailRuleSet) {
        let (revision, definition): (i64, Value) = sqlx::query_as(
            "SELECT r.revision, r.definition FROM crm_email_consent c
             JOIN crm_email_rule_revisions r ON r.team_id = c.team_id AND r.user_id = c.user_id AND r.revision = c.active_rule_revision
             WHERE c.team_id = $1 AND c.user_id = $2",
        )
        .bind(self.team)
        .bind(SHARER)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        (revision, serde_json::from_value(definition).unwrap())
    }

    async fn merge(
        &self,
        targets: &MergeTargets,
        sharing_rules: SharingRulesChoice,
    ) -> Result<crm_core::record_merge::MergeOutcome, MergeError> {
        let preview = self.merges.preview(&self.scope(), targets, &[]).await?;
        self.merges
            .commit(
                &self.scope(),
                &MergeCommand {
                    targets: targets.clone(),
                    revision: preview.revision,
                    request_key: Uuid::now_v7(),
                    sharing_rules,
                    people: Vec::new(),
                },
            )
            .await
            .map(|committed| committed.outcome)
    }

    async fn scalar<T>(&self, sql: &str, id: Uuid) -> T
    where
        T: for<'r> sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send + Unpin,
    {
        sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

fn targets(survivor: Uuid, sources: &[Uuid]) -> MergeTargets {
    MergeTargets::new(MergeRecordType::Company, survivor, sources.iter().copied()).unwrap()
}

fn text(value: &str) -> Value {
    json!({"type": "String", "value": value})
}

fn refs(ids: &[Uuid]) -> Value {
    json!({
        "type": "EntityReference",
        "value": ids.iter().map(|id| json!({"entity_type": "COMPANY", "entity_id": id.to_string()})).collect::<Vec<_>>(),
    })
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_merge_moves_everything_that_names_the_merged_companies_to_the_one_that_stays(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let stays = world
        .company(
            "Wrenmoor University",
            true,
            &["wrenmoor-university.example.com"],
        )
        .await;
    let merged = world
        .company("Wrenmoor Univ.", true, &["wrenmoor.example.com"])
        .await;
    let alumni = world
        .company("Wrenmoor Alumni", false, &["wrenmoor-alumni.example.com"])
        .await;
    let staying_person = world
        .person(stays, "dean@wrenmoor-university.example.com", false)
        .await;
    let moving_person = world
        .person(merged, "pat@wrenmoor.example.com", false)
        .await;
    let archived_person = world
        .person(alumni, "old@wrenmoor-alumni.example.com", true)
        .await;

    let tier = world.definition("Tier", false).await;
    let notes = world.definition("My notes", true).await;
    world
        .value(&stays.to_string(), "COMPANY", tier, text("Gold"))
        .await;
    world
        .value(&merged.to_string(), "COMPANY", tier, text("Silver"))
        .await;
    world
        .value(&stays.to_string(), "COMPANY", notes, text("keep"))
        .await;
    world
        .value(&merged.to_string(), "COMPANY", notes, text("private"))
        .await;
    let revenue = world
        .value(
            &alumni.to_string(),
            "COMPANY",
            "00000001-0000-0000-0000-000000000012".parse().unwrap(),
            json!({"type": "Number", "value": 5}),
        )
        .await;
    let task_link = world
        .value(
            "task-1",
            "DOCUMENT",
            "00000001-0000-0000-0000-00000000000c".parse().unwrap(),
            refs(&[merged, stays]),
        )
        .await;

    let owner = Viewer {
        user_id: user(OWNER),
        acting_bot: None,
    };
    let pipeline = world
        .workflows
        .create(
            &owner,
            NewPipeline {
                name: "Deals".into(),
                record_type: Some(PipelineRecordType::Company),
                sharing: PipelineSharing::Team,
                stages: Vec::new(),
                fields: Vec::new(),
            },
        )
        .await
        .unwrap()
        .pipeline
        .pipeline;
    for company in [stays, merged] {
        world
            .workflows
            .add(
                &owner,
                pipeline.id,
                vec![EntryAddition {
                    record: Some(RecordTarget::Id(company)),
                    set: Vec::new(),
                }],
                false,
            )
            .await
            .unwrap();
    }
    let version_before: i64 = world
        .scalar(
            "SELECT version FROM database_tables WHERE id = $1",
            pipeline.table_id.into_uuid(),
        )
        .await;

    let root = Uuid::now_v7();
    for (id, thread) in [(root, None), (Uuid::now_v7(), Some(root))] {
        sqlx::query(
            "INSERT INTO comms_messages (id, parent_entity_type, parent_entity_id, thread_id, sender_id, content)
             VALUES ($1, 'crm_company', $2, $3, $4, 'note')",
        )
        .bind(id)
        .bind(merged.to_string())
        .bind(thread)
        .bind(OWNER)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO favorite (user_id, entity_type, entity_id) VALUES ($1, 'crm_company', $2)",
    )
    .bind(OWNER)
    .bind(merged.to_string())
    .execute(&pool)
    .await
    .unwrap();
    let list = Uuid::now_v7();
    sqlx::query("INSERT INTO saved_view (id, user_id, name, config, updated_at) VALUES ($1, $2, 'Prospects', $3, now())")
        .bind(list)
        .bind(OWNER)
        .bind(json!({"kind": "crm-list", "teamId": world.team, "companyIds": [alumni.to_string(), stays.to_string()]}))
        .execute(&pool)
        .await
        .unwrap();
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![
                EmailInclusionRule::Company { company_id: merged },
                EmailInclusionRule::Domain {
                    domain: "partner.example.net".into(),
                },
            ],
        })
        .await;
    let (revision_before, _) = world.active_rules().await;

    let merge = targets(stays, &[merged, alumni]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert_eq!(preview.survivor.name, "Wrenmoor University");
    assert_eq!(
        preview.identifiers[0], "wrenmoor-university.example.com",
        "the survivor's primary domain stays first"
    );
    let mut identifiers = preview.identifiers.clone();
    identifiers.sort();
    assert_eq!(
        identifiers,
        [
            "wrenmoor-alumni.example.com",
            "wrenmoor-university.example.com",
            "wrenmoor.example.com"
        ]
        .map(String::from)
    );
    assert_eq!(preview.moves.contacts, 2);
    assert_eq!(preview.moves.pipeline_entries, 1);
    assert_eq!(preview.moves.references, 1);
    assert_eq!(preview.moves.discussion_messages, 2);
    assert_eq!(
        preview.shared_pipelines.len(),
        1,
        "two deals in one pipeline stay two"
    );
    assert_eq!(preview.shared_pipelines[0].entries_after, 2);
    assert_eq!(
        preview.conflicts.len(),
        1,
        "only the team-visible difference is shown"
    );
    assert_eq!(preview.conflicts[0].property_id, tier);
    assert_eq!(
        preview.email_sync.kept_out,
        vec!["wrenmoor-alumni.example.com".to_string()]
    );
    let sharing = preview.sharing_rules.clone().unwrap();
    assert_eq!((sharing.teammates, sharing.keep_fits), (1, true));
    assert!(preview.blocked.is_none());

    let outcome = world
        .merges
        .commit(
            &world.scope(),
            &MergeCommand {
                targets: merge.clone(),
                revision: preview.revision.clone(),
                request_key: Uuid::now_v7(),
                sharing_rules: SharingRulesChoice::Keep,
                people: Vec::new(),
            },
        )
        .await
        .unwrap();
    assert!(!outcome.replayed);
    let merge_id = outcome.outcome.merge_id;

    // CRM's own rows.
    let primary: String = world
        .scalar(
            "SELECT domain FROM crm_domains WHERE company_id = $1 ORDER BY created_at, id LIMIT 1",
            stays,
        )
        .await;
    assert_eq!(primary, "wrenmoor-university.example.com");
    let domains: i64 = world
        .scalar(
            "SELECT count(*) FROM crm_domains WHERE company_id = $1",
            stays,
        )
        .await;
    assert_eq!(domains, 3);
    for person in [staying_person, moving_person, archived_person] {
        let company: Uuid = world
            .scalar("SELECT company_id FROM crm_contacts WHERE id = $1", person)
            .await;
        assert_eq!(company, stays);
    }
    let archived: bool = world
        .scalar(
            "SELECT hidden FROM crm_contacts WHERE id = $1",
            archived_person,
        )
        .await;
    assert!(archived, "people keep their own archive state");
    let blocked: i64 = world.scalar("SELECT count(*) FROM crm_blocked_domains WHERE team_id = $1 AND domain = 'wrenmoor-alumni.example.com'", world.team).await;
    assert_eq!(blocked, 1, "mail that was kept out stays out");
    let left: i64 = world
        .scalar(
            "SELECT count(*) FROM crm_companies WHERE id = ANY(ARRAY[$1])",
            merged,
        )
        .await;
    assert_eq!(left, 0);
    for old in [merged, alumni] {
        let current: Uuid = world
            .scalar(
                "SELECT company_id FROM crm_company_aliases WHERE retired_id = $1",
                old,
            )
            .await;
        assert_eq!(current, stays);
    }

    // Properties: the survivor's values win, a value it lacked moves with
    // its row, references name it once.
    let tier_now: Value = sqlx::query_scalar(
        "SELECT values FROM entity_properties WHERE entity_id = $1 AND property_definition_id = $2",
    )
    .bind(stays.to_string())
    .bind(tier)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(tier_now, text("Gold"));
    let revenue_owner: String = world
        .scalar(
            "SELECT entity_id FROM entity_properties WHERE id = $1",
            revenue,
        )
        .await;
    assert_eq!(revenue_owner, stays.to_string());
    let source_values: i64 =
        sqlx::query_scalar("SELECT count(*) FROM entity_properties WHERE entity_id = ANY($1)")
            .bind(vec![merged.to_string(), alumni.to_string()])
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(source_values, 0);
    let link_now: Value = world
        .scalar(
            "SELECT values FROM entity_properties WHERE id = $1",
            task_link,
        )
        .await;
    assert_eq!(link_now, refs(&[stays]));

    // Pipelines: both deals now name the survivor, through a journaled write.
    let entries: Vec<Value> = sqlx::query_scalar(
        "SELECT ep.values FROM entity_properties ep JOIN database_rows r ON r.id::text = ep.entity_id
         JOIN database_columns c ON c.table_id = r.table_id AND c.property_definition_id = ep.property_definition_id
         WHERE r.table_id = $1 AND c.id = $2 ORDER BY r.position",
    )
    .bind(pipeline.table_id.into_uuid())
    .bind(pipeline.primary_column_id.into_uuid())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(entries.len(), 2);
    for entry in &entries {
        let named: Vec<&str> = entry["value"]
            .as_array()
            .unwrap()
            .iter()
            .map(|reference| reference["entity_id"].as_str().unwrap())
            .collect();
        assert_eq!(named, vec![stays.to_string().as_str()]);
    }
    let version_after: i64 = world
        .scalar(
            "SELECT version FROM database_tables WHERE id = $1",
            pipeline.table_id.into_uuid(),
        )
        .await;
    assert_eq!(version_after, version_before + 1);
    let journaled: i64 = world.scalar("SELECT count(*) FROM database_changes WHERE table_id = $1 AND version = (SELECT version FROM database_tables WHERE id = $1)", pipeline.table_id.into_uuid()).await;
    assert_eq!(journaled, 1);

    // Discussions, favorites and lists.
    let moved: i64 = world
        .scalar(
            "SELECT count(*) FROM comms_messages WHERE crm_company_message_parent_id = $1",
            stays,
        )
        .await;
    assert_eq!(moved, 2);
    let favorite: String = sqlx::query_scalar("SELECT entity_id FROM favorite WHERE user_id = $1")
        .bind(OWNER)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(favorite, stays.to_string());
    let list_now: Value = world
        .scalar("SELECT config FROM saved_view WHERE id = $1", list)
        .await;
    assert_eq!(list_now["companyIds"], json!([stays.to_string()]));

    // The teammate shares exactly the mail they shared, as domains, never
    // through the survivor; their history says why.
    let (revision_after, rules) = world.active_rules().await;
    assert_eq!(revision_after, revision_before + 1);
    let mut expected = vec![
        EmailInclusionRule::Domain {
            domain: "partner.example.net".into(),
        },
        EmailInclusionRule::Domain {
            domain: "wrenmoor.example.com".into(),
        },
    ];
    expected.sort();
    assert_eq!(rules.include, expected);
    let (action, actor, details): (String, String, Value) = sqlx::query_as(
        "SELECT action, actor_kind, details FROM crm_email_policy_audit WHERE team_id = $1 AND user_id = $2 ORDER BY event_id DESC LIMIT 1",
    )
    .bind(world.team)
    .bind(SHARER)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (action.as_str(), actor.as_str()),
        ("records_merged", "system")
    );
    assert_eq!(details["merge_id"], json!(merge_id));
    assert_eq!(details["record_type"], "company");

    // One activity entry on the survivor, with only the team-visible value.
    let (action, payload): (String, Value) = sqlx::query_as(
        "SELECT action, action_payload FROM activity_events WHERE entity_type = 'crm_company' AND entity_id = $1",
    )
    .bind(stays.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(action, "record_merged");
    assert_eq!(payload["dropped"].as_array().unwrap().len(), 1);
    assert!(
        !payload.to_string().contains("private"),
        "a private value never reaches activity"
    );

    // The log keeps every changed row, the private value included.
    let logged: Vec<(String, String)> =
        sqlx::query_as("SELECT owner, table_name FROM crm_merge_changes WHERE merge_id = $1")
            .bind(merge_id)
            .fetch_all(&pool)
            .await
            .unwrap();
    for (owner, table) in [
        ("crm", "crm_domains"),
        ("crm", "crm_contacts"),
        ("crm", "crm_companies"),
        ("crm", "crm_email_consent"),
        ("properties", "entity_properties"),
        ("properties", "dropped_value"),
        ("databases", "entity_properties"),
        ("messages", "comms_messages"),
        ("favorites", "favorite"),
        ("saved_views", "saved_view"),
    ] {
        assert!(
            logged.iter().any(|(o, t)| o == owner && t == table),
            "{owner}.{table} is logged"
        );
    }
    let private_logged: i64 = world.scalar("SELECT count(*) FROM crm_merge_changes WHERE merge_id = $1 AND previous::text LIKE '%private%'", merge_id).await;
    assert!(private_logged >= 1);
    // The survivor favorite the merge created is logged as new, so undoing
    // the merge can tell it from one the user already had.
    let created_favorite: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_merge_changes WHERE merge_id = $1 AND table_name = 'favorite'
           AND row_key->>'entity_id' = $2 AND previous = 'null'::jsonb",
    )
    .bind(merge_id)
    .bind(stays.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(created_favorite, 1);
}

/// A teammate leaves while a merge rewrites their rules. The leave locks
/// their membership and cascades into their consent; the merge locks that
/// consent, then writes rows that reference the membership. The merge takes
/// the membership first, so the leave waits for it instead of deadlocking.
async fn merge_while_the_sharer_leaves(mut world: World, merging: MergeTargets) {
    // Leaving also releases this record and marks the team's previews stale.
    let own = world
        .company("Sharer's own", true, &["own.example.com"])
        .await;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(own)
        .bind(SHARER)
        .execute(&world.pool)
        .await
        .unwrap();
    let gate = Arc::new(ContactWriteGate::default());
    world.merges = world.merges.with_after_sharing_lock(gate.clone());

    let merge = world.merge(&merging, SharingRulesChoice::Keep);
    let leave = async {
        tokio::time::timeout(std::time::Duration::from_secs(5), gate.entered.notified())
            .await
            .expect("the merge locks the sharer's rules");
        let leaving = {
            let pool = world.pool.clone();
            let team = world.team;
            tokio::spawn(async move {
                sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
                    .bind(team)
                    .bind(SHARER)
                    .execute(&pool)
                    .await
            })
        };
        super::member_departure::blocked(&world.pool, &leaving).await;
        gate.resume.notify_one();
        leaving
    };
    let (merged, leaving) = tokio::join!(merge, leave);

    merged.expect("the merge commits");
    assert_eq!(
        leaving
            .await
            .unwrap()
            .expect("the leave commits")
            .rows_affected(),
        1
    );
    let (visibility, owner): (String, Option<String>) =
        sqlx::query_as("SELECT visibility, user_id FROM crm_companies WHERE id = $1")
            .bind(own)
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert_eq!((visibility.as_str(), owner), ("team", None));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_sharer_leaving_during_a_merge_of_a_company_their_rules_name_does_not_deadlock(
    pool: PgPool,
) {
    let world = World::new(pool).await;
    let stays = world.company("Orrin", true, &["orrin.example.com"]).await;
    let merged = world
        .company("Orrin Labs", true, &["orrin-labs.example.com"])
        .await;
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![EmailInclusionRule::Company { company_id: merged }],
        })
        .await;
    merge_while_the_sharer_leaves(world, targets(stays, &[merged])).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_sharer_leaving_during_a_merge_of_a_person_their_rules_name_does_not_deadlock(
    pool: PgPool,
) {
    let world = World::new(pool).await;
    let orrin = world.company("Orrin", true, &["orrin.example.com"]).await;
    let stays = world
        .contact(Some(orrin), Some("Ada Orr"), &["ada@orrin.example.com"], 10)
        .await;
    let merged = world
        .contact(
            Some(orrin),
            Some("Ada O."),
            &["a.orr@orrin.example.com"],
            20,
        )
        .await;
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![EmailInclusionRule::Contact { contact_id: merged }],
        })
        .await;
    merge_while_the_sharer_leaves(world, contact_targets(stays, &[merged])).await;
}

impl World {
    /// A promoted shared inbox, delegated to the sharer, sharing only the mail
    /// `rules` select.
    async fn shared_inbox_delegated_to_sharer(&self, rules: &EmailRuleSet) {
        let shared = "macro|merge-sales@example.net";
        for (id, team_role) in [(SHARER, Some("member")), (shared, None)] {
            let macro_user = Uuid::now_v7();
            sqlx::query("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)")
                .bind(macro_user)
                .bind(id)
                .execute(&self.pool)
                .await
                .unwrap();
            sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#)
                .bind(id)
                .bind(macro_user)
                .execute(&self.pool)
                .await
                .unwrap();
            if let Some(role) = team_role {
                sqlx::query("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, $3::team_role)")
                    .bind(self.team)
                    .bind(id)
                    .bind(role)
                    .execute(&self.pool)
                    .await
                    .unwrap();
            }
        }
        sqlx::query("INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)")
            .bind(shared)
            .execute(&self.pool)
            .await
            .unwrap();
        let link = insert_email_link(&self.pool, shared, "merge-sales@example.net")
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id) VALUES ($1, $2, $3)",
        )
        .bind(SHARER)
        .bind(shared)
        .bind(link)
        .execute(&self.pool)
        .await
        .unwrap();
        let mut tx = self.pool.begin().await.unwrap();
        sqlx::query(
            "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled, consent_incarnation)
             VALUES ($1, $2, 'shared', $3, FALSE, $4)",
        )
        .bind(self.team)
        .bind(shared)
        .bind(link)
        .bind(Uuid::now_v7())
        .execute(&mut *tx)
        .await
        .unwrap();
        let revision = CompaniesRepositoryImpl::insert_rule_revision(
            &mut tx,
            self.team,
            shared,
            crm_core::email_privacy::EmailConsentOwnerKind::Shared,
            link,
            rules,
        )
        .await
        .unwrap();
        sqlx::query(
            "UPDATE crm_email_consent SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = $3
             WHERE team_id = $1 AND link_id = $2",
        )
        .bind(self.team)
        .bind(link)
        .bind(revision)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }
}

/// The sharer keeps a person private who is filed under the company being
/// merged away, and leaves while the merge runs. The leave locks their
/// membership and a shared inbox's consent, then releases that person; the
/// merge locks the person with the companies, so it takes the memberships and
/// consents the rules need before the records, and the leave waits for it.
async fn merge_while_a_sharer_with_a_private_person_there_leaves(
    mut world: World,
    stays: Uuid,
    merged: Uuid,
) {
    let person = world
        .contact(Some(merged), Some("Pell Vance"), &["pell@example.com"], 5)
        .await;
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(person)
        .bind(SHARER)
        .execute(&world.pool)
        .await
        .unwrap();
    let gate = Arc::new(ContactWriteGate::default());
    world.merges = world.merges.with_after_record_lock(gate.clone());

    let merging = targets(stays, &[merged]);
    let merge = world.merge(&merging, SharingRulesChoice::Keep);
    let leave = async {
        tokio::time::timeout(std::time::Duration::from_secs(5), gate.entered.notified())
            .await
            .expect("the merge locks the companies and their people");
        let leaving = {
            let pool = world.pool.clone();
            let team = world.team;
            tokio::spawn(async move {
                sqlx::query("DELETE FROM team_user WHERE team_id = $1 AND user_id = $2")
                    .bind(team)
                    .bind(SHARER)
                    .execute(&pool)
                    .await
            })
        };
        super::member_departure::blocked(&world.pool, &leaving).await;
        gate.resume.notify_one();
        leaving
    };
    let (committed, leaving) = tokio::join!(merge, leave);

    committed.expect("the merge commits");
    assert_eq!(
        leaving
            .await
            .unwrap()
            .expect("the leave commits")
            .rows_affected(),
        1
    );
    let (visibility, owner, company): (String, Option<String>, Option<Uuid>) =
        sqlx::query_as("SELECT visibility, user_id, company_id FROM crm_contacts WHERE id = $1")
            .bind(person)
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert_eq!(
        (visibility.as_str(), owner, company),
        ("team", None, Some(stays))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_sharer_with_a_private_person_at_the_merged_company_leaving_mid_merge_does_not_deadlock(
    pool: PgPool,
) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.org"]).await;
    let merged = world.company("Merged", true, &["merged.example.org"]).await;
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![EmailInclusionRule::Company { company_id: merged }],
        })
        .await;
    merge_while_a_sharer_with_a_private_person_there_leaves(world, stays, merged).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_shared_inbox_delegate_with_a_private_person_at_the_merged_company_leaving_mid_merge_does_not_deadlock(
    pool: PgPool,
) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.org"]).await;
    let merged = world.company("Merged", true, &["merged.example.org"]).await;
    world
        .shared_inbox_delegated_to_sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![EmailInclusionRule::Company { company_id: merged }],
        })
        .await;
    merge_while_a_sharer_with_a_private_person_there_leaves(world, stays, merged).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stopping_sharing_removes_the_rule_without_pointing_it_at_the_survivor(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world
        .company("Fenlark Health", true, &["fenlark.example.com"])
        .await;
    let merged = world
        .company("Fenlark", true, &["fenlark-health.example.com"])
        .await;
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![EmailInclusionRule::Company { company_id: merged }],
        })
        .await;

    world
        .merge(&targets(stays, &[merged]), SharingRulesChoice::Stop)
        .await
        .unwrap();
    let (_, rules) = world.active_rules().await;
    assert!(rules.include.is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_retry_returns_the_first_result_and_a_changed_review_is_refused(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let other = world.company("Other", true, &["other.example.com"]).await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let command = MergeCommand {
        targets: merge.clone(),
        revision: preview.revision.clone(),
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: Vec::new(),
    };

    // A person filed after the review changes what it showed.
    world.person(merged, "late@merged.example.com", false).await;
    assert!(matches!(
        world.merges.commit(&world.scope(), &command).await,
        Err(MergeError::PreviewStale)
    ));

    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let command = MergeCommand {
        revision: preview.revision,
        ..command
    };
    let first = world.merges.commit(&world.scope(), &command).await.unwrap();
    let again = world.merges.commit(&world.scope(), &command).await.unwrap();
    assert!(again.replayed);
    assert_eq!(again.outcome, first.outcome);
    let merges: i64 = world
        .scalar(
            "SELECT count(*) FROM crm_merges WHERE team_id = $1",
            world.team,
        )
        .await;
    assert_eq!(merges, 1);

    let reused = MergeCommand {
        targets: targets(stays, &[other]),
        ..command
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &reused).await,
        Err(MergeError::RequestReused)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn people_sharing_an_address_across_companies_block_the_merge(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    world.person(stays, "pat@shared.example.com", false).await;
    let archived = world.person(merged, "pat@shared.example.com", true).await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let Some(MergeBlock::SameAddressPeople { people }) = preview.blocked.clone() else {
        panic!("expected the same-address block");
    };
    assert!(
        people
            .iter()
            .any(|person| person.contact_id == archived && person.archived)
    );
    let refused = world
        .merges
        .commit(
            &world.scope(),
            &MergeCommand {
                targets: merge,
                revision: preview.revision,
                request_key: Uuid::now_v7(),
                sharing_rules: SharingRulesChoice::Keep,
                people: Vec::new(),
            },
        )
        .await;
    assert!(matches!(
        refused,
        Err(MergeError::Conflict(MergeBlock::SameAddressPeople { .. }))
    ));
    let left: i64 = world
        .scalar("SELECT count(*) FROM crm_companies WHERE id = $1", merged)
        .await;
    assert_eq!(left, 1, "nothing is written");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn archived_foreign_and_merged_companies_are_refused(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let archived = world
        .company("Archived", true, &["archived.example.com"])
        .await;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(archived)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        world.merges.preview(&world.scope(), &targets(stays, &[archived]), &[]).await,
        Err(MergeError::RecordHidden(id)) if id == archived
    ));

    let elsewhere = Uuid::now_v7();
    seed_team(&pool, elsewhere, "macro|elsewhere@example.com")
        .await
        .unwrap();
    let foreign = insert_company(&pool, elsewhere, true, &["foreign.example.com"])
        .await
        .unwrap();
    assert!(matches!(
        world
            .merges
            .preview(&world.scope(), &targets(stays, &[foreign]), &[])
            .await,
        Err(MergeError::RecordUnavailable)
    ));

    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    world
        .merge(&targets(stays, &[merged]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    let third = world.company("Third", true, &["third.example.com"]).await;
    assert!(matches!(
        world.merges.preview(&world.scope(), &targets(third, &[merged]), &[]).await,
        Err(MergeError::AlreadyMerged { record_id, current_id }) if record_id == merged && current_id == stays
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn merging_the_survivor_again_points_every_old_id_at_the_last_one(pool: PgPool) {
    let world = World::new(pool).await;
    let first = world.company("First", true, &["first.example.com"]).await;
    let second = world.company("Second", true, &["second.example.com"]).await;
    let last = world.company("Last", true, &["last.example.com"]).await;

    world
        .merge(&targets(second, &[first]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    world
        .merge(&targets(last, &[second]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    for old in [first, second] {
        let current: Uuid = world
            .scalar(
                "SELECT company_id FROM crm_company_aliases WHERE retired_id = $1",
                old,
            )
            .await;
        assert_eq!(current, last);
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn keeping_a_rule_set_past_the_limit_is_refused_but_stopping_works(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let many: Vec<String> = (0..20)
        .map(|n| format!("d{n}.merged.example.com"))
        .collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let merged = world.company("Merged", true, &many).await;
    let mut include: Vec<EmailInclusionRule> = (0
        ..crm_core::email_rules::MAX_EMAIL_INCLUSION_RULES - 1)
        .map(|n| EmailInclusionRule::Domain {
            domain: format!("r{n}.example.net"),
        })
        .collect();
    include.push(EmailInclusionRule::Company { company_id: merged });
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include,
        })
        .await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert!(!preview.sharing_rules.unwrap().keep_fits);
    assert!(matches!(
        world.merge(&merge, SharingRulesChoice::Keep).await,
        Err(MergeError::SharingRulesTooLarge)
    ));
    world.merge(&merge, SharingRulesChoice::Stop).await.unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn opposing_merges_at_once_commit_one_and_refuse_the_other(pool: PgPool) {
    let world = Arc::new(World::new(pool.clone()).await);
    let first = world.company("First", true, &["first.example.com"]).await;
    let second = world.company("Second", true, &["second.example.com"]).await;

    let commands = [targets(first, &[second]), targets(second, &[first])];
    let mut reviewed = Vec::new();
    for merge in &commands {
        let preview = world
            .merges
            .preview(&world.scope(), merge, &[])
            .await
            .unwrap();
        reviewed.push(MergeCommand {
            targets: merge.clone(),
            revision: preview.revision,
            request_key: Uuid::now_v7(),
            sharing_rules: SharingRulesChoice::Keep,
            people: Vec::new(),
        });
    }
    let runs = reviewed.into_iter().map(|command| {
        let world = world.clone();
        tokio::spawn(async move { world.merges.commit(&world.scope(), &command).await })
    });
    let results: Vec<_> = futures::future::join_all(runs)
        .await
        .into_iter()
        .map(|joined| joined.unwrap())
        .collect();

    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(results.iter().any(|result| matches!(
        result,
        Err(MergeError::AlreadyMerged { .. } | MergeError::RecordUnavailable)
    )));
    let companies: i64 =
        sqlx::query_scalar("SELECT count(*) FROM crm_companies WHERE id = ANY($1)")
            .bind(vec![first, second])
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(companies, 1, "exactly one company stays");
    let aliases: i64 = world
        .scalar(
            "SELECT count(*) FROM crm_company_aliases WHERE company_id = $1 OR retired_id = $1",
            first,
        )
        .await;
    assert_eq!(aliases, 1, "no alias points both ways");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_admin_demoted_after_the_review_cannot_commit_it(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();

    sqlx::query("UPDATE team_user SET team_role = 'member' WHERE team_id = $1 AND user_id = $2")
        .bind(world.team)
        .bind(OWNER)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        matches!(
            world
                .merges
                .preview(&world.scope(), &targets(stays, &[merged]), &[])
                .await,
            Err(MergeError::PermissionRequired)
        ),
        "nor can they review it again"
    );
    let command = MergeCommand {
        targets: merge,
        revision: preview.revision,
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: Vec::new(),
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &command).await,
        Err(MergeError::PermissionRequired)
    ));
    let left: i64 = world
        .scalar("SELECT count(*) FROM crm_companies WHERE id = $1", merged)
        .await;
    assert_eq!(left, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_merge_log_records_each_new_old_id(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;

    let outcome = world
        .merge(&targets(stays, &[merged]), SharingRulesChoice::Keep)
        .await
        .unwrap();

    let logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_merge_changes
         WHERE merge_id = $1 AND table_name = 'crm_company_aliases'
           AND row_key = jsonb_build_object('retired_id', $2::uuid) AND previous = 'null'::jsonb",
    )
    .bind(outcome.merge_id)
    .bind(merged)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(logged, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_domain_changing_company_after_the_review_makes_it_stale(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let merge = targets(stays, &[merged]);
    let before = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();

    // The review shows the same domains either way; only who holds one moved.
    sqlx::query("UPDATE crm_domains SET company_id = $1 WHERE domain = 'merged.example.com'")
        .bind(stays)
        .execute(&pool)
        .await
        .unwrap();
    let after = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert_eq!(after.identifiers, before.identifiers);
    assert_ne!(after.revision, before.revision);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_merged_value_fills_a_property_the_survivor_left_empty(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let tier = world.definition("Tier", false).await;
    world
        .value(&stays.to_string(), "COMPANY", tier, Value::Null)
        .await;
    world
        .value(&merged.to_string(), "COMPANY", tier, text("Gold"))
        .await;

    world
        .merge(&targets(stays, &[merged]), SharingRulesChoice::Keep)
        .await
        .unwrap();

    let kept: Value = sqlx::query_scalar(
        "SELECT values FROM entity_properties
         WHERE entity_type = 'COMPANY' AND entity_id = $1 AND property_definition_id = $2",
    )
    .bind(stays.to_string())
    .bind(tier)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, text("Gold"));
}

/// A team company pipeline holding an entry for each of `companies`.
async fn company_pipeline(
    world: &World,
    name: &str,
    companies: &[Uuid],
) -> crm_core::pipelines::Pipeline {
    let owner = Viewer {
        user_id: user(OWNER),
        acting_bot: None,
    };
    let pipeline = world
        .workflows
        .create(
            &owner,
            NewPipeline {
                name: name.into(),
                record_type: Some(PipelineRecordType::Company),
                sharing: PipelineSharing::Team,
                stages: Vec::new(),
                fields: Vec::new(),
            },
        )
        .await
        .unwrap()
        .pipeline
        .pipeline;
    for company in companies {
        world
            .workflows
            .add(
                &owner,
                pipeline.id,
                vec![EntryAddition {
                    record: Some(RecordTarget::Id(*company)),
                    set: Vec::new(),
                }],
                false,
            )
            .await
            .unwrap();
    }
    pipeline
}

/// The companies each row's primary cell names, in row order.
async fn named_in(pool: &PgPool, pipeline: &crm_core::pipelines::Pipeline) -> Vec<Vec<String>> {
    let cells: Vec<Value> = sqlx::query_scalar(
        "SELECT ep.values FROM entity_properties ep JOIN database_rows r ON r.id::text = ep.entity_id
         JOIN database_columns c ON c.table_id = r.table_id AND c.property_definition_id = ep.property_definition_id
         WHERE r.table_id = $1 AND c.id = $2 ORDER BY r.position",
    )
    .bind(pipeline.table_id.into_uuid())
    .bind(pipeline.primary_column_id.into_uuid())
    .fetch_all(pool)
    .await
    .unwrap();
    cells
        .iter()
        .map(|cell| {
            cell["value"]
                .as_array()
                .unwrap()
                .iter()
                .map(|reference| reference["entity_id"].as_str().unwrap().to_string())
                .collect()
        })
        .collect()
}

async fn logged_cells(pool: &PgPool, merge_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM crm_merge_changes
         WHERE merge_id = $1 AND owner = 'databases' AND table_name = 'entity_properties'",
    )
    .bind(merge_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_trashed_pipeline_restored_later_names_the_company_that_stays(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let pipeline = company_pipeline(&world, "Old deals", &[merged]).await;
    sqlx::query("UPDATE crm_pipeline_entities SET trashed_at = now() WHERE id = $1")
        .bind(pipeline.id)
        .execute(&pool)
        .await
        .unwrap();

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert_eq!(preview.moves.pipeline_entries, 0, "the trash isn't shown");
    let outcome = world.merge(&merge, SharingRulesChoice::Keep).await.unwrap();

    sqlx::query("UPDATE crm_pipeline_entities SET trashed_at = NULL WHERE id = $1")
        .bind(pipeline.id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        named_in(&pool, &pipeline).await,
        vec![vec![stays.to_string()]]
    );
    assert_eq!(logged_cells(&pool, outcome.merge_id).await, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_company_column_of_an_ordinary_database_names_the_company_that_stays(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let other = world.company("Other", true, &["other.example.com"]).await;
    // A database with a company column that no pipeline owns: a pipeline's
    // database, kept when its pipeline row goes (with its cleanup trigger off).
    let database = company_pipeline(&world, "Accounts", &[merged, other]).await;
    let mut detach = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *detach)
        .await
        .unwrap();
    sqlx::query("DELETE FROM crm_pipeline_entities WHERE id = $1")
        .bind(database.id)
        .execute(&mut *detach)
        .await
        .unwrap();
    detach.commit().await.unwrap();
    assert_eq!(
        named_in(&pool, &database).await,
        vec![vec![merged.to_string()], vec![other.to_string()]]
    );
    let version_before: i64 = world
        .scalar(
            "SELECT version FROM database_tables WHERE id = $1",
            database.table_id.into_uuid(),
        )
        .await;

    let outcome = world
        .merge(&targets(stays, &[merged]), SharingRulesChoice::Keep)
        .await
        .unwrap();

    // Grouped by that column, the row now falls under the company that stays.
    assert_eq!(
        named_in(&pool, &database).await,
        vec![vec![stays.to_string()], vec![other.to_string()]]
    );
    assert_eq!(logged_cells(&pool, outcome.merge_id).await, 1);
    // One journaled write through the database write path, at the version
    // the merge's own write made.
    let version_after: i64 = world
        .scalar(
            "SELECT version FROM database_tables WHERE id = $1",
            database.table_id.into_uuid(),
        )
        .await;
    assert_eq!(version_after, version_before + 1);
    let journaled: i64 = world
        .scalar(
            "SELECT count(*) FROM database_changes WHERE table_id = $1 AND version = (SELECT version FROM database_tables WHERE id = $1)",
            database.table_id.into_uuid(),
        )
        .await;
    assert_eq!(journaled, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_commit_names_each_teammate_whose_rules_it_rewrote_to_tell_them(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![EmailInclusionRule::Company { company_id: merged }],
        })
        .await;
    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let command = MergeCommand {
        targets: merge,
        revision: preview.revision,
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: Vec::new(),
    };

    let committed = world.merges.commit(&world.scope(), &command).await.unwrap();
    assert_eq!(
        committed.sharing_owners,
        vec![SharingOwner {
            user_id: SHARER.to_string(),
            record_type: MergeRecordType::Company,
        }]
    );
    let again = world.merges.commit(&world.scope(), &command).await.unwrap();
    assert!(again.replayed);
    assert!(
        again.sharing_owners.is_empty(),
        "a retry tells no one again"
    );
}

/// Commit `writer` once another session of this test's database waits on a
/// lock: the merge has reached the lock the writer holds.
async fn release_when_blocked(pool: PgPool, writer: sqlx::Transaction<'static, sqlx::Postgres>) {
    for _ in 0..400 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        if waiting > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    writer.commit().await.unwrap();
}

/// The review of `merge`, ready to commit.
async fn reviewed_command(world: &World, merge: &MergeTargets) -> MergeCommand {
    let preview = world
        .merges
        .preview(&world.scope(), merge, &[])
        .await
        .unwrap();
    MergeCommand {
        targets: merge.clone(),
        revision: preview.revision,
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: Vec::new(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_database_cell_edited_while_the_merge_waits_keeps_the_edit(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let other = world.company("Other", true, &["other.example.com"]).await;
    let database = company_pipeline(&world, "Accounts", &[merged]).await;
    let mut detach = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *detach)
        .await
        .unwrap();
    sqlx::query("DELETE FROM crm_pipeline_entities WHERE id = $1")
        .bind(database.id)
        .execute(&mut *detach)
        .await
        .unwrap();
    detach.commit().await.unwrap();

    let command = reviewed_command(&world, &targets(stays, &[merged])).await;

    // A writer holds the table's version row, as every batch does until it
    // commits, and points the cell at another company.
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT version FROM database_tables WHERE id = $1 FOR UPDATE")
        .bind(database.table_id.into_uuid())
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE entity_properties ep SET values = $3
         FROM database_rows r, database_columns c
         WHERE r.id::text = ep.entity_id AND r.table_id = $1
           AND c.table_id = r.table_id AND c.id = $2
           AND c.property_definition_id = ep.property_definition_id",
    )
    .bind(database.table_id.into_uuid())
    .bind(database.primary_column_id.into_uuid())
    .bind(refs(&[other]))
    .execute(&mut *writer)
    .await
    .unwrap();

    let scope = world.scope();
    let (merging, ()) = tokio::join!(
        world.merges.commit(&scope, &command),
        release_when_blocked(pool.clone(), writer)
    );
    merging.unwrap();

    assert_eq!(
        named_in(&pool, &database).await,
        vec![vec![other.to_string()]],
        "the merge read the writer's value, not the one before it"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn another_teams_pipeline_naming_a_merged_company_names_the_one_that_stays(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let pipeline = company_pipeline(&world, "Partners", &[merged]).await;
    // A company cell may name another team's company.
    let other_owner = "macro|merge-other@example.com";
    let macro_user = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
    )
    .bind(macro_user)
    .bind("merge-other@example.com")
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'merge-other@example.com', $2)"#)
        .bind(other_owner)
        .bind(macro_user)
        .execute(&pool)
        .await
        .unwrap();
    let other_team = Uuid::now_v7();
    sqlx::query("INSERT INTO team (id, name, owner_id) VALUES ($1, 'other', $2)")
        .bind(other_team)
        .bind(other_owner)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE crm_pipeline_entities SET team_id = $2 WHERE id = $1")
        .bind(pipeline.id)
        .bind(other_team)
        .execute(&pool)
        .await
        .unwrap();

    let outcome = world
        .merge(&targets(stays, &[merged]), SharingRulesChoice::Keep)
        .await
        .unwrap();

    assert_eq!(
        named_in(&pool, &pipeline).await,
        vec![vec![stays.to_string()]]
    );
    assert_eq!(logged_cells(&pool, outcome.merge_id).await, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pipeline_cell_another_merge_is_writing_is_read_after_it(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let other = world.company("Other", true, &["other.example.com"]).await;
    let pipeline = company_pipeline(&world, "Deals", &[merged]).await;

    let command = reviewed_command(&world, &targets(stays, &[merged])).await;

    // Another team's merge holds the pipeline FOR SHARE as this one does, and
    // its write holds the table's version row while it changes the cell.
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM crm_pipeline_entities WHERE id = $1 FOR SHARE")
        .bind(pipeline.id)
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query("SELECT version FROM database_tables WHERE id = $1 FOR UPDATE")
        .bind(pipeline.table_id.into_uuid())
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE entity_properties ep SET values = $3
         FROM database_rows r, database_columns c
         WHERE r.id::text = ep.entity_id AND r.table_id = $1
           AND c.table_id = r.table_id AND c.id = $2
           AND c.property_definition_id = ep.property_definition_id",
    )
    .bind(pipeline.table_id.into_uuid())
    .bind(pipeline.primary_column_id.into_uuid())
    .bind(refs(&[other]))
    .execute(&mut *writer)
    .await
    .unwrap();

    let scope = world.scope();
    let (merging, ()) = tokio::join!(
        world.merges.commit(&scope, &command),
        release_when_blocked(pool.clone(), writer)
    );

    // It read the other write's value, which the review didn't show, so it
    // refuses rather than writing over it.
    assert!(matches!(merging, Err(MergeError::PreviewStale)));
    assert_eq!(
        named_in(&pool, &pipeline).await,
        vec![vec![other.to_string()]]
    );
}

const CONTACTS_PROPERTY: &str = "00000001-0000-0000-0000-000000000013";

fn contact_targets(survivor: Uuid, sources: &[Uuid]) -> MergeTargets {
    MergeTargets::new(MergeRecordType::Contact, survivor, sources.iter().copied()).unwrap()
}

fn contact_refs(ids: &[Uuid]) -> Value {
    json!({
        "type": "EntityReference",
        "value": ids.iter().map(|id| json!({"entity_type": "CONTACT", "entity_id": id.to_string()})).collect::<Vec<_>>(),
    })
}

impl World {
    /// A contact holding `addresses`, the first as its primary, interacted
    /// with `days_ago` days back.
    async fn contact(
        &self,
        company: Option<Uuid>,
        name: Option<&str>,
        addresses: &[&str],
        days_ago: i32,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO crm_contacts (id, team_id, company_id, name, email, first_interaction, last_interaction)
             VALUES ($1, $2, $3, $4, $5, now() - make_interval(days => $6), now() - make_interval(days => $6))",
        )
        .bind(id)
        .bind(self.team)
        .bind(company)
        .bind(name)
        .bind(addresses.first().copied())
        .bind(days_ago)
        .execute(&self.pool)
        .await
        .unwrap();
        for address in addresses.iter().skip(1) {
            sqlx::query("INSERT INTO crm_contact_emails (contact_id, email) VALUES ($1, $2)")
                .bind(id)
                .bind(address)
                .execute(&self.pool)
                .await
                .unwrap();
        }
        id
    }

    async fn mailbox(&self, contact: Uuid, link: Uuid) {
        sqlx::query("INSERT INTO crm_contact_sources (contact_id, link_id) VALUES ($1, $2)")
            .bind(contact)
            .bind(link)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    async fn addresses(&self, contact: Uuid) -> Vec<String> {
        let mut addresses: Vec<String> =
            sqlx::query_scalar("SELECT email FROM crm_contact_emails WHERE contact_id = $1")
                .bind(contact)
                .fetch_all(&self.pool)
                .await
                .unwrap();
        addresses.sort();
        addresses
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_merge_moves_addresses_mailboxes_and_everything_naming_the_merged_people(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let acme = world.company("Acme", true, &["acme.example.com"]).await;
    let stays = world
        .contact(
            Some(acme),
            Some("Pat Lee"),
            &["pat@acme.example.com", "shared@acme.example.com"],
            10,
        )
        .await;
    let merged = world
        .contact(
            Some(acme),
            Some("Pat L."),
            &[
                "pat.lee@acme.example.com",
                "pat@home.example.com",
                "shared@acme.example.com",
            ],
            30,
        )
        .await;
    let unfiled = world
        .contact(None, None, &["p.lee@mail.example.com"], 1)
        .await;
    // The later contact by id holds the oldest address, so the review lists
    // the addresses joining by date, as the merge places them, not by contact.
    sqlx::query(
        "UPDATE crm_contact_emails SET created_at = now() - interval '1 day' WHERE contact_id = $1",
    )
    .bind(unfiled)
    .execute(&pool)
    .await
    .unwrap();

    let link_both = insert_email_link(&pool, OWNER, "owner@acme.example.com")
        .await
        .unwrap();
    let link_merged = insert_email_link(&pool, OWNER, "owner2@acme.example.com")
        .await
        .unwrap();
    world.mailbox(stays, link_both).await;
    world.mailbox(merged, link_both).await;
    world.mailbox(merged, link_merged).await;
    world.mailbox(unfiled, link_merged).await;

    let phone = world.definition("Phone", false).await;
    let notes = world.definition("My notes", true).await;
    world
        .value(&stays.to_string(), "CONTACT", phone, text("555-0100"))
        .await;
    world
        .value(&merged.to_string(), "CONTACT", phone, text("555-0199"))
        .await;
    world
        .value(&stays.to_string(), "CONTACT", notes, text("keep"))
        .await;
    world
        .value(&merged.to_string(), "CONTACT", notes, text("private"))
        .await;
    world
        .value(
            "task-1",
            "DOCUMENT",
            CONTACTS_PROPERTY.parse().unwrap(),
            contact_refs(&[merged, stays]),
        )
        .await;

    let owner = Viewer {
        user_id: user(OWNER),
        acting_bot: None,
    };
    let pipeline = world
        .workflows
        .create(
            &owner,
            NewPipeline {
                name: "Hiring".into(),
                record_type: Some(PipelineRecordType::Contact),
                sharing: PipelineSharing::Team,
                stages: Vec::new(),
                fields: Vec::new(),
            },
        )
        .await
        .unwrap()
        .pipeline
        .pipeline;
    for contact in [stays, merged] {
        world
            .workflows
            .add(
                &owner,
                pipeline.id,
                vec![EntryAddition {
                    record: Some(RecordTarget::Id(contact)),
                    set: Vec::new(),
                }],
                false,
            )
            .await
            .unwrap();
    }

    let root = Uuid::now_v7();
    for (id, thread) in [(root, None), (Uuid::now_v7(), Some(root))] {
        sqlx::query(
            "INSERT INTO comms_messages (id, parent_entity_type, parent_entity_id, thread_id, sender_id, content)
             VALUES ($1, 'crm_contact', $2, $3, $4, 'note')",
        )
        .bind(id)
        .bind(merged.to_string())
        .bind(thread)
        .bind(OWNER)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO favorite (user_id, entity_type, entity_id) VALUES ($1, 'crm_contact', $2)",
    )
    .bind(OWNER)
    .bind(merged.to_string())
    .execute(&pool)
    .await
    .unwrap();
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![EmailInclusionRule::Contact { contact_id: merged }],
        })
        .await;

    let merge = contact_targets(stays, &[merged, unfiled]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert_eq!(preview.record_type, MergeRecordType::Contact);
    assert_eq!(preview.survivor.name, "Pat Lee");
    let mut names: Vec<&str> = preview
        .sources
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        vec!["Pat L.", "p.lee@mail.example.com"],
        "a contact without a name is named by its address"
    );
    assert_eq!(
        preview.identifiers,
        [
            "pat@acme.example.com",
            "shared@acme.example.com",
            "p.lee@mail.example.com",
            "pat.lee@acme.example.com",
            "pat@home.example.com",
        ]
        .map(String::from),
        "its own addresses first, its primary first, then the others' by date, a shared one once"
    );
    assert_eq!(preview.moves.contacts, 0, "people are the records merged");
    assert_eq!(preview.moves.pipeline_entries, 1);
    assert_eq!(preview.moves.references, 1);
    assert_eq!(preview.moves.discussion_messages, 2);
    assert_eq!(preview.shared_pipelines.len(), 1);
    assert_eq!(preview.shared_pipelines[0].entries_after, 2);
    assert_eq!(
        preview
            .conflicts
            .iter()
            .map(|conflict| conflict.property_id)
            .collect::<Vec<_>>(),
        vec![phone],
        "only the team-visible difference is shown"
    );
    let sharing = preview.sharing_rules.clone().unwrap();
    assert_eq!((sharing.teammates, sharing.keep_fits), (1, true));
    assert!(preview.blocked.is_none());

    let sources_before: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, contact_id, link_id FROM crm_contact_sources WHERE contact_id = ANY($1)",
    )
    .bind(vec![merged, unfiled])
    .fetch_all(&pool)
    .await
    .unwrap();
    let (first_before, last_before): (
        chrono::DateTime<chrono::Utc>,
        chrono::DateTime<chrono::Utc>,
    ) = sqlx::query_as(
        "SELECT first_interaction, last_interaction FROM crm_contacts WHERE id = $1",
    )
    .bind(stays)
    .fetch_one(&pool)
    .await
    .unwrap();

    let outcome = world.merge(&merge, SharingRulesChoice::Keep).await.unwrap();
    assert_eq!(outcome.record_type, MergeRecordType::Contact);
    assert_eq!(outcome.survivor_id, stays);
    let saved_order: Vec<String> = sqlx::query_scalar(
        "SELECT e.email FROM crm_contact_emails e JOIN crm_contacts c ON c.id = e.contact_id
         WHERE e.contact_id = $1 ORDER BY e.email = c.email DESC, e.created_at, e.email",
    )
    .bind(stays)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        saved_order, preview.identifiers,
        "the review lists the addresses as the merge saves them"
    );

    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM crm_contacts WHERE id = ANY($1)")
        .bind(vec![merged, unfiled])
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "the merged contacts are deleted");
    let aliases: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT retired_id, contact_id FROM crm_contact_aliases WHERE contact_id = $1 ORDER BY retired_id",
    )
    .bind(stays)
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut expected = vec![(merged, stays), (unfiled, stays)];
    expected.sort();
    assert_eq!(aliases, expected, "their ids open the contact that stays");

    assert_eq!(
        world.addresses(stays).await,
        [
            "p.lee@mail.example.com",
            "pat.lee@acme.example.com",
            "pat@acme.example.com",
            "pat@home.example.com",
            "shared@acme.example.com",
        ]
        .map(String::from)
    );
    let primary: Option<String> = world
        .scalar("SELECT email FROM crm_contacts WHERE id = $1", stays)
        .await;
    assert_eq!(primary.as_deref(), Some("pat@acme.example.com"));
    let company: Option<Uuid> = world
        .scalar("SELECT company_id FROM crm_contacts WHERE id = $1", stays)
        .await;
    assert_eq!(
        company,
        Some(acme),
        "the contact that stays keeps its company"
    );
    let mut mailboxes: Vec<Uuid> =
        sqlx::query_scalar("SELECT link_id FROM crm_contact_sources WHERE contact_id = $1")
            .bind(stays)
            .fetch_all(&pool)
            .await
            .unwrap();
    mailboxes.sort();
    let mut expected_mailboxes = vec![link_both, link_merged];
    expected_mailboxes.sort();
    assert_eq!(mailboxes, expected_mailboxes, "each mailbox counts it once");
    let (first, last, manual): (
        chrono::DateTime<chrono::Utc>,
        chrono::DateTime<chrono::Utc>,
        bool,
    ) = sqlx::query_as(
        "SELECT first_interaction, last_interaction, manually_created FROM crm_contacts WHERE id = $1",
    )
    .bind(stays)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(first < chrono::Utc::now() - chrono::Duration::days(29));
    assert!(last > chrono::Utc::now() - chrono::Duration::days(2));
    assert!(
        manual,
        "email cleanup must not delete the person kept together"
    );

    let phone_value: Value = sqlx::query_scalar(
        "SELECT values FROM entity_properties WHERE entity_id = $1 AND property_definition_id = $2",
    )
    .bind(stays.to_string())
    .bind(phone)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(phone_value, text("555-0100"), "the survivor's value wins");
    let task_refs: Value = sqlx::query_scalar(
        "SELECT values FROM entity_properties WHERE entity_id = 'task-1' AND property_definition_id = $1",
    )
    .bind(CONTACTS_PROPERTY.parse::<Uuid>().unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        task_refs,
        contact_refs(&[stays]),
        "the reference names it once"
    );
    assert_eq!(
        named_in(&pool, &pipeline).await,
        vec![vec![stays.to_string()], vec![stays.to_string()]],
        "two entries stay two"
    );
    let discussion: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM comms_messages WHERE parent_entity_type = 'crm_contact' AND parent_entity_id = $1",
    )
    .bind(stays.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(discussion, 2);
    let favorite: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM favorite WHERE entity_type = 'crm_contact' AND entity_id = $1",
    )
    .bind(stays.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(favorite, 1);
    let activity: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM activity_events WHERE entity_type = 'crm_contact' AND entity_id = $1 AND action = 'record_merged'",
    )
    .bind(stays.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        activity, 1,
        "the merge is one entry on the contact that stays"
    );

    let (_, rules) = world.active_rules().await;
    assert_eq!(
        rules.include,
        vec![
            EmailInclusionRule::Address {
                address: "pat.lee@acme.example.com".into()
            },
            EmailInclusionRule::Address {
                address: "pat@home.example.com".into()
            },
            EmailInclusionRule::Address {
                address: "shared@acme.example.com".into()
            },
        ],
        "keeping shares the merged contact's addresses, never the survivor"
    );
    // Their history says people were merged, not companies.
    let details: Value = sqlx::query_scalar(
        "SELECT details FROM crm_email_policy_audit WHERE team_id = $1 AND user_id = $2 AND action = 'records_merged'",
    )
    .bind(world.team)
    .bind(SHARER)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(details["record_type"], "contact");
    // The log keeps every changed row by its key, with its value before.
    let log: Vec<(String, String, Value, Value)> = sqlx::query_as(
        "SELECT owner, table_name, row_key, previous FROM crm_merge_changes WHERE merge_id = $1",
    )
    .bind(outcome.merge_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let logged = |table: &str, key: Value| -> Vec<Value> {
        log.iter()
            .filter(|(owner, logged_table, row_key, _)| {
                owner == "crm" && logged_table == table && *row_key == key
            })
            .map(|(_, _, _, previous)| previous.clone())
            .collect()
    };
    for (address, from) in [
        ("p.lee@mail.example.com", unfiled),
        ("pat.lee@acme.example.com", merged),
        ("pat@home.example.com", merged),
    ] {
        let previous = logged(
            "crm_contact_emails",
            json!({ "contact_id": stays, "email": address }),
        );
        assert_eq!(previous.len(), 1, "{address} is logged as moved once");
        assert_eq!(
            previous[0]["contact_id"],
            json!(from),
            "{address} came from its contact"
        );
    }
    assert_eq!(
        logged(
            "crm_contact_emails",
            json!({ "contact_id": merged, "email": "shared@acme.example.com" })
        )
        .len(),
        1,
        "the address the survivor already held is logged as it was"
    );
    assert_eq!(sources_before.len(), 3);
    for (id, contact, link) in &sources_before {
        let previous = logged("crm_contact_sources", json!({ "id": id }));
        assert_eq!(previous.len(), 1, "mailbox source {link} is logged once");
        assert_eq!(previous[0]["contact_id"], json!(contact));
    }
    let survivor_before = logged("crm_contacts", json!({ "id": stays }));
    assert_eq!(survivor_before.len(), 1);
    assert_eq!(survivor_before[0]["first_interaction"], json!(first_before));
    assert_eq!(survivor_before[0]["last_interaction"], json!(last_before));
    assert_eq!(survivor_before[0]["manually_created"], json!(false));
    for (contact, primary) in [
        (merged, json!("pat.lee@acme.example.com")),
        (unfiled, json!("p.lee@mail.example.com")),
    ] {
        let deleted = logged("crm_contacts", json!({ "id": contact }));
        assert_eq!(deleted.len(), 1, "a merged contact is logged as deleted");
        assert_eq!(deleted[0]["email"], primary);
    }
    for retired in [merged, unfiled] {
        assert_eq!(
            logged("crm_contact_aliases", json!({ "retired_id": retired })).len(),
            1
        );
    }
    for (owner, table) in [
        ("properties", "entity_properties"),
        ("properties", "dropped_value"),
        ("databases", "entity_properties"),
        ("messages", "comms_messages"),
        ("favorites", "favorite"),
    ] {
        assert!(
            log.iter().any(|(o, t, _, _)| o == owner && t == table),
            "{owner}.{table} is logged"
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn archived_foreign_and_merged_contacts_are_refused(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world
        .contact(None, Some("Pat"), &["pat@home.example.com"], 1)
        .await;
    let archived = world
        .contact(None, Some("Old Pat"), &["old.pat@home.example.com"], 1)
        .await;
    sqlx::query("UPDATE crm_contacts SET hidden = TRUE WHERE id = $1")
        .bind(archived)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        world
            .merges
            .preview(&world.scope(), &contact_targets(stays, &[archived]), &[])
            .await,
        Err(MergeError::RecordHidden(id)) if id == archived
    ));

    let archived_company = world.company("Gone Inc", true, &["gone.example.com"]).await;
    let under_archived = world
        .contact(Some(archived_company), None, &["pat@gone.example.com"], 1)
        .await;
    sqlx::query("UPDATE crm_companies SET hidden = TRUE WHERE id = $1")
        .bind(archived_company)
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        world
            .merges
            .preview(&world.scope(), &contact_targets(stays, &[under_archived]), &[])
            .await,
        Err(MergeError::RecordHidden(id)) if id == under_archived
    ));

    let other_team = Uuid::now_v7();
    seed_team(&pool, other_team, "macro|other-owner@example.com")
        .await
        .unwrap();
    let foreign = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_contacts (id, team_id, email, first_interaction, last_interaction)
         VALUES ($1, $2, 'pat@other.example.com', now(), now())",
    )
    .bind(foreign)
    .bind(other_team)
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        world
            .merges
            .preview(&world.scope(), &contact_targets(stays, &[foreign]), &[])
            .await,
        Err(MergeError::RecordUnavailable)
    ));

    let twin = world
        .contact(None, Some("Pat"), &["pat.twin@home.example.com"], 1)
        .await;
    world
        .merge(&contact_targets(stays, &[twin]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    let other = world
        .contact(None, Some("Pat"), &["pat.again@home.example.com"], 1)
        .await;
    assert!(matches!(
        world
            .merges
            .preview(&world.scope(), &contact_targets(other, &[twin]), &[])
            .await,
        Err(MergeError::AlreadyMerged { record_id, current_id })
            if record_id == twin && current_id == stays
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_that_stays_without_an_address_takes_the_oldest_it_gains(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.contact(None, Some("Pat"), &[], 1).await;
    let merged = world
        .contact(
            None,
            None,
            &["pat@home.example.com", "pat@mail.example.com"],
            1,
        )
        .await;
    world
        .merge(&contact_targets(stays, &[merged]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    let primary: Option<String> = world
        .scalar("SELECT email FROM crm_contacts WHERE id = $1", stays)
        .await;
    assert_eq!(
        primary.as_deref(),
        Some("pat@home.example.com"),
        "the merged contact's primary was its oldest address"
    );
    assert_eq!(
        world.addresses(stays).await,
        ["pat@home.example.com", "pat@mail.example.com"].map(String::from)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn companies_named_alike_are_named_with_their_domain_in_the_review(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Harbor", true, &["harbor.example.com"]).await;
    let namesake = world
        .company("Harbor", true, &["harbor-old.example.com"])
        .await;
    let preview = world
        .merges
        .preview(&world.scope(), &targets(stays, &[namesake]), &[])
        .await
        .unwrap();
    assert_eq!(
        preview.survivor.label.as_deref(),
        Some("Harbor (harbor.example.com)")
    );
    assert_eq!(
        preview
            .sources
            .iter()
            .map(|source| (source.id, source.label.as_deref()))
            .collect::<Vec<_>>(),
        vec![(namesake, Some("Harbor (harbor-old.example.com)"))]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_kept_without_linkedin_takes_a_merged_persons_and_the_review_shows_the_other(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let stays = world
        .contact(None, Some("Pat"), &["pat@home.example.com"], 1)
        .await;
    let first = world
        .contact(None, Some("Pat"), &["pat2@home.example.com"], 1)
        .await;
    let second = world
        .contact(None, Some("Pat"), &["pat3@home.example.com"], 1)
        .await;
    for (contact, url) in [
        (first, "https://www.linkedin.com/in/pat"),
        (second, "https://www.linkedin.com/in/pat-2"),
    ] {
        sqlx::query("UPDATE crm_contacts SET linkedin_url = $2 WHERE id = $1")
            .bind(contact)
            .bind(url)
            .execute(&pool)
            .await
            .unwrap();
    }
    let merge = contact_targets(stays, &[second, first]);

    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert_eq!(
        preview.linkedin_conflict,
        Some(LinkedinConflict {
            kept: "https://www.linkedin.com/in/pat".into(),
            dropped: vec![DroppedLinkedin {
                record_id: second,
                url: "https://www.linkedin.com/in/pat-2".into(),
            }],
        })
    );

    let command = reviewed_command(&world, &merge).await;
    sqlx::query("UPDATE crm_contacts SET linkedin_url = NULL WHERE id = $1")
        .bind(first)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        matches!(
            world.merges.commit(&world.scope(), &command).await,
            Err(MergeError::PreviewStale)
        ),
        "a link changed after the review is not merged as it was shown"
    );

    sqlx::query(
        "UPDATE crm_contacts SET linkedin_url = 'https://www.linkedin.com/in/pat' WHERE id = $1",
    )
    .bind(first)
    .execute(&pool)
    .await
    .unwrap();
    world.merge(&merge, SharingRulesChoice::Keep).await.unwrap();
    let kept: Option<String> = world
        .scalar("SELECT linkedin_url FROM crm_contacts WHERE id = $1", stays)
        .await;
    assert_eq!(kept.as_deref(), Some("https://www.linkedin.com/in/pat"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_kept_without_a_role_takes_a_merged_persons_and_the_review_shows_the_other(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let stays = world
        .contact(None, Some("Pat"), &["pat@home.example.com"], 1)
        .await;
    let first = world
        .contact(None, Some("Pat"), &["pat2@home.example.com"], 1)
        .await;
    let second = world
        .contact(None, Some("Pat"), &["pat3@home.example.com"], 1)
        .await;
    for (contact, role) in [(first, "Owner"), (second, "Head of Sales")] {
        sqlx::query("UPDATE crm_contacts SET role = $2 WHERE id = $1")
            .bind(contact)
            .bind(role)
            .execute(&pool)
            .await
            .unwrap();
    }
    let merge = contact_targets(stays, &[second, first]);

    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert_eq!(
        preview.role_conflict,
        Some(RoleConflict {
            kept: "Owner".into(),
            dropped: vec![DroppedRole {
                record_id: second,
                role: "Head of Sales".into(),
            }],
        })
    );

    let command = reviewed_command(&world, &merge).await;
    sqlx::query("UPDATE crm_contacts SET role = 'Founder' WHERE id = $1")
        .bind(first)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        matches!(
            world.merges.commit(&world.scope(), &command).await,
            Err(MergeError::PreviewStale)
        ),
        "a role changed after the review is not merged as it was shown"
    );

    sqlx::query("UPDATE crm_contacts SET role = 'Owner' WHERE id = $1")
        .bind(first)
        .execute(&pool)
        .await
        .unwrap();
    world.merge(&merge, SharingRulesChoice::Keep).await.unwrap();
    let kept: Option<String> = world
        .scalar("SELECT role FROM crm_contacts WHERE id = $1", stays)
        .await;
    assert_eq!(kept.as_deref(), Some("Owner"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn people_named_alike_are_named_with_their_address_in_the_review_and_activity(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world
        .contact(None, Some("Robin Okafor"), &["robin@harbor.example.com"], 1)
        .await;
    let namesake = world
        .contact(
            None,
            Some("Robin Okafor"),
            &["r.okafor@mail.example.com"],
            1,
        )
        .await;
    let other = world
        .contact(None, Some("Rob O."), &["rob@home.example.com"], 1)
        .await;
    let preview = world
        .merges
        .preview(
            &world.scope(),
            &contact_targets(stays, &[namesake, other]),
            &[],
        )
        .await
        .unwrap();
    assert_eq!(
        preview.survivor.label.as_deref(),
        Some("Robin Okafor (robin@harbor.example.com)"),
        "the review names the Robin Okafor kept by address too"
    );
    let mut labels: Vec<(Uuid, Option<String>)> = preview
        .sources
        .iter()
        .map(|source| (source.id, source.label.clone()))
        .collect();
    labels.sort();
    let mut expected_labels = vec![
        (
            namesake,
            Some("Robin Okafor (r.okafor@mail.example.com)".to_owned()),
        ),
        (other, None),
    ];
    expected_labels.sort();
    assert_eq!(labels, expected_labels, "a name of its own needs no label");
    world
        .merge(
            &contact_targets(stays, &[namesake, other]),
            SharingRulesChoice::Keep,
        )
        .await
        .unwrap();
    let payload: Value = world
        .scalar(
            "SELECT action_payload FROM activity_events WHERE entity_type = 'crm_contact' AND entity_id = $1::text AND action = 'record_merged'",
            stays,
        )
        .await;
    let mut names: Vec<(String, String)> = payload["merged"]
        .as_array()
        .unwrap()
        .iter()
        .map(|merged| {
            (
                merged["id"].as_str().unwrap().to_owned(),
                merged["name"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    names.sort();
    let mut expected = vec![
        (
            namesake.to_string(),
            "Robin Okafor (r.okafor@mail.example.com)".to_owned(),
        ),
        (other.to_string(), "Rob O.".to_owned()),
    ];
    expected.sort();
    assert_eq!(
        names, expected,
        "the entry on Robin Okafor tells the Robin Okafor merged in apart by address"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn merging_the_contact_that_stays_again_points_every_old_id_at_the_last_one(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let first = world
        .contact(None, Some("Pat"), &["a@home.example.com"], 1)
        .await;
    let second = world
        .contact(None, Some("Pat"), &["b@home.example.com"], 1)
        .await;
    let last = world
        .contact(None, Some("Pat"), &["c@home.example.com"], 1)
        .await;
    world
        .merge(&contact_targets(second, &[first]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    world
        .merge(&contact_targets(last, &[second]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    let aliases: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT retired_id, contact_id FROM crm_contact_aliases WHERE retired_id = ANY($1) ORDER BY retired_id",
    )
    .bind(vec![first, second])
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(aliases, vec![(first, last), (second, last)]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_contact_merge_retry_returns_the_first_result_and_a_changed_review_is_refused(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let stays = world
        .contact(None, Some("Pat"), &["pat@home.example.com"], 1)
        .await;
    let merged = world
        .contact(None, Some("Pat"), &["pat2@home.example.com"], 1)
        .await;
    let merge = contact_targets(stays, &[merged]);
    let command = reviewed_command(&world, &merge).await;
    let first = world.merges.commit(&world.scope(), &command).await.unwrap();
    let again = world.merges.commit(&world.scope(), &command).await.unwrap();
    assert!(again.replayed);
    assert_eq!(again.outcome, first.outcome);

    let later = world
        .contact(None, Some("Pat"), &["pat3@home.example.com"], 1)
        .await;
    let stale = reviewed_command(&world, &contact_targets(stays, &[later])).await;
    sqlx::query(
        "INSERT INTO crm_contact_emails (contact_id, email) VALUES ($1, 'pat4@home.example.com')",
    )
    .bind(later)
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        world.merges.commit(&world.scope(), &stale).await,
        Err(MergeError::PreviewStale)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stopping_sharing_removes_a_contact_rule_without_pointing_it_at_the_survivor(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world
        .contact(None, Some("Pat"), &["pat@home.example.com"], 1)
        .await;
    let merged = world
        .contact(None, Some("Pat"), &["pat2@home.example.com"], 1)
        .await;
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![
                EmailInclusionRule::Contact { contact_id: merged },
                EmailInclusionRule::Domain {
                    domain: "partner.example.net".into(),
                },
            ],
        })
        .await;
    world
        .merge(&contact_targets(stays, &[merged]), SharingRulesChoice::Stop)
        .await
        .unwrap();
    let (_, rules) = world.active_rules().await;
    assert_eq!(
        rules.include,
        vec![EmailInclusionRule::Domain {
            domain: "partner.example.net".into()
        }]
    );
}

impl World {
    /// A mention of the owner in a record's Discussion, as ingress files it:
    /// under the record, on the notification and the owner's copy.
    async fn mention(&self, entity_type: &str, record: Uuid) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO notification (id, notification_event_type, event_item_id, event_item_type, service_sender)
             VALUES ($1, 'crm_discussion', $2, $3, 'test')",
        )
        .bind(id)
        .bind(record.to_string())
        .bind(entity_type)
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO user_notification (user_id, notification_id, event_item_type, event_item_id, notification_event_type)
             VALUES ($1, $2, $3, $4, 'crm_discussion')",
        )
        .bind(OWNER)
        .bind(id)
        .bind(entity_type)
        .bind(record.to_string())
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    /// The record a notification is filed under, its owner's copy, and what
    /// merges logged each was filed under before, by table.
    async fn filed(&self, notification: Uuid) -> (String, String, Vec<(String, Value)>) {
        let entity: String =
            sqlx::query_scalar("SELECT event_item_id FROM notification WHERE id = $1")
                .bind(notification)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        let copy: String = sqlx::query_scalar(
            "SELECT event_item_id FROM user_notification WHERE notification_id = $1",
        )
        .bind(notification)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let logged: Vec<(String, Value)> = sqlx::query_as(
            "SELECT table_name, previous FROM crm_merge_changes
             WHERE owner = 'notifications'
             AND (row_key->>'id' = $1 OR row_key->>'notification_id' = $1)
             ORDER BY merge_id, seq",
        )
        .bind(notification.to_string())
        .fetch_all(&self.pool)
        .await
        .unwrap();
        (entity, copy, logged)
    }

    /// Delivers a Discussion mention of `record` through `pool` as notification
    /// ingress does, and returns its id and the record its delivered rows name.
    async fn deliver(
        &self,
        pool: &PgPool,
        entity_type: EntityType,
        record: Uuid,
    ) -> Result<(Uuid, Vec<String>), rootcause::Report> {
        let id = Uuid::now_v7();
        let message = Uuid::now_v7();
        let request = SendNotificationRequestBuilder {
            notification_entity: entity_type.with_entity_string(record.to_string()),
            secondary_notification_entity: None,
            notification: TaggedContent::new(CrmDiscussionMetadata {
                record_name: "Record".to_string(),
                reason: CrmDiscussionReason::Mention,
                message_id: message,
                thread_id: message,
                text: "A mention".to_string(),
                sender_display_name: None,
                sender_profile_picture_url: None,
            }),
            sender_id: None,
            recipient_ids: HashSet::from([MacroUserIdStr::parse_from_str(OWNER)
                .unwrap()
                .into_owned()]),
        };
        let rows = pool
            .create_notification(request, id, "test", None)
            .await?
            .unwrap_or_default();
        Ok((
            id,
            rows.into_iter()
                .map(|row| row.entity.entity_id.into_owned())
                .collect(),
        ))
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_merged_companys_notifications_are_filed_under_the_one_that_stays(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let on_merged = world.mention("crm_company", merged).await;
    let on_stays = world.mention("crm_company", stays).await;

    world
        .merge(&targets(stays, &[merged]), SharingRulesChoice::Keep)
        .await
        .unwrap();

    let before = json!({ "event_item_id": merged.to_string() });
    assert_eq!(
        world.filed(on_merged).await,
        (
            stays.to_string(),
            stays.to_string(),
            vec![
                ("user_notification".to_string(), before.clone()),
                ("notification".to_string(), before),
            ]
        )
    );
    assert_eq!(
        world.filed(on_stays).await,
        (stays.to_string(), stays.to_string(), vec![])
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_merged_contacts_notifications_follow_it_to_the_last_one_it_went_into(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let first = world
        .contact(None, Some("Pat"), &["a@home.example.com"], 1)
        .await;
    let second = world
        .contact(None, Some("Pat"), &["b@home.example.com"], 1)
        .await;
    let last = world
        .contact(None, Some("Pat"), &["c@home.example.com"], 1)
        .await;
    let on_first = world.mention("crm_contact", first).await;

    world
        .merge(&contact_targets(second, &[first]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    world
        .merge(&contact_targets(last, &[second]), SharingRulesChoice::Keep)
        .await
        .unwrap();

    let from_first = json!({ "event_item_id": first.to_string() });
    let from_second = json!({ "event_item_id": second.to_string() });
    assert_eq!(
        world.filed(on_first).await,
        (
            last.to_string(),
            last.to_string(),
            vec![
                ("user_notification".to_string(), from_first.clone()),
                ("notification".to_string(), from_first),
                ("user_notification".to_string(), from_second.clone()),
                ("notification".to_string(), from_second),
            ]
        )
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_mention_delivered_after_its_record_merged_is_filed_under_the_one_that_stays(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let kept = world
        .contact(None, Some("Pat"), &["a@home.example.com"], 1)
        .await;
    let gone = world
        .contact(None, Some("Pat"), &["b@home.example.com"], 1)
        .await;
    world
        .merge(&targets(stays, &[merged]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    world
        .merge(&contact_targets(kept, &[gone]), SharingRulesChoice::Keep)
        .await
        .unwrap();

    for (entity_type, retired, survivor) in [
        (EntityType::CrmCompany, merged, stays),
        (EntityType::CrmContact, gone, kept),
    ] {
        let (id, delivered) = world.deliver(&pool, entity_type, retired).await.unwrap();
        assert_eq!(delivered, vec![survivor.to_string()]);
        assert_eq!(
            world.filed(id).await,
            (survivor.to_string(), survivor.to_string(), vec![])
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_mention_delivered_while_a_merge_holds_its_record_waits_for_the_merge(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let record = world.company("Merged", true, &["merged.example.com"]).await;
    let mut merge = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM crm_companies WHERE id = $1 FOR UPDATE")
        .bind(record)
        .execute(&mut *merge)
        .await
        .unwrap();
    let impatient = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(
            pool.connect_options()
                .as_ref()
                .clone()
                .options([("lock_timeout", "200ms")]),
        )
        .await
        .unwrap();

    let waited = world
        .deliver(&impatient, EntityType::CrmCompany, record)
        .await
        .unwrap_err();
    assert!(format!("{waited:?}").contains("lock timeout"), "{waited:?}");

    merge.rollback().await.unwrap();
    let (_, delivered) = world
        .deliver(&impatient, EntityType::CrmCompany, record)
        .await
        .unwrap();
    assert_eq!(delivered, vec![record.to_string()]);
}

/// Each group's people merge as the review listed it, keeping its `keep`.
fn people_of(preview: &MergePreview, sharing_rules: SharingRulesChoice) -> Vec<PeopleMergeChoice> {
    preview
        .people_merges
        .iter()
        .flat_map(|merges| merges.groups.iter())
        .map(|group| PeopleMergeChoice {
            targets: MergeTargets::new(
                MergeRecordType::Contact,
                group.keep,
                group
                    .people
                    .iter()
                    .map(|person| person.contact_id)
                    .filter(|id| *id != group.keep),
            )
            .unwrap(),
            sharing_rules,
        })
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn people_sharing_an_address_merge_with_their_companies_when_the_commit_names_them(
    pool: PgPool,
) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let kept = world.person(stays, "pat@shared.example.com", false).await;
    let twin = world.person(merged, "pat@shared.example.com", false).await;
    // An address on a domain neither company has: its lock is taken with
    // the companies' before any record.
    sqlx::query("INSERT INTO crm_contact_emails (contact_id, email) VALUES ($1, $2)")
        .bind(twin)
        .bind("pat@elsewhere.example.com")
        .execute(&world.pool)
        .await
        .unwrap();
    let other = world.person(merged, "lee@merged.example.com", false).await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert!(
        matches!(preview.blocked, Some(MergeBlock::SameAddressPeople { .. })),
        "a client that can't merge the people still sees the block"
    );
    let merges = preview.people_merges.clone().expect("the group is offered");
    assert_eq!(merges.groups.len(), 1);
    assert_eq!(merges.max_groups, 50);
    let group = &merges.groups[0];
    assert_eq!(group.addresses, vec!["pat@shared.example.com"]);
    assert_eq!(group.keep, kept, "the person under the company that stays");
    assert!(group.blocked.is_none());
    let review = group.review.clone().unwrap();
    assert_eq!(review.survivor.id, kept);
    assert_eq!(
        review
            .sources
            .iter()
            .map(|source| source.id)
            .collect::<Vec<_>>(),
        vec![twin]
    );
    assert_eq!(
        review.identifiers,
        vec!["pat@shared.example.com", "pat@elsewhere.example.com"]
    );
    assert_eq!(
        preview.moves.contacts, 1,
        "only the person not merged into another moves"
    );

    // A commit naming no people is refused, as it always was.
    let command = MergeCommand {
        targets: merge.clone(),
        revision: preview.revision.clone(),
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: Vec::new(),
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &command).await,
        Err(MergeError::Conflict(MergeBlock::SameAddressPeople { .. }))
    ));

    let command = MergeCommand {
        request_key: Uuid::now_v7(),
        people: people_of(&preview, SharingRulesChoice::Keep),
        ..command
    };
    let committed = world.merges.commit(&world.scope(), &command).await.unwrap();
    let [people_merge] = committed.outcome.people_merges.as_slice() else {
        panic!(
            "one people merge, got {:?}",
            committed.outcome.people_merges
        );
    };
    assert_eq!(people_merge.survivor_id, kept);
    assert_eq!(people_merge.merged_ids, vec![twin]);

    let left: i64 = world
        .scalar("SELECT count(*) FROM crm_contacts WHERE id = $1", twin)
        .await;
    assert_eq!(left, 0);
    for person in [kept, other] {
        let company: Uuid = world
            .scalar("SELECT company_id FROM crm_contacts WHERE id = $1", person)
            .await;
        assert_eq!(company, stays);
    }
    let addresses: Vec<String> = sqlx::query_scalar(
        "SELECT email FROM crm_contact_emails WHERE contact_id = $1 ORDER BY email",
    )
    .bind(kept)
    .fetch_all(&world.pool)
    .await
    .unwrap();
    assert_eq!(
        addresses,
        vec!["pat@elsewhere.example.com", "pat@shared.example.com"]
    );
    let alias: Uuid = world
        .scalar(
            "SELECT contact_id FROM crm_contact_aliases WHERE retired_id = $1",
            twin,
        )
        .await;
    assert_eq!(alias, kept);

    // The people merge has its own log entry, changes, key and activity.
    let (record_type, survivor, key): (String, Uuid, Uuid) = sqlx::query_as(
        "SELECT record_type, survivor_id, request_key FROM crm_merges WHERE id = $1",
    )
    .bind(people_merge.merge_id)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!((record_type.as_str(), survivor), ("contact", kept));
    assert_eq!(key, Uuid::new_v5(&command.request_key, kept.as_bytes()));
    let changes: i64 = world
        .scalar(
            "SELECT count(*) FROM crm_merge_changes WHERE merge_id = $1",
            people_merge.merge_id,
        )
        .await;
    assert!(changes > 0);
    let merged_activity: i64 =
        sqlx::query_scalar("SELECT count(*) FROM activity_events WHERE entity_id::text = $1")
            .bind(kept.to_string())
            .fetch_one(&world.pool)
            .await
            .unwrap();
    assert_eq!(merged_activity, 1, "the person kept records the merge");

    // A retry gets the same merges back; the key can't name other people.
    let again = world.merges.commit(&world.scope(), &command).await.unwrap();
    assert!(again.replayed);
    assert_eq!(again.outcome.merge_id, committed.outcome.merge_id);
    assert_eq!(again.outcome.people_merges, committed.outcome.people_merges);
    let reused = MergeCommand {
        people: Vec::new(),
        ..command.clone()
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &reused).await,
        Err(MergeError::RequestReused)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_groups_review_shows_the_linkedin_profile_its_people_merge_drops(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let first = world.person(stays, "pat@shared.example.com", false).await;
    let second = world.person(merged, "pat@shared.example.com", false).await;
    for (contact, url) in [
        (first, "https://www.linkedin.com/in/pat"),
        (second, "https://www.linkedin.com/in/pat-2"),
    ] {
        sqlx::query("UPDATE crm_contacts SET linkedin_url = $2 WHERE id = $1")
            .bind(contact)
            .bind(url)
            .execute(&pool)
            .await
            .unwrap();
    }

    let preview = world
        .merges
        .preview(&world.scope(), &targets(stays, &[merged]), &[first])
        .await
        .unwrap();
    let group = &preview.people_merges.as_ref().unwrap().groups[0];
    assert_eq!(
        group.review.as_ref().unwrap().linkedin_conflict,
        Some(LinkedinConflict {
            kept: "https://www.linkedin.com/in/pat".into(),
            dropped: vec![DroppedLinkedin {
                record_id: second,
                url: "https://www.linkedin.com/in/pat-2".into(),
            }],
        })
    );
    assert_eq!(
        preview.linkedin_conflict, None,
        "a company merge has no profile of its own"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn whom_each_group_keeps_is_chosen_in_the_review(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let first = world.person(stays, "pat@shared.example.com", false).await;
    let second = world.person(merged, "pat@shared.example.com", false).await;

    let merge = targets(stays, &[merged]);
    let default = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let chosen = world
        .merges
        .preview(&world.scope(), &merge, &[second])
        .await
        .unwrap();
    let group = &chosen.people_merges.as_ref().unwrap().groups[0];
    assert_eq!(group.keep, second);
    assert_eq!(group.review.as_ref().unwrap().survivor.id, second);
    assert_ne!(
        chosen.revision, default.revision,
        "the revision binds whom each group keeps"
    );

    // Keeping someone other than the confirmed review kept is stale.
    let stale = MergeCommand {
        targets: merge.clone(),
        revision: default.revision.clone(),
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: people_of(&chosen, SharingRulesChoice::Keep),
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &stale).await,
        Err(MergeError::PreviewStale)
    ));

    // Confirming that review without its people says they share an address,
    // not that the review changed.
    let unnamed = MergeCommand {
        targets: merge.clone(),
        revision: chosen.revision.clone(),
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: Vec::new(),
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &unnamed).await,
        Err(MergeError::Conflict(MergeBlock::SameAddressPeople { .. }))
    ));

    let command = MergeCommand {
        revision: chosen.revision.clone(),
        request_key: Uuid::now_v7(),
        ..stale
    };
    world.merges.commit(&world.scope(), &command).await.unwrap();
    let company: Uuid = world
        .scalar("SELECT company_id FROM crm_contacts WHERE id = $1", second)
        .await;
    assert_eq!(company, stays, "the person kept moves with their company");
    let left: i64 = world
        .scalar("SELECT count(*) FROM crm_contacts WHERE id = $1", first)
        .await;
    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_commit_must_name_exactly_the_reviews_groups(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let kept = world.person(stays, "pat@shared.example.com", false).await;
    world.person(merged, "pat@shared.example.com", false).await;
    let unrelated = world.person(merged, "lee@merged.example.com", false).await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let wrong = MergeCommand {
        targets: merge.clone(),
        revision: preview.revision.clone(),
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: vec![PeopleMergeChoice {
            targets: contact_targets(kept, &[unrelated]),
            sharing_rules: SharingRulesChoice::Keep,
        }],
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &wrong).await,
        Err(MergeError::PreviewStale)
    ));

    // People named where nobody shares an address are a different review.
    let quiet = world.company("Quiet", true, &["quiet.example.com"]).await;
    let plain = targets(stays, &[quiet]);
    let plain_preview = world
        .merges
        .preview(&world.scope(), &plain, &[])
        .await
        .unwrap();
    assert!(plain_preview.people_merges.is_none());
    let named = MergeCommand {
        targets: plain,
        revision: plain_preview.revision,
        ..wrong
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &named).await,
        Err(MergeError::PreviewStale)
    ));
    let left: i64 = world
        .scalar("SELECT count(*) FROM crm_contacts WHERE id = $1", unrelated)
        .await;
    assert_eq!(left, 1, "nothing is written");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_group_with_an_archived_person_keeps_the_block(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    let kept = world.person(stays, "pat@shared.example.com", false).await;
    let archived = world.person(merged, "pat@shared.example.com", true).await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let group = &preview.people_merges.as_ref().unwrap().groups[0];
    assert_eq!(group.keep, kept);
    assert_eq!(
        group.blocked,
        Some(PeopleGroupBlock::ArchivedPeople {
            contact_ids: vec![archived]
        })
    );
    assert!(group.review.is_none());
    let command = MergeCommand {
        targets: merge,
        revision: preview.revision.clone(),
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: vec![PeopleMergeChoice {
            targets: contact_targets(kept, &[archived]),
            sharing_rules: SharingRulesChoice::Keep,
        }],
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &command).await,
        Err(MergeError::Conflict(MergeBlock::SameAddressPeople { .. }))
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_teammates_rules_naming_a_company_and_a_person_both_change(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    world.person(stays, "pat@shared.example.com", false).await;
    let twin = world.person(merged, "pat@shared.example.com", false).await;
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: vec![
                EmailInclusionRule::Company { company_id: merged },
                EmailInclusionRule::Contact { contact_id: twin },
            ],
        })
        .await;
    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let committed = world
        .merges
        .commit(
            &world.scope(),
            &MergeCommand {
                targets: merge,
                revision: preview.revision.clone(),
                request_key: Uuid::now_v7(),
                sharing_rules: SharingRulesChoice::Keep,
                people: people_of(&preview, SharingRulesChoice::Keep),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        committed.sharing_owners,
        vec![
            SharingOwner {
                user_id: SHARER.to_string(),
                record_type: MergeRecordType::Contact,
            },
            SharingOwner {
                user_id: SHARER.to_string(),
                record_type: MergeRecordType::Company,
            },
        ]
    );
    // Each rewrite starts from the one before, so neither is lost.
    let (_, rules) = world.active_rules().await;
    let mut want = vec![
        EmailInclusionRule::Address {
            address: "pat@shared.example.com".into(),
        },
        EmailInclusionRule::Domain {
            domain: "merged.example.com".into(),
        },
    ];
    want.sort();
    assert_eq!(rules.include, want);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_one_group_rewrites_and_a_later_group_deletes_is_not_reported(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    // Groups merge in the order of their first person: Pat's, then Lee's.
    let pat = world.person(stays, "pat@shared.example.com", false).await;
    let pat_twin = world.person(merged, "pat@shared.example.com", false).await;
    let lee = world.person(stays, "lee@shared.example.com", false).await;
    let lee_twin = world.person(merged, "lee@shared.example.com", false).await;
    let manager = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO property_definitions (id, display_name, data_type, is_multi_select, specific_entity_type, team_id)
         VALUES ($1, 'Manager', 'ENTITY', true, 'CONTACT', $2)",
    )
    .bind(manager)
    .bind(world.team)
    .execute(&world.pool)
    .await
    .unwrap();
    world
        .value(&lee.to_string(), "CONTACT", manager, contact_refs(&[pat]))
        .await;
    // Pat's merge points this at Pat; Lee's then deletes it, since Lee keeps
    // a manager of their own.
    let rewritten = world
        .value(
            &lee_twin.to_string(),
            "CONTACT",
            manager,
            contact_refs(&[pat_twin]),
        )
        .await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let committed = world
        .merges
        .commit(
            &world.scope(),
            &MergeCommand {
                targets: merge,
                revision: preview.revision.clone(),
                request_key: Uuid::now_v7(),
                sharing_rules: SharingRulesChoice::Keep,
                people: people_of(&preview, SharingRulesChoice::Keep),
            },
        )
        .await
        .unwrap();
    let [first, _] = committed.outcome.people_merges.as_slice() else {
        panic!(
            "two people merges, got {:?}",
            committed.outcome.people_merges
        );
    };
    assert_eq!(first.survivor_id, pat);
    let first_logged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM crm_merge_changes
         WHERE merge_id = $1 AND row_key = jsonb_build_object('id', $2::text)",
    )
    .bind(first.merge_id)
    .bind(rewritten)
    .fetch_one(&world.pool)
    .await
    .unwrap();
    assert_eq!(first_logged, 1, "Pat's merge rewrote the row");
    let left: i64 = world
        .scalar(
            "SELECT count(*) FROM entity_properties WHERE id = $1",
            rewritten,
        )
        .await;
    assert_eq!(left, 0, "Lee's merge deleted it");

    let reported: Vec<Uuid> = committed
        .changed_properties
        .iter()
        .map(|change| change.entity_property_id)
        .collect();
    assert!(
        !reported.contains(&rewritten),
        "no update for a row the commit deleted: {reported:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_one_group_rewrites_and_a_later_group_moves_is_reported_on_the_one_kept(
    pool: PgPool,
) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    // Groups merge in the order of their first person: Pat's, then Lee's.
    let pat = world.person(stays, "pat@shared.example.com", false).await;
    let pat_twin = world.person(merged, "pat@shared.example.com", false).await;
    let lee = world.person(stays, "lee@shared.example.com", false).await;
    let lee_twin = world.person(merged, "lee@shared.example.com", false).await;
    let manager = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO property_definitions (id, display_name, data_type, is_multi_select, specific_entity_type, team_id)
         VALUES ($1, 'Manager', 'ENTITY', true, 'CONTACT', $2)",
    )
    .bind(manager)
    .bind(world.team)
    .execute(&world.pool)
    .await
    .unwrap();
    // Pat's merge points this at Pat; Lee's then moves it to Lee, who has no
    // manager of their own.
    let moved = world
        .value(
            &lee_twin.to_string(),
            "CONTACT",
            manager,
            contact_refs(&[pat_twin]),
        )
        .await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let committed = world
        .merges
        .commit(
            &world.scope(),
            &MergeCommand {
                targets: merge,
                revision: preview.revision.clone(),
                request_key: Uuid::now_v7(),
                sharing_rules: SharingRulesChoice::Keep,
                people: people_of(&preview, SharingRulesChoice::Keep),
            },
        )
        .await
        .unwrap();
    let owner: String = world
        .scalar(
            "SELECT entity_id FROM entity_properties WHERE id = $1",
            moved,
        )
        .await;
    assert_eq!(owner, lee.to_string(), "Lee's merge moved the row to Lee");

    let reported: Vec<(Uuid, &str)> = committed
        .changed_properties
        .iter()
        .map(|change| (change.entity_property_id, change.entity_id.as_str()))
        .collect();
    let lee_id = lee.to_string();
    assert!(
        reported.contains(&(moved, lee_id.as_str())),
        "an update for the row on Lee: {reported:?}"
    );
    assert!(
        reported
            .iter()
            .all(|(_, entity)| *entity != lee_twin.to_string()),
        "no update naming someone merged away: {reported:?}"
    );
    let pat_id = pat.to_string();
    let value = committed
        .changed_properties
        .iter()
        .find(|change| change.entity_property_id == moved)
        .and_then(|change| serde_json::to_value(&change.value).ok())
        .unwrap_or_default();
    assert!(
        value.to_string().contains(&pat_id),
        "the update carries the rewritten value: {value}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_two_groups_rewrite_is_reported_once_with_its_final_value(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    // Groups merge in the order of their first person: Pat's, then Lee's.
    let pat = world.person(stays, "pat@shared.example.com", false).await;
    let pat_twin = world.person(merged, "pat@shared.example.com", false).await;
    let lee = world.person(stays, "lee@shared.example.com", false).await;
    let lee_twin = world.person(merged, "lee@shared.example.com", false).await;
    let sam = world.person(stays, "sam@stays.example.com", false).await;
    let manager = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO property_definitions (id, display_name, data_type, is_multi_select, specific_entity_type, team_id)
         VALUES ($1, 'Manager', 'ENTITY', true, 'CONTACT', $2)",
    )
    .bind(manager)
    .bind(world.team)
    .execute(&world.pool)
    .await
    .unwrap();
    // Pat's merge points this at Pat, then Lee's points it at Lee too.
    let both = world
        .value(
            &sam.to_string(),
            "CONTACT",
            manager,
            contact_refs(&[pat_twin, lee_twin]),
        )
        .await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let committed = world
        .merges
        .commit(
            &world.scope(),
            &MergeCommand {
                targets: merge,
                revision: preview.revision.clone(),
                request_key: Uuid::now_v7(),
                sharing_rules: SharingRulesChoice::Keep,
                people: people_of(&preview, SharingRulesChoice::Keep),
            },
        )
        .await
        .unwrap();

    let reports: Vec<_> = committed
        .changed_properties
        .iter()
        .filter(|change| change.entity_property_id == both)
        .collect();
    let [report] = reports.as_slice() else {
        panic!("one update for the row both groups rewrote: {reports:?}");
    };
    let value = serde_json::to_value(&report.value)
        .unwrap_or_default()
        .to_string();
    assert!(
        value.contains(&pat.to_string()) && value.contains(&lee.to_string()),
        "the update carries the final value: {value}"
    );
    assert!(
        !value.contains(&pat_twin.to_string()) && !value.contains(&lee_twin.to_string()),
        "the update names no one merged away: {value}"
    );
    let previous = serde_json::to_value(&report.previous_value)
        .unwrap_or_default()
        .to_string();
    assert!(
        previous.contains(&pat_twin.to_string()) && previous.contains(&lee_twin.to_string()),
        "the update's previous value is the one before the commit: {previous}"
    );
}

/// Pairs of people, one under each company, each pair sharing its own
/// address.
async fn shared_pairs(world: &World, stays: Uuid, merged: Uuid, pairs: usize) {
    for n in 0..pairs {
        let address = format!("p{n}@shared.example.com");
        world.person(stays, &address, false).await;
        world.person(merged, &address, false).await;
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn more_groups_than_one_merge_takes_are_counted_not_reviewed(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    shared_pairs(&world, stays, merged, MAX_PEOPLE_MERGES + 1).await;

    let merge = targets(stays, &[merged]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let merges = preview.people_merges.clone().unwrap();
    assert_eq!(merges.too_many_groups, Some(51));
    assert!(merges.groups.is_empty());
    assert!(matches!(
        preview.blocked,
        Some(MergeBlock::SameAddressPeople { .. })
    ));

    // The commit is refused before taking the groups' domain locks.
    let command = MergeCommand {
        targets: merge,
        revision: preview.revision.clone(),
        request_key: Uuid::now_v7(),
        sharing_rules: SharingRulesChoice::Keep,
        people: Vec::new(),
    };
    assert!(matches!(
        world.merges.commit(&world.scope(), &command).await,
        Err(MergeError::Conflict(MergeBlock::SameAddressPeople { .. }))
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_merge_at_the_group_cap_commits_in_one_transaction(pool: PgPool) {
    let world = World::new(pool).await;
    let stays = world.company("Stays", true, &["stays.example.com"]).await;
    let merged = world.company("Merged", true, &["merged.example.com"]).await;
    shared_pairs(&world, stays, merged, MAX_PEOPLE_MERGES).await;

    let merge = targets(stays, &[merged]);
    let started = std::time::Instant::now();
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    let reviewed = started.elapsed();
    let people = people_of(&preview, SharingRulesChoice::Keep);
    assert_eq!(people.len(), MAX_PEOPLE_MERGES);
    let started = std::time::Instant::now();
    let committed = world
        .merges
        .commit(
            &world.scope(),
            &MergeCommand {
                targets: merge,
                revision: preview.revision.clone(),
                request_key: Uuid::now_v7(),
                sharing_rules: SharingRulesChoice::Keep,
                people,
            },
        )
        .await
        .unwrap();
    let elapsed = started.elapsed();
    eprintln!("{MAX_PEOPLE_MERGES} groups: review {reviewed:?}, commit {elapsed:?}");
    assert_eq!(committed.outcome.people_merges.len(), MAX_PEOPLE_MERGES);
    let people: i64 = world
        .scalar(
            "SELECT count(*) FROM crm_contacts WHERE company_id = $1",
            stays,
        )
        .await;
    assert_eq!(people, 50);
    assert!(
        elapsed < std::time::Duration::from_secs(30),
        "well inside the commit's 60-second statement timeout"
    );
}

/// The agent tools over the merge service and this test's database.
#[cfg(feature = "ai_tools")]
mod tools {
    use ai_toolset::{AsyncTool, RequestContext, ServiceContext};

    use super::*;
    use crm_core::record_merge::service::{MergeGate, RecordMergeService};
    use crm_inbound::toolset::merge::{
        MergeRecords, MergeToolContext, PreviewMerge, ToolMergeRecordType, ToolPeopleMerge,
        ToolSharingRules,
    };

    #[derive(Debug)]
    struct On;

    #[async_trait::async_trait]
    impl MergeGate for On {
        async fn enabled_for(&self, _: MacroUserIdStr<'_>) -> Result<bool, MergeError> {
            Ok(true)
        }
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn an_agent_merges_companies_and_people_who_share_an_address_with_the_tools(
        pool: PgPool,
    ) {
        let world = World::new(pool.clone()).await;
        let stays = world.company("Stays", true, &["stays.example.com"]).await;
        let merged = world.company("Merged", true, &["merged.example.com"]).await;
        let kept = world.person(stays, "pat@shared.example.com", false).await;
        let twin = world.person(merged, "pat@shared.example.com", false).await;

        let access = Arc::new(Access::new(PgAccessRepository::new(pool.clone())));
        let databases = Arc::new(build_service(
            pool.clone(),
            access.clone(),
            NoOpTableEventPublisher,
            NoopMacroEventBroker,
        ));
        let context = MergeToolContext {
            merges: Arc::new(
                RecordMergeService::new(PgRecordMergeRepository::new(pool.clone(), databases))
                    .with_gate(Arc::new(On)),
            ),
            entity_access_service: access,
        };
        let request = RequestContext::new(user(OWNER));

        let reviewed = PreviewMerge {
            record_type: ToolMergeRecordType::Company,
            survivor_id: stays,
            source_ids: vec![merged],
            keep_people: Vec::new(),
        }
        .call(ServiceContext(context.clone()), request.clone())
        .await
        .unwrap();
        assert_eq!(reviewed.review["blocked"]["kind"], "same_address_people");
        // The agent builds one people merge per group from the review.
        let people: Vec<ToolPeopleMerge> = reviewed.review["peopleMerges"]["groups"]
            .as_array()
            .expect("the review lists the groups")
            .iter()
            .map(|group| {
                let keep: Uuid = group["keep"].as_str().unwrap().parse().unwrap();
                ToolPeopleMerge {
                    survivor_id: keep,
                    source_ids: group["people"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|person| person["contactId"].as_str().unwrap().parse().unwrap())
                        .filter(|id: &Uuid| *id != keep)
                        .collect(),
                    sharing_rules: ToolSharingRules::Keep,
                }
            })
            .collect();
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].survivor_id, kept);

        let merge = |people: Vec<ToolPeopleMerge>| MergeRecords {
            record_type: ToolMergeRecordType::Company,
            survivor_id: stays,
            source_ids: vec![merged],
            revision: reviewed.revision.clone(),
            request_key: Uuid::now_v7(),
            sharing_rules: ToolSharingRules::Keep,
            people,
        };
        let refused = merge(Vec::new())
            .call(ServiceContext(context.clone()), request.clone())
            .await
            .unwrap_err();
        assert!(refused.description.starts_with("merge_conflict:"));
        assert!(
            refused.description.contains("pass people")
                && refused
                    .description
                    .contains("Don't delete or edit addresses"),
            "the refusal says how through: {}",
            refused.description
        );

        let committed = merge(people)
            .call(ServiceContext(context.clone()), request)
            .await
            .unwrap();
        assert_eq!(committed.survivor_id, stays);
        assert_eq!(committed.people_merges.len(), 1);
        assert_eq!(committed.people_merges[0].survivor_id, kept);
        assert_eq!(committed.people_merges[0].merged_ids, vec![twin]);
        let left: i64 = world
            .scalar("SELECT count(*) FROM crm_contacts WHERE id = $1", twin)
            .await;
        assert_eq!(left, 0);
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_merge_preserves_the_survivors_logo_override_like_its_name(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    for kept_logo in [Some(Uuid::from_u128(77)), None] {
        let stays = world.company("Stays", true, &[]).await;
        let merged = world.company("Merged", true, &[]).await;
        sqlx::query!(
            "UPDATE crm_companies SET custom_logo_file_id = $2 WHERE id = $1",
            stays,
            kept_logo
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            "UPDATE crm_companies SET custom_logo_file_id = $2 WHERE id = $1",
            merged,
            Uuid::from_u128(88)
        )
        .execute(&pool)
        .await
        .unwrap();
        world
            .merge(&targets(stays, &[merged]), SharingRulesChoice::Keep)
            .await
            .unwrap();
        let record = sqlx::query!(
            "SELECT custom_name, custom_logo_file_id FROM crm_companies WHERE id = $1",
            stays
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(record.custom_name.as_deref(), Some("Stays"));
        assert_eq!(record.custom_logo_file_id, kept_logo);
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_people_merge_unions_phone_numbers_and_binds_them_to_the_review(pool: PgPool) {
    let world = World::new(pool.clone()).await;
    let stays = world
        .contact(None, Some("Person"), &["person@example.com"], 1)
        .await;
    let merged = world
        .contact(None, Some("Person"), &["person2@example.com"], 1)
        .await;
    sqlx::query!("INSERT INTO crm_contact_phones (contact_id, phone, source) VALUES ($1, '+12025550143', 'manual'), ($2, '+12025550143', 'csv'), ($2, '+12025550144', 'csv')", stays, merged).execute(&pool).await.unwrap();
    let targets = contact_targets(stays, &[merged]);
    let command = reviewed_command(&world, &targets).await;
    sqlx::query!("INSERT INTO crm_contact_phones (contact_id, phone, source) VALUES ($1, '+12025550145', 'manual')", merged).execute(&pool).await.unwrap();
    assert!(matches!(
        world.merges.commit(&world.scope(), &command).await,
        Err(MergeError::PreviewStale)
    ));
    world
        .merge(&targets, SharingRulesChoice::Keep)
        .await
        .unwrap();
    let phones = sqlx::query!(
        "SELECT phone, source FROM crm_contact_phones WHERE contact_id = $1 ORDER BY phone",
        stays
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        phones
            .iter()
            .map(|row| (row.phone.as_str(), row.source.as_str()))
            .collect::<Vec<_>>(),
        [
            ("+12025550143", "manual"),
            ("+12025550144", "csv"),
            ("+12025550145", "manual")
        ]
    );
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_contact_phones WHERE contact_id = $1",
            merged
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(0)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn merging_companies_rewrites_selective_rules_on_secondary_and_promoted_shared_inboxes(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let stays = world.company("Stays", true, &["stays.example.org"]).await;
    let merged = world.company("Merged", true, &["merged.example.org"]).await;

    // Seed SHARER with a primary + secondary mailbox AND a promoted shared inbox,
    // all in selective mode naming `merged`.
    let sharer_uid = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        sharer_uid,
        SHARER
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        SHARER,
        sharer_uid
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
        world.team,
        SHARER
    )
    .execute(&pool)
    .await
    .unwrap();
    let primary_link = insert_email_link(&pool, SHARER, "merge-sharer@example.com")
        .await
        .unwrap();
    let secondary_link = insert_email_link(&pool, SHARER, "side@example.org")
        .await
        .unwrap();
    let shared_macro = "macro|sales@example.net";
    let shared_uid = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        shared_uid,
        shared_macro
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        shared_macro,
        shared_uid
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)",
        shared_macro
    )
    .execute(&pool)
    .await
    .unwrap();
    let shared_link = insert_email_link(&pool, shared_macro, "sales@example.net")
        .await
        .unwrap();
    sqlx::query!(
        r#"INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
           VALUES ($1, $2, $3)"#,
        SHARER,
        shared_macro,
        shared_link
    )
    .execute(&pool)
    .await
    .unwrap();

    let rules = EmailRuleSet {
        schema_version: 1,
        include: vec![EmailInclusionRule::Company { company_id: merged }],
    };
    let mut tx = pool.begin().await.unwrap();
    for (owner_id, owner_kind, link) in [
        (
            SHARER,
            crm_core::email_privacy::EmailConsentOwnerKind::Member,
            primary_link,
        ),
        (
            SHARER,
            crm_core::email_privacy::EmailConsentOwnerKind::Member,
            secondary_link,
        ),
        (
            shared_macro,
            crm_core::email_privacy::EmailConsentOwnerKind::Shared,
            shared_link,
        ),
    ] {
        let inc = Uuid::now_v7();
        sqlx::query!(
            r#"INSERT INTO crm_email_consent
               (team_id, user_id, owner_kind, link_id, enabled, consent_incarnation)
               VALUES ($1, $2, $3, $4, FALSE, $5)"#,
            world.team,
            owner_id,
            owner_kind.as_db_str(),
            link,
            inc
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        let rev = CompaniesRepositoryImpl::insert_rule_revision(
            &mut tx, world.team, owner_id, owner_kind, link, &rules,
        )
        .await
        .unwrap();
        sqlx::query!(
            r#"UPDATE crm_email_consent
               SET mode = 'selected', selected_enabled = TRUE, active_rule_revision = $3
               WHERE team_id = $1 AND link_id = $2"#,
            world.team,
            link,
            rev
        )
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();

    let merge_targets = targets(stays, &[merged]);
    world
        .merge(&merge_targets, SharingRulesChoice::Keep)
        .await
        .unwrap();

    // Every mailbox (primary, secondary, promoted shared) must have its active rule
    // revision rewritten from `merged` company to the `merged.example.org` domain rule.
    for link in [primary_link, secondary_link, shared_link] {
        let rev = sqlx::query_scalar!(
            "SELECT active_rule_revision FROM crm_email_consent WHERE team_id = $1 AND link_id = $2",
            world.team,
            link
        )
        .fetch_one(&pool)
        .await
        .unwrap()
        .expect("active revision");
        let company_refs = sqlx::query_scalar!(
            r#"SELECT rc.company_id
               FROM crm_email_consent c
               JOIN crm_email_rule_companies rc
                 ON rc.team_id = c.team_id AND rc.user_id = c.user_id AND rc.revision = c.active_rule_revision
               WHERE c.team_id = $1 AND c.link_id = $2 AND c.active_rule_revision = $3"#,
            world.team,
            link,
            rev
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(
            company_refs.is_empty(),
            "link {link} must drop merged company ref"
        );
        let domain_refs = sqlx::query_scalar!(
            r#"SELECT rd.domain
               FROM crm_email_consent c
               JOIN crm_email_rule_domains rd
                 ON rd.team_id = c.team_id AND rd.user_id = c.user_id AND rd.revision = c.active_rule_revision
               WHERE c.team_id = $1 AND c.link_id = $2 AND c.active_rule_revision = $3"#,
            world.team,
            link,
            rev
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            domain_refs,
            vec!["merged.example.org".to_string()],
            "link {link} rules must rewrite merged company into its domain"
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn merges_and_pipeline_record_entries_enforce_private_record_ownership_and_visibility_boundaries(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    world
        .sharer(&EmailRuleSet {
            schema_version: 1,
            include: Vec::new(),
        })
        .await;
    sqlx::query("INSERT INTO team_user (team_id, user_id, team_role, crm_access) VALUES ($1, $2, 'member', TRUE) ON CONFLICT (team_id, user_id) DO UPDATE SET crm_access = TRUE")
        .bind(world.team)
        .bind(SHARER)
        .execute(&pool)
        .await
        .unwrap();

    // 1. Another member's private company, private contact, inherited contact,
    //    and retired alias of a private record all refuse with RecordUnavailable (404).
    let team_a = world.company("Team A", true, &["team-a.example.com"]).await;
    let sharer_priv_co = world
        .company("Sharer Secret Co", true, &["sharer-secret.example.com"])
        .await;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(sharer_priv_co)
        .bind(SHARER)
        .execute(&pool)
        .await
        .unwrap();
    let retired_priv_co = Uuid::now_v7();
    let prior_merge = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_merges (id, team_id, user_id, record_type, request_key, request_fingerprint, survivor_id, source_ids, result)
         VALUES ($1, $2, $3, 'company', $4, 'fp', $5, ARRAY[$6]::uuid[], '{}'::jsonb)",
    )
    .bind(prior_merge)
    .bind(world.team)
    .bind(SHARER)
    .bind(Uuid::now_v7())
    .bind(sharer_priv_co)
    .bind(retired_priv_co)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO crm_company_aliases (retired_id, company_id, merge_id) VALUES ($1, $2, $3)",
    )
    .bind(retired_priv_co)
    .bind(sharer_priv_co)
    .bind(prior_merge)
    .execute(&pool)
    .await
    .unwrap();

    for candidate in [sharer_priv_co, retired_priv_co] {
        assert!(matches!(
            world
                .merges
                .preview(&world.scope(), &targets(team_a, &[candidate]), &[])
                .await,
            Err(MergeError::RecordUnavailable)
        ));
    }

    let team_person = world
        .person(team_a, "team-person@team-a.example.com", false)
        .await;
    let sharer_priv_person = world
        .person(team_a, "sharer-priv@team-a.example.com", false)
        .await;
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(sharer_priv_person)
        .bind(SHARER)
        .execute(&pool)
        .await
        .unwrap();
    let sharer_inherited_person = world
        .person(sharer_priv_co, "inherited@sharer-secret.example.com", false)
        .await;
    for candidate in [sharer_priv_person, sharer_inherited_person] {
        assert!(matches!(
            world
                .merges
                .preview(
                    &world.scope(),
                    &contact_targets(team_person, &[candidate]),
                    &[],
                )
                .await,
            Err(MergeError::RecordUnavailable)
        ));
    }

    // 2. Admin's OWN private record cannot merge with a Team record in either direction.
    let admin_priv_co = world
        .company("Admin Private Co", true, &["admin-priv.example.com"])
        .await;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(admin_priv_co)
        .bind(OWNER)
        .execute(&pool)
        .await
        .unwrap();
    for (stay, drop) in [(team_a, admin_priv_co), (admin_priv_co, team_a)] {
        assert!(matches!(
            world
                .merges
                .preview(&world.scope(), &targets(stay, &[drop]), &[])
                .await,
            Err(MergeError::Invalid(_))
        ));
    }
    let admin_priv_person = world
        .person(team_a, "admin-priv-person@team-a.example.com", false)
        .await;
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(admin_priv_person)
        .bind(OWNER)
        .execute(&pool)
        .await
        .unwrap();
    for (stay, drop) in [
        (team_person, admin_priv_person),
        (admin_priv_person, team_person),
    ] {
        assert!(matches!(
            world
                .merges
                .preview(&world.scope(), &contact_targets(stay, &[drop]), &[])
                .await,
            Err(MergeError::Invalid(_))
        ));
    }

    // 3. Merging two Team companies when SHARER has a non-colliding private child
    //    contact under the source company hides SHARER's private contact from the
    //    review count and re-parents it privately without publishing it.
    let team_b = world.company("Team B", true, &["team-b.example.com"]).await;
    let sharer_quiet_priv = world
        .person(team_b, "quiet-private@team-b.example.com", false)
        .await;
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(sharer_quiet_priv)
        .bind(SHARER)
        .execute(&pool)
        .await
        .unwrap();

    // First verify a colliding private child contact refuses generically without leaking email/id/owner.
    let collide_on_a = world
        .person(team_a, "same-address@example.com", false)
        .await;
    let collide_priv_on_b = world
        .person(team_b, "same-address@example.com", false)
        .await;
    sqlx::query("UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(collide_priv_on_b)
        .bind(SHARER)
        .execute(&pool)
        .await
        .unwrap();
    let err = world
        .merges
        .preview(&world.scope(), &targets(team_a, &[team_b]), &[])
        .await
        .unwrap_err();
    let msg = err.to_string();
    assert!(matches!(err, MergeError::Invalid(_)), "{err:?}");
    assert!(!msg.contains("same-address@example.com"));
    assert!(!msg.contains(SHARER));
    assert!(!msg.contains(&collide_priv_on_b.to_string()));
    assert!(!msg.contains("private"), "{msg}");
    assert!(!msg.contains("teammate"), "{msg}");
    sqlx::query("DELETE FROM crm_contacts WHERE id = ANY($1)")
        .bind(&[collide_on_a, collide_priv_on_b][..])
        .execute(&pool)
        .await
        .unwrap();

    let preview = world
        .merges
        .preview(&world.scope(), &targets(team_a, &[team_b]), &[])
        .await
        .unwrap();
    assert_eq!(
        preview.moves.contacts, 0,
        "another member's private child contact must not be counted in preview"
    );
    assert!(preview.people_merges.is_none());
    world
        .merge(&targets(team_a, &[team_b]), SharingRulesChoice::Keep)
        .await
        .unwrap();
    let reparented = sqlx::query!(
        "SELECT company_id, visibility, user_id FROM crm_contacts WHERE id = $1",
        sharer_quiet_priv
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reparented.company_id, Some(team_a));
    assert_eq!(reparented.visibility, "private");
    assert_eq!(reparented.user_id.as_deref(), Some(SHARER));

    // 4. Shared pipeline entries referencing SHARER's private company are visible
    //    to SHARER in record_entries, and empty to OWNER (admin).
    let sharer_viewer = Viewer {
        user_id: user(SHARER),
        acting_bot: None,
    };
    let owner_viewer = Viewer {
        user_id: user(OWNER),
        acting_bot: None,
    };
    let pipeline = world
        .workflows
        .create(
            &sharer_viewer,
            NewPipeline {
                name: "Team Deals".into(),
                record_type: Some(PipelineRecordType::Company),
                sharing: PipelineSharing::Team,
                stages: Vec::new(),
                fields: Vec::new(),
            },
        )
        .await
        .unwrap()
        .pipeline
        .pipeline;
    world
        .workflows
        .add(
            &sharer_viewer,
            pipeline.id,
            vec![EntryAddition {
                record: Some(RecordTarget::Id(sharer_priv_co)),
                set: Vec::new(),
            }],
            false,
        )
        .await
        .unwrap();
    assert_eq!(
        world
            .workflows
            .record_entries(&sharer_viewer, &[sharer_priv_co])
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        world
            .workflows
            .record_entries(&owner_viewer, &[sharer_priv_co])
            .await
            .unwrap()
            .is_empty(),
        "admin must not discover shared pipeline entries by probing another member's private company id"
    );
}

/// A mailbox that files the team's mail, and mail from `email` through it, as
/// email sync files it.
async fn sync_mail(world: &World, link: Uuid, email: &str) {
    let now = chrono::Utc::now();
    insert_interaction(&world.pool, link, email, now, true)
        .await
        .unwrap();
    CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(world.pool.clone()),
        NoOpCompanyMetadataResolver,
    )
    .populate_contact(
        &world.team,
        &link,
        "merge-owner@example.com",
        email,
        Some("Synced Name"),
        now - chrono::Duration::days(1),
        now,
        true,
    )
    .await
    .unwrap();
}

async fn shared_mailbox(world: &World) -> Uuid {
    let link = insert_email_link(&world.pool, OWNER, "merge-owner@example.com")
        .await
        .unwrap();
    consent_to_mailbox(&world.pool, world.team, link)
        .await
        .unwrap();
    link
}

async fn team_people(world: &World) -> Vec<(Uuid, Option<Uuid>)> {
    sqlx::query!(
        "SELECT id, company_id FROM crm_contacts WHERE team_id = $1 ORDER BY id",
        world.team
    )
    .fetch_all(&world.pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.id, row.company_id))
    .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_merged_from_another_company_leaves_it_and_their_mail_finds_the_person_kept(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let link = shared_mailbox(&world).await;
    let acme = world.company("Acme", true, &["acme.example.com"]).await;
    let beta = world.company("Beta", true, &["beta.example.com"]).await;
    let kept = world
        .contact(Some(beta), Some("Pat"), &["pat@beta.example.com"], 1)
        .await;
    let leaving = world
        .contact(Some(acme), Some("Pat"), &["pat@acme.example.com"], 1)
        .await;

    let merge = contact_targets(kept, &[leaving]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert_eq!(preview.blocked, None);
    assert_eq!(
        preview.leaving_people,
        vec![OtherCompanyPerson {
            contact_id: leaving,
            name: Some("Pat".into()),
            company_id: acme,
            company_name: "Acme".into(),
            label: Some("Pat (pat@acme.example.com)".into()),
        }]
    );
    assert_eq!(
        preview.identifiers,
        vec!["pat@beta.example.com", "pat@acme.example.com"]
    );
    world.merge(&merge, SharingRulesChoice::Keep).await.unwrap();
    assert_eq!(team_people(&world).await, vec![(kept, Some(beta))]);

    // Mail from the address it brought finds the person kept, under Beta,
    // and files nobody new under Acme.
    sync_mail(&world, link, "pat@acme.example.com").await;
    assert_eq!(team_people(&world).await, vec![(kept, Some(beta))]);
    let sources: i64 = world
        .scalar(
            "SELECT COUNT(*) FROM crm_contact_sources WHERE contact_id = $1",
            kept,
        )
        .await;
    assert_eq!(sources, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_leaving_person_with_no_address_is_never_told_apart_by_the_company_they_leave(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let acme = world.company("Acme", true, &["acme.example.com"]).await;
    let beta = world.company("Beta", true, &["beta.example.com"]).await;
    let kept = world
        .contact(Some(acme), Some("Lee"), &["lee@acme.example.com"], 1)
        .await;
    let leaving = world.contact(Some(beta), Some("Lee"), &[], 1).await;

    let preview = world
        .merges
        .preview(&world.scope(), &contact_targets(kept, &[leaving]), &[])
        .await
        .unwrap();
    assert_eq!(preview.blocked, None);
    assert_eq!(preview.sources[0].label.as_deref(), Some("Lee (Beta)"));
    let labels: Vec<(Option<&str>, &str)> = preview
        .leaving_people
        .iter()
        .map(|person| (person.label.as_deref(), person.company_name.as_str()))
        .collect();
    assert_eq!(labels, vec![(Some("Lee"), "Beta")]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_kept_under_a_company_never_takes_a_leaving_persons_work_address_as_primary(
    pool: PgPool,
) {
    let world = World::new(pool.clone()).await;
    let link = shared_mailbox(&world).await;
    let acme = world.company("Acme", true, &["acme.example.com"]).await;
    let beta = world.company("Beta", true, &["beta.example.com"]).await;
    let refused = |people: &[Uuid]| {
        let people = people.to_vec();
        move |block: Option<MergeBlock>| match block {
            Some(MergeBlock::DifferentCompanies { people: named }) => {
                named
                    .iter()
                    .map(|person| person.contact_id)
                    .collect::<Vec<_>>()
                    == people
            }
            _ => false,
        }
    };

    // Kept with no address of their own, they would take Acme's as their
    // primary one: mail from it would file Pat under Acme again.
    let no_address = world.contact(Some(beta), Some("Pat"), &[], 1).await;
    let pat = world
        .contact(Some(acme), Some("Pat"), &["pat@acme.example.com"], 1)
        .await;
    let merge = contact_targets(no_address, &[pat]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert!(refused(&[pat])(preview.blocked.clone()));
    let command = reviewed_command(&world, &merge).await;
    assert!(matches!(
        world.merges.commit(&world.scope(), &command).await,
        Err(MergeError::Conflict(MergeBlock::DifferentCompanies { .. }))
    ));

    // Kept under Beta while sharing Sam's address under Acme: the same.
    let sam_beta = world
        .contact(Some(beta), Some("Sam"), &["sam@acme.example.com"], 1)
        .await;
    let sam_acme = world
        .contact(Some(acme), Some("Sam"), &["sam@acme.example.com"], 1)
        .await;
    let preview = world
        .merges
        .preview(&world.scope(), &contact_targets(sam_beta, &[sam_acme]), &[])
        .await
        .unwrap();
    assert!(refused(&[sam_acme])(preview.blocked));

    // Keeping the one under Acme instead merges them, and sticks.
    world
        .merge(
            &contact_targets(sam_acme, &[sam_beta]),
            SharingRulesChoice::Keep,
        )
        .await
        .unwrap();
    sync_mail(&world, link, "sam@acme.example.com").await;
    let sams: i64 = world
        .scalar(
            "SELECT COUNT(*) FROM crm_contact_emails WHERE contact_id IN (SELECT id FROM crm_contacts WHERE team_id = $1) AND email = 'sam@acme.example.com'",
            world.team,
        )
        .await;
    assert_eq!(sams, 1);

    // Kept without a company, they keep the address they take: the merge
    // makes them a manual contact, which sync leaves where it is.
    let unfiled = world.contact(None, Some("Lee"), &[], 1).await;
    let lee = world
        .contact(Some(acme), Some("Lee"), &["lee@acme.example.com"], 1)
        .await;
    let merge = contact_targets(unfiled, &[lee]);
    let preview = world
        .merges
        .preview(&world.scope(), &merge, &[])
        .await
        .unwrap();
    assert_eq!(preview.blocked, None);
    world.merge(&merge, SharingRulesChoice::Keep).await.unwrap();
    sync_mail(&world, link, "lee@acme.example.com").await;
    let lees: Vec<(Uuid, Option<Uuid>)> = sqlx::query!(
        "SELECT ct.id, ct.company_id FROM crm_contacts ct JOIN crm_contact_emails e ON e.contact_id = ct.id
         WHERE ct.team_id = $1 AND e.email = 'lee@acme.example.com'",
        world.team
    )
    .fetch_all(&world.pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.id, row.company_id))
    .collect();
    assert_eq!(lees, vec![(unfiled, None)]);
}
