//! Merges in Postgres: one transaction across every owner whose rows name the
//! merged records. Each owner moves its own rows through its own functions;
//! every changed row goes to the merge log with its value before, so the
//! merge could be undone later.
//!
//! Lock order, shared with every CRM writer: the team's exclusive privacy
//! lock, the mailbox guard, domain locks in order, the team, the records and
//! their people in id order, the pipelines holding their entries, then the
//! property, message, favorite and list rows their owners lock.

#[cfg(test)]
mod test;

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use databases_core::storage::DatabaseStorageTransactions;
use databases_types::{
    CellValue, CellWrite, ColumnId, DatabaseOp, EntityKind, EntityRef, RowChange, RowChanges,
    RowId, RowsChange, TableId,
};
use entity_kind::EntityType as FavoriteEntityType;
use properties_types::{EntityType as PropertyEntityType, service::property_value::PropertyValue};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;
use {
    activity_core::Action, activity_core::Activity, activity_core::Actor,
    activity_core::DomainActivity,
};
use {
    activity_core::models::DroppedPropertyValue, activity_core::models::MergedRecordName,
    activity_core::models::RecordMerge,
};
use {
    databases_core::models::DatabaseId, databases_core::models::OpBatch,
    databases_core::models::Viewer,
};
use {
    properties_outbound::record_merge as property_merge,
    properties_outbound::record_merge::MergeEntityValue,
    properties_outbound::record_merge::ValueScope,
};

use messages_outbound::record_merge::MergedParent;

use crate::database_locks::lock_tables;

use super::companies_repo::{
    CompaniesRepositoryImpl, MemberRules,
    contact_merge::{ContactMergeState, MergeContact},
    merge::{CompanyMergeState, MergeCompany},
};
use crm_core::{
    auth::CrmMemberAccess,
    email_rules::EmailRuleSet,
    model::CrmError,
    record_merge::{
        GroupedPerson, MAX_PEOPLE_MERGES, MergeBlock, MergeCommand, MergeEmailSync, MergeError,
        MergeMoves, MergeOutcome, MergePreview, MergeRecordType, MergeScope, MergeTargets,
        MergedRecord, PeopleGroupBlock, PeopleMergeChoice, PeopleMergeGroup, PeopleMergeOutcome,
        PeopleMerges, PipelineMoves, ReferenceHolder, SharedPipeline, SharingRulesChoice,
        SharingRulesPreview,
        plan::{self, MergedName, RecordValue, ValuePlan, ValueVisibility},
        service::{ChangedEntityProperty, MergeCommitted, RecordMergeRepository, SharingOwner},
    },
};
use tracing::Instrument;

fn db(error: sqlx::Error) -> MergeError {
    MergeError::Crm(CrmError::StorageLayerError(error.into()))
}

/// One row a merge changed, with what it held before (`crm_merge_changes`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MergeChange {
    owner: &'static str,
    table: &'static str,
    key: Value,
    previous: Value,
}

impl MergeChange {
    pub(crate) fn new(
        owner: &'static str,
        table: &'static str,
        key: Value,
        previous: Value,
    ) -> Self {
        Self {
            owner,
            table,
            key,
            previous,
        }
    }
}

/// Merges records in Postgres, moving pipeline cells through `Databases`.
pub struct PgRecordMergeRepository<Databases> {
    pool: PgPool,
    databases: Arc<Databases>,
    #[cfg(test)]
    after_sharing_lock: Option<Arc<crate::companies_repo::ContactWriteGate>>,
    #[cfg(test)]
    after_record_lock: Option<Arc<crate::companies_repo::ContactWriteGate>>,
}

impl<Databases> PgRecordMergeRepository<Databases> {
    /// Construct at the composition root, with the databases service the
    /// CRM's pipelines write through.
    pub fn new(pool: PgPool, databases: Arc<Databases>) -> Self {
        Self {
            pool,
            databases,
            #[cfg(test)]
            after_sharing_lock: None,
            #[cfg(test)]
            after_record_lock: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_after_sharing_lock(
        mut self,
        gate: Arc<crate::companies_repo::ContactWriteGate>,
    ) -> Self {
        self.after_sharing_lock = Some(gate);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_after_record_lock(
        mut self,
        gate: Arc<crate::companies_repo::ContactWriteGate>,
    ) -> Self {
        self.after_record_lock = Some(gate);
        self
    }
}

impl<Databases: Send + Sync + 'static> CrmMemberAccess for PgRecordMergeRepository<Databases> {
    async fn member_has_crm_access(&self, team_id: Uuid, user_id: &str) -> Result<bool, CrmError> {
        super::member_access::member_has_crm_access(&self.pool, team_id, user_id).await
    }
}

/// A pipeline cell naming one of the merged records.
#[derive(Debug, Clone)]
struct PipelineCell {
    pipeline_id: Uuid,
    pipeline_name: String,
    /// In the trash: moved with the rest, never shown in a review.
    trashed: bool,
    database_id: Uuid,
    table_id: Uuid,
    row_id: Uuid,
    column_id: Uuid,
    primary: bool,
    values: Value,
}

/// A database cell naming one of the merged records, in a pipeline or not.
#[derive(Debug, Clone)]
struct StoredCell {
    database_id: Uuid,
    table_id: Uuid,
    row_id: Uuid,
    column_id: Uuid,
    values: Value,
}

impl From<&PipelineCell> for StoredCell {
    fn from(cell: &PipelineCell) -> Self {
        Self {
            database_id: cell.database_id,
            table_id: cell.table_id,
            row_id: cell.row_id,
            column_id: cell.column_id,
            values: cell.values.clone(),
        }
    }
}

/// The rows of a merge's owners that name the merged records, whichever
/// kind they are: property values, references, cells and discussions.
struct OwnedFacts {
    values: Vec<MergeEntityValue>,
    references: Vec<ReferenceHolder>,
    cells: Vec<PipelineCell>,
    discussion_messages: i64,
}

/// Everything a company merge's review is built from.
struct CompanyFacts {
    state: CompanyMergeState,
    owned: OwnedFacts,
    sharing: Vec<MemberRules>,
}

/// Everything a contact merge's review is built from.
struct ContactFacts {
    state: ContactMergeState,
    owned: OwnedFacts,
    sharing: Vec<MemberRules>,
}

/// A review and what the commit would write for it.
struct Review {
    preview: MergePreview,
    values: ValuePlan,
    /// What the Activity entry calls each record merged in.
    merged: Vec<(Uuid, String)>,
}

/// One group of people sharing an address across a company merge's
/// companies, with the people merge that folds it into one person.
struct GroupReview {
    group: plan::SameAddressGroup,
    keep: Uuid,
    blocked: Option<PeopleGroupBlock>,
    /// For a group that can merge: the people merge and its review, read
    /// as its commit reads them.
    merge: Option<(MergeTargets, ContactFacts, Review)>,
}

/// The people merges of a company merge's review.
struct PeopleReviews {
    groups: Vec<GroupReview>,
    /// More groups than one merge takes: how many, with none reviewed.
    too_many: Option<usize>,
}

impl PeopleReviews {
    /// Whether every group can merge, so a commit naming them goes ahead.
    fn mergeable(&self) -> bool {
        self.too_many.is_none() && self.groups.iter().all(|group| group.blocked.is_none())
    }

    /// The people each group's merge deletes.
    fn merged_away(&self) -> Vec<Uuid> {
        self.groups
            .iter()
            .filter_map(|group| group.merge.as_ref())
            .flat_map(|(targets, _, _)| targets.sources().iter().copied())
            .collect()
    }

    fn preview(&self) -> PeopleMerges {
        PeopleMerges {
            groups: self
                .groups
                .iter()
                .map(|group| PeopleMergeGroup {
                    addresses: group.group.addresses.clone(),
                    people: group
                        .group
                        .people
                        .iter()
                        .map(|person| GroupedPerson {
                            contact_id: person.contact_id,
                            name: person.name.clone(),
                            company_id: person.record_id,
                            addresses: person.addresses.clone(),
                            archived: person.archived,
                        })
                        .collect(),
                    keep: group.keep,
                    review: group
                        .merge
                        .as_ref()
                        .map(|(_, _, review)| review.preview.clone().into()),
                    blocked: group.blocked.clone(),
                })
                .collect(),
            too_many_groups: self
                .too_many
                .map(|groups| u32::try_from(groups).unwrap_or(u32::MAX)),
            max_groups: u32::try_from(MAX_PEOPLE_MERGES).unwrap_or(u32::MAX),
        }
    }
}

/// The people merges a company merge runs with it: one per group of people
/// who share an address across its companies, each keeping the person
/// `keep_people` names or the one under the company that stays. With `lock`,
/// read as the commit reads them, under the locks `lock_company_merge` took
/// for every address's domain.
async fn people_reviews(
    conn: &mut PgConnection,
    team: Uuid,
    actor: &str,
    state: &CompanyMergeState,
    keep_people: &[Uuid],
    lock: bool,
) -> Result<Option<PeopleReviews>, MergeError> {
    let groups = plan::same_address_groups(&state.people);
    if groups.is_empty() {
        return Ok(None);
    }
    if groups.len() > MAX_PEOPLE_MERGES {
        return Ok(Some(PeopleReviews {
            groups: Vec::new(),
            too_many: Some(groups.len()),
        }));
    }
    let records: Vec<Uuid> = std::iter::once(state.survivor.id)
        .chain(state.sources.iter().map(|company| company.id))
        .collect();
    let mut reviews = Vec::with_capacity(groups.len());
    for group in groups {
        let keep = plan::group_keep(&group, &records, keep_people);
        let blocked = plan::group_block(&group);
        let merge = match blocked {
            Some(_) => None,
            None => {
                let targets = MergeTargets::new(
                    MergeRecordType::Contact,
                    keep,
                    group.contact_ids().into_iter().filter(|id| *id != keep),
                )?;
                let contacts = if lock {
                    CompaniesRepositoryImpl::lock_contact_merge(&mut *conn, team, actor, &targets)
                        .await?
                } else {
                    CompaniesRepositoryImpl::contact_merge_state(&mut *conn, team, actor, &targets)
                        .await?
                };
                let facts = contact_facts(&mut *conn, team, &targets, contacts, lock).await?;
                let mut review = contact_review(&targets, &facts);
                // Every company of the merge becomes the one that stays, so
                // nobody in the group changes company.
                review.preview.blocked = None;
                Some((targets, facts, review))
            }
        };
        reviews.push(GroupReview {
            group,
            keep,
            blocked,
            merge,
        });
    }
    Ok(Some(PeopleReviews {
        groups: reviews,
        too_many: None,
    }))
}

/// The property owner's name for the merged records.
fn property_type(record_type: MergeRecordType) -> PropertyEntityType {
    match record_type {
        MergeRecordType::Company => PropertyEntityType::Company,
        MergeRecordType::Contact => PropertyEntityType::Contact,
    }
}

/// The databases' name for the merged records, in reference cells.
fn entity_kind(record_type: MergeRecordType) -> EntityKind {
    match record_type {
        MergeRecordType::Company => EntityKind::Company,
        MergeRecordType::Contact => EntityKind::Contact,
    }
}

/// The favorites' name for the merged records.
fn favorite_type(record_type: MergeRecordType) -> FavoriteEntityType {
    match record_type {
        MergeRecordType::Company => FavoriteEntityType::CrmCompany,
        MergeRecordType::Contact => FavoriteEntityType::CrmContact,
    }
}

/// The parent a merged record's discussion hangs from.
fn discussion_parent(record_type: MergeRecordType) -> MergedParent {
    match record_type {
        MergeRecordType::Company => MergedParent::CrmCompany,
        MergeRecordType::Contact => MergedParent::CrmContact,
    }
}

/// The owners' rows naming the merged records. With `lock`, as the commit
/// reads them: the pipelines holding their entries and the tables writing
/// their cells, then their property values.
async fn owned_facts(
    conn: &mut PgConnection,
    record_type: MergeRecordType,
    targets: &MergeTargets,
    lock: bool,
) -> Result<OwnedFacts, MergeError> {
    let all: Vec<Uuid> = targets.all_sorted();
    let sources = targets.sources();
    let source_text: Vec<String> = sources.iter().map(Uuid::to_string).collect();
    let all_text: Vec<String> = all.iter().map(Uuid::to_string).collect();
    let property = property_type(record_type);

    let cells = if lock {
        lock_pipelines_holding(conn, entity_kind(record_type), sources, &all).await?
    } else {
        pipeline_cells(conn, &all).await?
    };
    let values = if lock {
        property_merge::lock_entity_values_in(
            conn,
            property,
            &all_text,
            &targets.survivor().to_string(),
        )
        .await
        .map_err(db)?
    } else {
        property_merge::read_entity_values_in(conn, property, &all_text)
            .await
            .map_err(db)?
    };
    let references = property_merge::referencing_rows_in(conn, property, &source_text)
        .await
        .map_err(db)?
        .into_iter()
        .map(|row| ReferenceHolder {
            entity_type: row.entity_type,
            entity_id: row.entity_id,
            owner: row.owner,
        })
        .collect();
    let discussion_messages = messages_outbound::record_merge::count_discussion_messages_in(
        conn,
        discussion_parent(record_type),
        sources,
    )
    .await
    .map_err(db)?;
    Ok(OwnedFacts {
        values,
        references,
        cells,
        discussion_messages,
    })
}

async fn company_facts(
    conn: &mut PgConnection,
    team: Uuid,
    targets: &MergeTargets,
    state: CompanyMergeState,
    lock: bool,
) -> Result<CompanyFacts, MergeError> {
    let owned = owned_facts(conn, MergeRecordType::Company, targets, lock).await?;
    let sharing =
        CompaniesRepositoryImpl::rules_naming_companies(conn, team, targets.sources(), lock)
            .await?;
    Ok(CompanyFacts {
        state,
        owned,
        sharing,
    })
}

async fn contact_facts(
    conn: &mut PgConnection,
    team: Uuid,
    targets: &MergeTargets,
    state: ContactMergeState,
    lock: bool,
) -> Result<ContactFacts, MergeError> {
    let owned = owned_facts(conn, MergeRecordType::Contact, targets, lock).await?;
    let sharing =
        CompaniesRepositoryImpl::rules_naming_contacts(conn, team, targets.sources(), lock).await?;
    Ok(ContactFacts {
        state,
        owned,
        sharing,
    })
}

/// The records' own values, as the value plan reads them.
fn record_values(values: &[MergeEntityValue]) -> Vec<RecordValue> {
    values
        .iter()
        .filter_map(|value| {
            let stored: PropertyValue = serde_json::from_value(value.values.clone()?).ok()?;
            Some(RecordValue {
                record_id: value.entity_id.parse().ok()?,
                property_id: value.property_definition_id,
                property_name: value.property_name.clone(),
                visibility: match value.scope {
                    ValueScope::Team => ValueVisibility::Team,
                    ValueScope::Personal => ValueVisibility::Private,
                },
                value: stored,
            })
        })
        .collect()
}

/// What the review says about pipelines.
struct PipelineReview {
    moves: Vec<PipelineMoves>,
    entries: u32,
    shared: Vec<SharedPipeline>,
}

/// Entries are rows whose primary cell names one of the records; a row
/// counts once, as a source's when any of its cells names a source.
fn pipeline_review(cells: &[PipelineCell], kind: EntityKind, sources: &[Uuid]) -> PipelineReview {
    let mut entries: BTreeMap<Uuid, (String, HashMap<Uuid, bool>)> = BTreeMap::new();
    for cell in cells.iter().filter(|cell| cell.primary && !cell.trashed) {
        let from_source = names_any(&cell.values, kind, sources);
        let rows = &mut entries
            .entry(cell.pipeline_id)
            .or_insert_with(|| (cell.pipeline_name.clone(), HashMap::new()))
            .1;
        *rows.entry(cell.row_id).or_default() |= from_source;
    }
    let moves: Vec<PipelineMoves> = entries
        .iter()
        .map(|(pipeline_id, (_, rows))| PipelineMoves {
            pipeline_id: *pipeline_id,
            entries: u32::try_from(rows.values().filter(|from_source| **from_source).count())
                .unwrap_or(u32::MAX),
        })
        .filter(|moves| moves.entries > 0)
        .collect();
    let count = moves
        .iter()
        .map(|moves| moves.entries)
        .fold(0u32, u32::saturating_add);
    let shared = entries
        .iter()
        .filter(|(_, (_, rows))| rows.len() > 1 && rows.values().any(|source| *source))
        .map(|(pipeline_id, (name, rows))| SharedPipeline {
            pipeline_id: *pipeline_id,
            name: name.clone(),
            entries_after: u32::try_from(rows.len()).unwrap_or(u32::MAX),
        })
        .collect();
    PipelineReview {
        moves,
        entries: count,
        shared,
    }
}

/// How many teammates' rules name a merged record, and whether keeping them
/// fits the rule limits.
fn sharing_preview(
    sharing: &[MemberRules],
    record_type: MergeRecordType,
    merged: &HashMap<Uuid, Vec<String>>,
) -> Option<SharingRulesPreview> {
    (!sharing.is_empty()).then(|| SharingRulesPreview {
        teammates: u32::try_from(sharing.len()).unwrap_or(u32::MAX),
        keep_fits: sharing.iter().all(|member| {
            plan::rewrite_sharing_rules(
                &member.rules,
                record_type,
                merged,
                SharingRulesChoice::Keep,
            )
            .is_ok()
        }),
    })
}

/// Whose rules change and at which revision: not shown, but a change makes
/// the commit write something else.
fn sharing_revisions(sharing: &[MemberRules]) -> impl Iterator<Item = String> + '_ {
    sharing
        .iter()
        .map(|member| format!("{}:{}:{}", member.user_id, member.link_id, member.revision))
}

/// The review of a company merge, and the value plan behind it.
fn company_review(
    targets: &MergeTargets,
    facts: &CompanyFacts,
    people: Option<&PeopleReviews>,
) -> Review {
    let state = &facts.state;
    let values = plan::plan_values(targets, &record_values(&facts.owned.values));
    // People merged away with their group don't move; the one kept does.
    let merged_away = people.map(PeopleReviews::merged_away).unwrap_or_default();
    let moving_people = state
        .people
        .iter()
        .filter(|person| {
            person.record_id != state.survivor.id && !merged_away.contains(&person.contact_id)
        })
        .count();

    let mut identifiers: Vec<String> = Vec::new();
    for company in std::iter::once(&state.survivor).chain(&state.sources) {
        for domain in &company.domains {
            if !identifiers.contains(&domain.domain) {
                identifiers.push(domain.domain.clone());
            }
        }
    }
    let pipelines = pipeline_review(&facts.owned.cells, EntityKind::Company, targets.sources());
    let source_names: Vec<MergedName<'_>> = state.sources.iter().map(company_name).collect();
    let merged = plan::merged_record_names(&company_name(&state.survivor), &source_names);

    let mut preview = MergePreview {
        revision: String::new(),
        record_type: MergeRecordType::Company,
        survivor: named_record(
            state.survivor.id,
            &state.survivor.name,
            plan::kept_record_name(&company_name(&state.survivor), &source_names),
        ),
        sources: state
            .sources
            .iter()
            .zip(&merged)
            .map(|(company, (_, label))| named_record(company.id, &company.name, label.clone()))
            .collect(),
        identifiers,
        moves: MergeMoves {
            contacts: u32::try_from(moving_people).unwrap_or(u32::MAX),
            pipeline_entries: pipelines.entries,
            references: u32::try_from(facts.owned.references.len()).unwrap_or(u32::MAX),
            discussion_messages: u32::try_from(facts.owned.discussion_messages).unwrap_or(u32::MAX),
        },
        shared_pipelines: pipelines.shared,
        conflicts: values.conflicts.clone(),
        linkedin_conflict: None,
        role_conflict: None,
        email_sync: MergeEmailSync {
            survivor_syncs: state.survivor.email_sync,
            kept_out: state.kept_out(),
        },
        sharing_rules: sharing_preview(
            &facts.sharing,
            MergeRecordType::Company,
            &state.source_domains(),
        ),
        leaving_people: Vec::new(),
        blocked: plan::same_address_block(&state.people),
        people_merges: people.map(PeopleReviews::preview),
        pipeline_moves: pipelines.moves,
        reference_holders: facts.owned.references.clone(),
    };
    // Which company holds each domain is not shown either, nor what each
    // people merge's own review binds.
    let unshown: Vec<String> = sharing_revisions(&facts.sharing)
        .chain(
            std::iter::once(&state.survivor)
                .chain(&state.sources)
                .map(|company| {
                    let mut domains: Vec<&str> =
                        company.domains.iter().map(|d| d.domain.as_str()).collect();
                    domains.sort_unstable();
                    format!("{}:{}", company.id, domains.join(","))
                }),
        )
        .chain(
            people
                .into_iter()
                .flat_map(|people| people.groups.iter())
                .filter_map(|group| group.merge.as_ref())
                .map(|(_, _, review)| format!("people:{}", review.preview.revision)),
        )
        .collect();
    preview.revision = plan::revision(&preview, &unshown);
    Review {
        preview,
        values,
        merged,
    }
}

/// A record as its merge's review names it, with the name that tells it from a
/// namesake in the merge when that differs from its own.
fn named_record(id: Uuid, name: &str, label: String) -> MergedRecord {
    MergedRecord {
        id,
        name: name.to_owned(),
        label: (label != name).then_some(label),
    }
}

/// A company as its merge's Activity entry may name it.
fn company_name(company: &MergeCompany) -> MergedName<'_> {
    MergedName {
        id: company.id,
        name: &company.name,
        details: company
            .domains
            .first()
            .map(|domain| domain.domain.as_str())
            .into_iter()
            .collect(),
    }
}

/// A person as their merge's Activity entry may name them.
fn contact_name(contact: &MergeContact) -> MergedName<'_> {
    MergedName {
        id: contact.id,
        name: &contact.name,
        details: contact
            .addresses
            .first()
            .map(String::as_str)
            .into_iter()
            .chain(contact.company.as_ref().map(|(_, name)| name.as_str()))
            .collect(),
    }
}

/// The review of a contact merge, and the value plan behind it. People are
/// the records merged, so none move as a side effect, and no address becomes
/// someone else's: the merge is how two people holding one address become one.
fn contact_review(targets: &MergeTargets, facts: &ContactFacts) -> Review {
    let state = &facts.state;
    let values = plan::plan_values(targets, &record_values(&facts.owned.values));
    let pipelines = pipeline_review(&facts.owned.cells, EntityKind::Contact, targets.sources());
    let (survivor, sources) = state.merging();
    let source_names: Vec<MergedName<'_>> = state.sources.iter().map(contact_name).collect();
    let merged = plan::merged_record_names(&contact_name(&state.survivor), &source_names);

    let mut preview = MergePreview {
        revision: String::new(),
        record_type: MergeRecordType::Contact,
        survivor: named_record(
            state.survivor.id,
            &state.survivor.name,
            plan::kept_record_name(&contact_name(&state.survivor), &source_names),
        ),
        sources: state
            .sources
            .iter()
            .zip(&merged)
            .map(|(contact, (_, label))| named_record(contact.id, &contact.name, label.clone()))
            .collect(),
        identifiers: state.addresses_after(),
        moves: MergeMoves {
            contacts: 0,
            pipeline_entries: pipelines.entries,
            references: u32::try_from(facts.owned.references.len()).unwrap_or(u32::MAX),
            discussion_messages: u32::try_from(facts.owned.discussion_messages).unwrap_or(u32::MAX),
        },
        shared_pipelines: pipelines.shared,
        conflicts: values.conflicts.clone(),
        linkedin_conflict: plan::plan_linkedin(&survivor, &sources).conflict,
        role_conflict: plan::plan_role(&survivor, &sources).conflict,
        // Mail from every address follows the company of the contact that
        // stays, as mail from its own addresses does.
        email_sync: MergeEmailSync {
            survivor_syncs: state.survivor.syncs,
            kept_out: Vec::new(),
        },
        sharing_rules: sharing_preview(
            &facts.sharing,
            MergeRecordType::Contact,
            &state.source_addresses(),
        ),
        leaving_people: plan::leaving_people(&survivor, &sources)
            .into_iter()
            .map(|mut person| {
                person.label = source_names
                    .iter()
                    .find(|name| name.id == person.contact_id)
                    .map(|name| {
                        plan::leaving_person_name(
                            name,
                            &person.company_name,
                            &contact_name(&state.survivor),
                            &source_names,
                        )
                    });
                person
            })
            .collect(),
        blocked: plan::different_companies_block(&survivor, &sources),
        people_merges: None,
        pipeline_moves: pipelines.moves,
        reference_holders: facts.owned.references.clone(),
    };
    // Which contact holds each address, and under which company, is not
    // shown either, nor a LinkedIn profile or role the person who stays takes.
    let unshown: Vec<String> = sharing_revisions(&facts.sharing)
        .chain(
            std::iter::once(&state.survivor)
                .chain(&state.sources)
                .map(|contact| {
                    let company = contact
                        .company
                        .as_ref()
                        .map_or_else(String::new, |(id, _)| id.to_string());
                    format!("{}:{}:{}", contact.id, company, contact.addresses.join(","))
                }),
        )
        .chain(
            std::iter::once(&state.survivor)
                .chain(&state.sources)
                .filter_map(|contact| {
                    let url = contact.linkedin_url.as_deref()?;
                    Some(format!("linkedin:{}:{url}", contact.id))
                }),
        )
        .chain(
            std::iter::once(&state.survivor)
                .chain(&state.sources)
                .filter_map(|contact| {
                    let role = contact.role.as_deref()?;
                    Some(format!("role:{}:{role}", contact.id))
                }),
        )
        .chain(
            std::iter::once(&state.survivor)
                .chain(&state.sources)
                .flat_map(|contact| {
                    contact
                        .phones
                        .iter()
                        .map(move |phone| format!("phone:{}:{phone}", contact.id))
                }),
        )
        .collect();
    preview.revision = plan::revision(&preview, &unshown);
    Review {
        preview,
        values,
        merged,
    }
}

/// Each id as stored references may spell it: lowercase, as Macro writes
/// them, and uppercase, as a client may send them.
fn spellings(ids: &[Uuid]) -> Vec<String> {
    ids.iter()
        .flat_map(|id| {
            let lower = id.to_string();
            let upper = lower.to_uppercase();
            [lower, upper]
        })
        .collect()
}

/// Whether a stored reference value names one of `ids` of `kind`.
fn names_any(values: &Value, kind: EntityKind, ids: &[Uuid]) -> bool {
    let tag: &str = kind.into();
    values
        .get("value")
        .and_then(Value::as_array)
        .is_some_and(|references| {
            references.iter().any(|reference| {
                reference.get("entity_type").and_then(Value::as_str) == Some(tag)
                    && reference
                        .get("entity_id")
                        .and_then(Value::as_str)
                        .and_then(|id| id.parse::<Uuid>().ok())
                        .is_some_and(|id| ids.contains(&id))
            })
        })
}

/// The cell's references with merged records replaced by the one that
/// stays, listed once each, in their first place.
fn retargeted(
    values: &Value,
    kind: EntityKind,
    sources: &[Uuid],
    survivor: Uuid,
) -> Vec<EntityRef> {
    let tag: &str = kind.into();
    let mut refs: Vec<EntityRef> = Vec::new();
    for reference in values
        .get("value")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        // Stored references are snake_case; the op's are camelCase.
        let (Some(entity_type), Some(entity_id)) = (
            reference
                .get("entity_type")
                .and_then(|kind| serde_json::from_value::<EntityKind>(kind.clone()).ok()),
            reference.get("entity_id").and_then(Value::as_str),
        ) else {
            continue;
        };
        let mut parsed = EntityRef {
            entity_type,
            entity_id: entity_id.to_owned(),
        };
        let merged = reference.get("entity_type").and_then(Value::as_str) == Some(tag)
            && parsed
                .entity_id
                .parse::<Uuid>()
                .is_ok_and(|id| sources.contains(&id));
        if merged {
            parsed.entity_id = survivor.to_string();
        }
        if !refs.iter().any(|existing| {
            existing.entity_type == parsed.entity_type && existing.entity_id == parsed.entity_id
        }) {
            refs.push(parsed);
        }
    }
    refs
}

/// The cells of the pipelines, trashed ones included, that reference one of
/// `records`, in any column. A company cell may name another team's company,
/// so every team's pipelines are read; a review shows only those its reader
/// can open. Starts from the records' references through
/// `idx_ep_database_row_references_gin`, as `referencing_rows` does.
async fn pipeline_cells(
    conn: &mut PgConnection,
    records: &[Uuid],
) -> Result<Vec<PipelineCell>, MergeError> {
    let rows = sqlx::query!(
        r#"WITH reference AS MATERIALIZED (
               SELECT DISTINCT r.id AS row_id, r.table_id, ep.property_definition_id, ep.values
               FROM UNNEST($1::text[]) AS record(id)
               JOIN entity_properties ep
                 ON ep.entity_type = 'DATABASE_ROW'
                AND ep.values ->> 'type' = 'EntityReference'
                AND ep.values -> 'value' @> jsonb_build_array(jsonb_build_object('entity_id', record.id))
               JOIN database_rows r
                 ON r.id = (CASE
                     WHEN ep.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                     THEN ep.entity_id
                 END)::uuid
           )
           SELECT p.id AS "pipeline_id!", p.name AS "pipeline_name!",
                  p.trashed_at IS NOT NULL AS "trashed!", p.database_id AS "database_id!",
                  reference.table_id AS "table_id!", reference.row_id AS "row_id!", c.id AS "column_id!",
                  c.id = p.primary_column_id AS "primary!", reference.values AS "values!"
           FROM reference
           JOIN crm_pipeline_entities p ON p.table_id = reference.table_id
           JOIN database_columns c
             ON c.table_id = reference.table_id
            AND c.property_definition_id = reference.property_definition_id
           ORDER BY p.id, reference.row_id, c.id"#,
        &spellings(records),
    )
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|row| PipelineCell {
            pipeline_id: row.pipeline_id,
            pipeline_name: row.pipeline_name,
            trashed: row.trashed,
            database_id: row.database_id,
            table_id: row.table_id,
            row_id: row.row_id,
            column_id: row.column_id,
            primary: row.primary,
            values: row.values,
        })
        .collect())
}

/// The cells outside any pipeline that reference one of `records`: company
/// columns of ordinary Macro databases. Their writers serialize on the
/// table row the database write path locks, so no lock is taken here.
async fn database_cells(
    conn: &mut PgConnection,
    records: &[Uuid],
) -> Result<Vec<StoredCell>, MergeError> {
    let rows = sqlx::query!(
        r#"WITH reference AS MATERIALIZED (
               SELECT DISTINCT r.id AS row_id, r.table_id, ep.property_definition_id, ep.values
               FROM UNNEST($1::text[]) AS record(id)
               JOIN entity_properties ep
                 ON ep.entity_type = 'DATABASE_ROW'
                AND ep.values ->> 'type' = 'EntityReference'
                AND ep.values -> 'value' @> jsonb_build_array(jsonb_build_object('entity_id', record.id))
               JOIN database_rows r
                 ON r.id = (CASE
                     WHEN ep.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                     THEN ep.entity_id
                 END)::uuid
           )
           SELECT t.database_id AS "database_id!", reference.table_id AS "table_id!",
                  reference.row_id AS "row_id!", c.id AS "column_id!", reference.values AS "values!"
           FROM reference
           JOIN database_tables t ON t.id = reference.table_id
           JOIN database_columns c
             ON c.table_id = reference.table_id
            AND c.property_definition_id = reference.property_definition_id
           WHERE NOT EXISTS (SELECT 1 FROM crm_pipeline_entities p WHERE p.table_id = reference.table_id)
           ORDER BY t.database_id, reference.row_id, c.id"#,
        &spellings(records),
    )
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|row| StoredCell {
            database_id: row.database_id,
            table_id: row.table_id,
            row_id: row.row_id,
            column_id: row.column_id,
            values: row.values,
        })
        .collect())
}

/// Read the ordinary-database cells naming `records` under their tables'
/// version rows, which every batch writing a table holds `FOR UPDATE` until
/// it commits: a writer then waits for the merge, and the merge rewrites and
/// logs the values it read, never stale ones. A table that gained such a
/// cell between the reads is locked on the next round.
async fn lock_database_cells(
    conn: &mut PgConnection,
    records: &[Uuid],
) -> Result<Vec<StoredCell>, MergeError> {
    let mut locked: Vec<Uuid> = Vec::new();
    for _ in 0..3 {
        let cells = database_cells(conn, records).await?;
        let mut wanted: Vec<Uuid> = cells.iter().map(|cell| cell.table_id).collect();
        wanted.sort_unstable();
        wanted.dedup();
        let missing: Vec<Uuid> = wanted
            .iter()
            .copied()
            .filter(|id| !locked.contains(id))
            .collect();
        if missing.is_empty() {
            return Ok(cells);
        }
        // A database's row before its tables', as its writers take them: the
        // write path holds it FOR SHARE, and a table delete FOR UPDATE.
        lock_tables(conn, &missing).await.map_err(db)?;
        locked.extend(missing);
        locked.sort_unstable();
    }
    Err(CrmError::Contended.into())
}

/// Hold the pipelines that reference `records` as their lifecycle readers
/// do, and the tables holding a cell that names one of `sources` as their
/// cell writers do. Another team's merge holds the same pipelines FOR SHARE
/// too, so only the table lock keeps the two from writing a cell from a
/// stale read. A pipeline or table that gained such a cell between the reads
/// is locked on the next round.
async fn lock_pipelines_holding(
    conn: &mut PgConnection,
    kind: EntityKind,
    sources: &[Uuid],
    records: &[Uuid],
) -> Result<Vec<PipelineCell>, MergeError> {
    let mut locked: Vec<Uuid> = Vec::new();
    let mut locked_tables: Vec<Uuid> = Vec::new();
    for _ in 0..3 {
        let cells = pipeline_cells(conn, records).await?;
        let mut wanted: Vec<Uuid> = cells.iter().map(|cell| cell.pipeline_id).collect();
        wanted.sort_unstable();
        wanted.dedup();
        let missing: Vec<Uuid> = wanted
            .iter()
            .copied()
            .filter(|id| !locked.contains(id))
            .collect();
        let mut tables: Vec<Uuid> = cells
            .iter()
            .filter(|cell| names_any(&cell.values, kind, sources))
            .map(|cell| cell.table_id)
            .filter(|id| !locked_tables.contains(id))
            .collect();
        tables.sort_unstable();
        tables.dedup();
        if missing.is_empty() && tables.is_empty() {
            return Ok(cells);
        }
        sqlx::query_scalar!(
            "SELECT id FROM crm_pipeline_entities WHERE id = ANY($1) ORDER BY id FOR SHARE",
            &missing,
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        lock_tables(conn, &tables).await.map_err(db)?;
        locked.extend(missing);
        locked.sort_unstable();
        locked_tables.extend(tables);
        locked_tables.sort_unstable();
    }
    Err(CrmError::Contended.into())
}

/// Whether `scope`'s actor is still an admin or owner of the team, read in
/// the caller's snapshot rather than trusted from the request's receipt.
/// `lock` holds the row so a demotion waits for a commit.
async fn still_admin(
    conn: &mut PgConnection,
    scope: &MergeScope,
    lock: bool,
) -> Result<(), MergeError> {
    let admin = if lock {
        sqlx::query_scalar!(
            r#"SELECT team_role IN ('admin','owner') AS "admin!" FROM team_user
               WHERE team_id = $1 AND user_id = $2 FOR SHARE"#,
            scope.team_id,
            scope.actor.as_ref(),
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
    } else {
        sqlx::query_scalar!(
            r#"SELECT team_role IN ('admin','owner') AS "admin!" FROM team_user
               WHERE team_id = $1 AND user_id = $2"#,
            scope.team_id,
            scope.actor.as_ref(),
        )
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
    };
    if admin == Some(true) {
        Ok(())
    } else {
        Err(MergeError::PermissionRequired)
    }
}

/// Write the merge's log rows in one statement.
async fn record_changes(
    conn: &mut PgConnection,
    merge_id: Uuid,
    changes: &[MergeChange],
) -> Result<(), MergeError> {
    let seq: Vec<i32> = (0..changes.len())
        .map(|index| i32::try_from(index).unwrap_or(i32::MAX))
        .collect();
    let owners: Vec<&str> = changes.iter().map(|change| change.owner).collect();
    let tables: Vec<&str> = changes.iter().map(|change| change.table).collect();
    let keys: Vec<Value> = changes.iter().map(|change| change.key.clone()).collect();
    let previous: Vec<Value> = changes
        .iter()
        .map(|change| change.previous.clone())
        .collect();
    sqlx::query!(
        r#"INSERT INTO crm_merge_changes (merge_id, seq, owner, table_name, row_key, previous)
           SELECT $1, seq, owner, table_name, row_key, previous
           FROM UNNEST($2::int[], $3::text[], $4::text[], $5::jsonb[], $6::jsonb[])
                AS change(seq, owner, table_name, row_key, previous)"#,
        merge_id,
        &seq,
        &owners as &[&str],
        &tables as &[&str],
        &keys,
        &previous,
    )
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// A committed merge with this request key, if any: an exact retry gets its
/// result back; another merge under the same key is refused.
async fn replayed(
    conn: &mut PgConnection,
    scope: &MergeScope,
    request_key: Uuid,
    fingerprint: &str,
) -> Result<Option<MergeOutcome>, MergeError> {
    let saved = sqlx::query!(
        "SELECT request_fingerprint, result FROM crm_merges WHERE team_id = $1 AND user_id = $2 AND request_key = $3",
        scope.team_id,
        scope.actor.as_ref(),
        request_key,
    )
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    match saved {
        None => Ok(None),
        Some(saved) if saved.request_fingerprint == fingerprint => Ok(Some(
            serde_json::from_value(saved.result)
                .map_err(|error| CrmError::StorageLayerError(error.into()))?,
        )),
        Some(_) => Err(MergeError::RequestReused),
    }
}

/// The merge's entry on the company that stays.
struct CompanyMerged {
    record_id: String,
    merge: RecordMerge,
}

impl DomainActivity for CompanyMerged {
    const ENTITY_TYPE: activity_core::EntityType = activity_core::EntityType::CrmCompany;

    fn entity_id(&self) -> &str {
        &self.record_id
    }

    fn into_action(self) -> Action {
        Action::RecordMerged(self.merge)
    }
}

/// The merge's entry on the contact that stays.
struct ContactMerged {
    record_id: String,
    merge: RecordMerge,
}

impl DomainActivity for ContactMerged {
    const ENTITY_TYPE: activity_core::EntityType = activity_core::EntityType::CrmContact;

    fn entity_id(&self) -> &str {
        &self.record_id
    }

    fn into_action(self) -> Action {
        Action::RecordMerged(self.merge)
    }
}

impl<Databases> PgRecordMergeRepository<Databases>
where
    Databases: DatabaseStorageTransactions<Transaction = Transaction<'static, Postgres>>,
{
    /// Rewrite the cells naming a merged record, one batch per database,
    /// through the databases write path in the merge's transaction.
    async fn retarget_database_cells(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        scope: &MergeScope,
        kind: EntityKind,
        targets: &MergeTargets,
        cells: &[StoredCell],
    ) -> Result<Vec<MergeChange>, MergeError> {
        let mut by_database: BTreeMap<Uuid, BTreeMap<Uuid, BTreeMap<Uuid, Vec<CellWrite>>>> =
            BTreeMap::new();
        let mut changes = Vec::new();
        for cell in cells {
            if !names_any(&cell.values, kind, targets.sources()) {
                continue;
            }
            let refs = retargeted(&cell.values, kind, targets.sources(), targets.survivor());
            by_database
                .entry(cell.database_id)
                .or_default()
                .entry(cell.table_id)
                .or_default()
                .entry(cell.row_id)
                .or_default()
                .push(CellWrite {
                    column: ColumnId::from_uuid(cell.column_id),
                    value: CellValue::Entities(refs),
                });
            changes.push(MergeChange::new(
                "databases",
                "entity_properties",
                json!({ "row_id": cell.row_id, "column_id": cell.column_id }),
                cell.values.clone(),
            ));
        }
        for (database, tables) in by_database {
            let ops = tables
                .into_iter()
                .map(|(table, rows)| DatabaseOp::Rows {
                    table: TableId::from_uuid(table),
                    change: RowsChange::Update {
                        changes: RowChanges::PerRow {
                            rows: rows
                                .into_iter()
                                .map(|(row, cells)| RowChange {
                                    row: RowId::from_uuid(row),
                                    cells,
                                })
                                .collect(),
                        },
                    },
                })
                .collect::<Vec<_>>();
            self.databases
                .apply_storage_ops_in(
                    tx,
                    DatabaseId::from_uuid(database),
                    Viewer {
                        user_id: scope.actor.clone(),
                        acting_bot: None,
                    },
                    OpBatch::from(ops),
                )
                .await
                .map_err(|error| CrmError::StorageLayerError(anyhow::anyhow!(error)))?;
        }
        Ok(changes)
    }

    /// Move what the owners hold for the merged records to the one that
    /// stays, whichever kind they are: property values the value plan moves
    /// or drops, references, pipeline and database cells, discussions and
    /// favorites. Returns the changed rows as they were, the properties
    /// written, and the property rows deleted.
    async fn move_owned_rows(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        scope: &MergeScope,
        record_type: MergeRecordType,
        targets: &MergeTargets,
        owned: &OwnedFacts,
        plan: &ValuePlan,
    ) -> Result<(Vec<MergeChange>, Vec<ChangedEntityProperty>, Vec<Uuid>), MergeError> {
        let property = property_type(record_type);
        let survivor = targets.survivor();
        let sources: Vec<String> = targets.sources().iter().map(Uuid::to_string).collect();
        let mut changes = Vec::new();

        let moves: Vec<Uuid> = plan
            .moved
            .iter()
            .filter_map(|(record, property)| {
                owned
                    .values
                    .iter()
                    .find(|value| {
                        value.entity_id == record.to_string()
                            && value.property_definition_id == *property
                    })
                    .map(|value| value.id)
            })
            .collect();
        let values = property_merge::merge_entity_values_in(
            &mut *tx,
            property,
            &survivor.to_string(),
            &sources,
            &owned.values,
            &moves,
        )
        .await
        .map_err(db)?;
        if values.unreviewed {
            return Err(MergeError::PreviewStale);
        }
        for value in values.moved.iter().chain(&values.deleted) {
            changes.push(MergeChange::new(
                "properties",
                "entity_properties",
                json!({ "id": value.id }),
                json!({
                    "entity_id": value.entity_id,
                    "property_definition_id": value.property_definition_id,
                    "values": value.values,
                    "created_at": value.created_at,
                    "updated_at": value.updated_at,
                }),
            ));
        }
        let references = property_merge::retarget_references_in(
            &mut *tx,
            property,
            &sources,
            &survivor.to_string(),
        )
        .await
        .map_err(db)?;
        changes.extend(references.iter().map(|reference| {
            MergeChange::new(
                "properties",
                "entity_properties",
                json!({ "id": reference.id }),
                json!({ "values": reference.previous }),
            )
        }));
        let stored = |value: &Value| serde_json::from_value::<PropertyValue>(value.clone()).ok();
        let mut written: Vec<ChangedEntityProperty> = values
            .written
            .iter()
            .map(|row| ChangedEntityProperty {
                entity_property_id: row.id,
                entity_id: row.entity_id.clone(),
                entity_type: row.entity_type,
                property_definition_id: row.property_definition_id,
                value: values
                    .moved
                    .iter()
                    .find(|moved| moved.id == row.id)
                    .and_then(|moved| moved.values.as_ref())
                    .and_then(stored),
                previous_value: None,
                updated_at: row.updated_at,
            })
            .collect();
        written.extend(references.iter().map(|row| ChangedEntityProperty {
            entity_property_id: row.id,
            entity_id: row.entity_id.clone(),
            entity_type: row.entity_type,
            property_definition_id: row.property_definition_id,
            value: stored(&row.values),
            previous_value: stored(&row.previous),
            updated_at: row.updated_at,
        }));
        let deleted: Vec<Uuid> = values.deleted.iter().map(|value| value.id).collect();

        // Pipelines, trashed ones too so a restore names the survivor, and
        // record columns of ordinary databases, through one write path.
        let mut cells: Vec<StoredCell> = owned.cells.iter().map(StoredCell::from).collect();
        // Only tables holding a merged record's cells: the merge rewrites
        // nothing else there, so it doesn't wait on a writer that it
        // wouldn't touch. One committed elsewhere meanwhile is caught by the
        // final check.
        cells.extend(lock_database_cells(&mut *tx, targets.sources()).await?);
        changes.extend(
            self.retarget_database_cells(tx, scope, entity_kind(record_type), targets, &cells)
                .await?,
        );

        let discussions = messages_outbound::record_merge::merge_discussions_in(
            &mut *tx,
            discussion_parent(record_type),
            targets.sources(),
            survivor,
        )
        .await
        .map_err(db)?;
        changes.extend(discussions.messages.into_iter().map(|(id, previous)| {
            MergeChange::new(
                "messages",
                "comms_messages",
                json!({ "id": id }),
                json!({ "parent_entity_id": previous }),
            )
        }));
        changes.extend(discussions.threads.into_iter().map(|(id, previous)| {
            MergeChange::new(
                "messages",
                "comms_message_threads",
                json!({ "root_id": id }),
                json!({ "parent_entity_id": previous }),
            )
        }));
        changes.extend(discussions.mentions.into_iter().map(|(id, previous)| {
            MergeChange::new(
                "messages",
                "comms_entity_mentions",
                json!({ "id": id }),
                json!({ "entity_id": previous }),
            )
        }));

        let entity_type = favorite_type(record_type);
        let favorites = favorites_outbound::merge::retarget_favorites_in(
            &mut *tx,
            entity_type,
            &sources,
            &survivor.to_string(),
        )
        .await
        .map_err(db)?;
        let favorite_tag = match record_type {
            MergeRecordType::Company => "crm_company",
            MergeRecordType::Contact => "crm_contact",
        };
        changes.extend(favorites.moved.into_iter().map(|moved| {
            MergeChange::new(
                "favorites",
                "favorite",
                json!({ "user_id": moved.user_id, "entity_type": favorite_tag, "entity_id": moved.entity_id }),
                json!({ "sort_order": moved.sort_order, "created_at": moved.created_at, "updated_at": moved.updated_at }),
            )
        }));
        // A favorite the merge gave someone, so undoing it removes only that.
        changes.extend(favorites.created_for.into_iter().map(|user_id| {
            MergeChange::new(
                "favorites",
                "favorite",
                json!({ "user_id": user_id, "entity_type": favorite_tag, "entity_id": survivor }),
                Value::Null,
            )
        }));

        // Notifications filed under a merged record, such as a mention in its
        // Discussion, go with it: the inbox lists only records that exist.
        let notifications = notification_outbound::merge::refile_notifications_in(
            &mut *tx,
            entity_type,
            &sources,
            &survivor.to_string(),
        )
        .await
        .map_err(db)?;
        for refiled in notifications {
            changes.extend(refiled.recipients.iter().map(|user_id| {
                MergeChange::new(
                    "notifications",
                    "user_notification",
                    json!({ "user_id": user_id, "notification_id": refiled.id }),
                    json!({ "event_item_id": refiled.previous }),
                )
            }));
            changes.push(MergeChange::new(
                "notifications",
                "notification",
                json!({ "id": refiled.id }),
                json!({ "event_item_id": refiled.previous }),
            ));
        }
        Ok((changes, written, deleted))
    }

    /// Write the merge's activity entry on the record that stays and its log,
    /// and say what it committed.
    async fn conclude(
        tx: &mut Transaction<'static, Postgres>,
        scope: &MergeScope,
        targets: &MergeTargets,
        merge_id: Uuid,
        review: &Review,
        mut changes: Vec<MergeChange>,
    ) -> Result<MergeOutcome, MergeError> {
        let committed_at = chrono::Utc::now();
        let dropped = review
            .preview
            .conflicts
            .iter()
            .flat_map(|conflict| {
                conflict
                    .dropped
                    .iter()
                    .map(move |dropped| DroppedPropertyValue {
                        property: conflict.property_id.to_string(),
                        record: dropped.record_id.to_string(),
                        value: serde_json::to_value(&dropped.value).unwrap_or(Value::Null),
                    })
            })
            .collect();
        let merge = RecordMerge {
            merge_id,
            merged: review
                .merged
                .iter()
                .map(|(id, name)| MergedRecordName {
                    id: id.to_string(),
                    name: Some(name.clone()),
                })
                .collect(),
            dropped,
        };
        let record_id = targets.survivor().to_string();
        let actor = Actor::new_from_user(scope.actor.clone());
        let entry = match targets.record_type() {
            MergeRecordType::Company => Activity::from_domain(
                merge_id,
                0,
                actor,
                None,
                CompanyMerged { record_id, merge },
                committed_at,
            ),
            MergeRecordType::Contact => Activity::from_domain(
                merge_id,
                0,
                actor,
                None,
                ContactMerged { record_id, merge },
                committed_at,
            ),
        };
        activity_outbound::pg_activity_repo::insert_activities(&mut **tx, &[entry])
            .await
            .map_err(db)?;

        // Private values a merge drops are kept only here.
        for dropped in review.values.dropped.iter() {
            changes.push(MergeChange::new(
                "properties",
                "dropped_value",
                json!({ "record_id": dropped.record_id, "property_definition_id": dropped.property_id }),
                serde_json::to_value(&dropped.value).unwrap_or(Value::Null),
            ));
        }
        record_changes(&mut *tx, merge_id, &changes).await?;

        Ok(MergeOutcome {
            merge_id,
            record_type: targets.record_type(),
            survivor_id: targets.survivor(),
            merged_ids: targets.sources().to_vec(),
            committed_at,
            people_merges: Vec::new(),
        })
    }

    /// The sharing rules to rewrite, as the admin chose.
    fn sharing_rewrites(
        sharing: &[MemberRules],
        record_type: MergeRecordType,
        merged: &HashMap<Uuid, Vec<String>>,
        choice: SharingRulesChoice,
    ) -> Result<Vec<(MemberRules, EmailRuleSet)>, MergeError> {
        let mut rewrites = Vec::new();
        for member in sharing {
            if let Some(rules) =
                plan::rewrite_sharing_rules(&member.rules, record_type, merged, choice)?
            {
                rewrites.push((member.clone(), rules));
            }
        }
        Ok(rewrites)
    }

    async fn commit_company(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        scope: &MergeScope,
        command: &MergeCommand,
        merge_id: Uuid,
    ) -> Result<Folded, MergeError> {
        let team = scope.team_id;
        let targets = &command.targets;
        let actor = scope.actor.as_ref();
        let state =
            CompaniesRepositoryImpl::lock_company_merge(&mut *tx, team, actor, targets).await?;
        #[cfg(test)]
        if let Some(gate) = &self.after_record_lock {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }
        let facts = company_facts(&mut *tx, team, targets, state, true).await?;
        #[cfg(test)]
        if let Some(gate) = &self.after_sharing_lock {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }
        // A commit naming no people still reads them, to find the review it
        // confirmed, but without the locks their merges would take.
        let keep: Vec<Uuid> = command
            .people
            .iter()
            .map(|merge| merge.targets.survivor())
            .collect();
        let people = people_reviews(
            &mut *tx,
            team,
            actor,
            &facts.state,
            &keep,
            !command.people.is_empty(),
        )
        .await?;
        let review = company_review(targets, &facts, people.as_ref());
        // Named no people where people share an address: refused for that,
        // whichever review it confirmed. One that chose whom a group keeps
        // differs from this one, and reviewing again would not say why.
        if let (true, Some(block @ MergeBlock::SameAddressPeople { .. })) =
            (command.people.is_empty(), review.preview.blocked.as_ref())
        {
            return Err(MergeError::Conflict(block.clone()));
        }
        if review.preview.revision != command.revision {
            return Err(MergeError::PreviewStale);
        }
        let people = confirmed_people(review.preview.blocked.as_ref(), people, &command.people)?;

        // Each group first, so the company merge files one person per
        // address under the company that stays.
        let mut people_merges = Vec::with_capacity(people.len());
        let mut written: Vec<ChangedEntityProperty> = Vec::new();
        let mut sharing_owners = Vec::new();
        for (group_targets, group_facts, reviewed, choice) in &people {
            let people_merge_id = Uuid::now_v7();
            let span = tracing::info_span!(
                "crm.merge.people",
                merge_id = %people_merge_id,
                company_merge_id = %merge_id,
                people = group_targets.all_sorted().len(),
                values = tracing::field::Empty,
            );
            // Boxed: inline, this future nests the whole people merge inside
            // the company merge's, deeper than the compiler lays out.
            let folded = Box::pin(
                async {
                    // One key per group, derived from the commit's, so the log
                    // keeps its key unique per actor; only the company merge's
                    // key is ever looked up.
                    let request_key =
                        Uuid::new_v5(&command.request_key, group_targets.survivor().as_bytes());
                    let fingerprint =
                        plan::request_fingerprint(group_targets, reviewed, *choice, &[]);
                    insert_merge(
                        &mut *tx,
                        people_merge_id,
                        scope,
                        group_targets,
                        request_key,
                        &fingerprint,
                    )
                    .await?;
                    // The group's contacts are its own and locked since the
                    // review, but an earlier group's merge may have rewritten
                    // a row this one moves (a cell naming people of both) or a
                    // teammate's rules: read those again.
                    let facts = ContactFacts {
                        state: group_facts.state.clone(),
                        owned: owned_facts(&mut *tx, MergeRecordType::Contact, group_targets, true)
                            .await?,
                        sharing: CompaniesRepositoryImpl::rules_naming_contacts(
                            &mut *tx,
                            team,
                            group_targets.sources(),
                            true,
                        )
                        .await?,
                    };
                    // Each value takes property locks held to the commit.
                    tracing::Span::current().record("values", facts.owned.values.len());
                    let review = contact_review(group_targets, &facts);
                    let folded = self
                        .fold_people(
                            tx,
                            scope,
                            group_targets,
                            *choice,
                            people_merge_id,
                            &facts,
                            &review,
                            &facts.sharing,
                        )
                        .await?;
                    save_result(&mut *tx, people_merge_id, &folded.outcome).await?;
                    Ok::<_, MergeError>(folded)
                }
                .instrument(span),
            )
            .await?;
            people_merges.push(PeopleMergeOutcome {
                merge_id: people_merge_id,
                survivor_id: group_targets.survivor(),
                merged_ids: group_targets.sources().to_vec(),
            });
            add_later_writes(
                &mut written,
                folded.written,
                group_targets.sources(),
                &folded.deleted,
            );
            sharing_owners.extend(folded.sharing_owners);
        }

        // The people merges may have rewritten the rules that name a company,
        // and rows the company's own move reads.
        let (sharing, reread) = if people.is_empty() {
            (facts.sharing.clone(), None)
        } else {
            (
                CompaniesRepositoryImpl::rules_naming_companies(
                    &mut *tx,
                    team,
                    targets.sources(),
                    true,
                )
                .await?,
                Some(owned_facts(&mut *tx, MergeRecordType::Company, targets, true).await?),
            )
        };
        let owned = reread.as_ref().unwrap_or(&facts.owned);
        let rewrites = Self::sharing_rewrites(
            &sharing,
            MergeRecordType::Company,
            &facts.state.source_domains(),
            command.sharing_rules,
        )?;

        let survivor = targets.survivor();
        let mut changes =
            CompaniesRepositoryImpl::fold_companies(&mut *tx, team, merge_id, &facts.state).await?;
        let details = json!({
            "merge_id": merge_id,
            "record_type": targets.record_type().as_str(),
            "survivor_id": survivor,
            "merged_ids": targets.sources(),
            "choice": command.sharing_rules,
        });
        changes.extend(
            CompaniesRepositoryImpl::rewrite_merged_rules(
                &mut *tx, team, merge_id, &rewrites, &details,
            )
            .await?,
        );
        let (moved, company_written, company_deleted) = self
            .move_owned_rows(
                tx,
                scope,
                MergeRecordType::Company,
                targets,
                owned,
                &review.values,
            )
            .await?;
        changes.extend(moved);
        add_later_writes(
            &mut written,
            company_written,
            targets.sources(),
            &company_deleted,
        );

        let members = sqlx::query_scalar!(
            "SELECT user_id FROM team_user WHERE team_id = $1 ORDER BY user_id",
            team
        )
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let lists = saved_views_outbound::merge::retarget_crm_list_companies_in(
            &mut *tx,
            team,
            &members,
            targets.sources(),
            survivor,
        )
        .await
        .map_err(db)?;
        changes.extend(lists.into_iter().map(|list| {
            MergeChange::new(
                "saved_views",
                "saved_view",
                json!({ "id": list.view_id }),
                json!({ "config": list.previous_config, "revision": list.previous_revision }),
            )
        }));

        changes.extend(
            CompaniesRepositoryImpl::delete_merged_companies(&mut *tx, team, targets.sources())
                .await?,
        );
        let mut outcome = Self::conclude(tx, scope, targets, merge_id, &review, changes).await?;
        outcome.people_merges = people_merges;
        sharing_owners.extend(rewrites.iter().map(|(member, _)| SharingOwner {
            user_id: member.user_id.clone(),
            record_type: MergeRecordType::Company,
        }));
        Ok(Folded {
            outcome,
            written,
            deleted: company_deleted,
            sharing_owners,
        })
    }

    /// CRM lists hold companies only, so a contact merge leaves them alone.
    async fn commit_contact(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        scope: &MergeScope,
        command: &MergeCommand,
        merge_id: Uuid,
    ) -> Result<Folded, MergeError> {
        let team = scope.team_id;
        let actor = scope.actor.as_ref();
        let targets = &command.targets;
        let state =
            CompaniesRepositoryImpl::lock_contact_merge(&mut *tx, team, actor, targets).await?;
        let facts = contact_facts(&mut *tx, team, targets, state, true).await?;
        #[cfg(test)]
        if let Some(gate) = &self.after_sharing_lock {
            gate.entered.notify_one();
            gate.resume.notified().await;
        }
        let review = contact_review(targets, &facts);
        if review.preview.revision != command.revision {
            return Err(MergeError::PreviewStale);
        }
        if let Some(block) = review.preview.blocked.clone() {
            return Err(MergeError::Conflict(block));
        }
        self.fold_people(
            tx,
            scope,
            targets,
            command.sharing_rules,
            merge_id,
            &facts,
            &review,
            &facts.sharing,
        )
        .await
    }

    /// Fold a people merge whose contacts are locked and whose review still
    /// stands: the contacts, the sharing rules `sharing` holds as they are
    /// now, every owner's rows, then the merged contacts' deletion and the
    /// log. CRM lists hold companies only, so it leaves them alone.
    #[expect(
        clippy::too_many_arguments,
        reason = "one merge's locked facts, review and choices, as its callers read them"
    )]
    async fn fold_people(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        scope: &MergeScope,
        targets: &MergeTargets,
        choice: SharingRulesChoice,
        merge_id: Uuid,
        facts: &ContactFacts,
        review: &Review,
        sharing: &[MemberRules],
    ) -> Result<Folded, MergeError> {
        let team = scope.team_id;
        let rewrites = Self::sharing_rewrites(
            sharing,
            MergeRecordType::Contact,
            &facts.state.source_addresses(),
            choice,
        )?;

        let survivor = targets.survivor();
        let mut changes =
            CompaniesRepositoryImpl::fold_contacts(&mut *tx, team, merge_id, &facts.state).await?;
        let details = json!({
            "merge_id": merge_id,
            "record_type": targets.record_type().as_str(),
            "survivor_id": survivor,
            "merged_ids": targets.sources(),
            "choice": choice,
        });
        changes.extend(
            CompaniesRepositoryImpl::rewrite_merged_rules(
                &mut *tx, team, merge_id, &rewrites, &details,
            )
            .await?,
        );
        let (owned, written, deleted) = self
            .move_owned_rows(
                tx,
                scope,
                MergeRecordType::Contact,
                targets,
                &facts.owned,
                &review.values,
            )
            .await?;
        changes.extend(owned);
        changes.extend(
            CompaniesRepositoryImpl::delete_merged_contacts(
                &mut *tx,
                team,
                survivor,
                targets.sources(),
            )
            .await?,
        );
        let outcome = Self::conclude(tx, scope, targets, merge_id, review, changes).await?;
        Ok(Folded {
            outcome,
            written,
            deleted,
            sharing_owners: rewrites
                .iter()
                .map(|(member, _)| SharingOwner {
                    user_id: member.user_id.clone(),
                    record_type: MergeRecordType::Contact,
                })
                .collect(),
        })
    }
}

impl<Databases> RecordMergeRepository for PgRecordMergeRepository<Databases>
where
    Databases: DatabaseStorageTransactions<Transaction = Transaction<'static, Postgres>>,
{
    #[tracing::instrument(name = "crm.merge.preview_read", skip_all, fields(team_id = %scope.team_id), err)]
    async fn preview(
        &self,
        scope: &MergeScope,
        targets: &MergeTargets,
        keep_people: &[Uuid],
    ) -> Result<MergePreview, MergeError> {
        let mut tx = self.pool.begin().await.map_err(db)?;
        // One snapshot for every read, without taking a commit's locks.
        sqlx::query!("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // A demotion after the receipt was made still hides the review.
        still_admin(&mut tx, scope, false).await?;
        let team = scope.team_id;
        let actor = scope.actor.as_ref();
        let review = match targets.record_type() {
            MergeRecordType::Company => {
                let state =
                    CompaniesRepositoryImpl::company_merge_state(&mut tx, team, actor, targets)
                        .await?;
                let facts = company_facts(&mut tx, team, targets, state, false).await?;
                let people =
                    people_reviews(&mut tx, team, actor, &facts.state, keep_people, false).await?;
                company_review(targets, &facts, people.as_ref())
            }
            MergeRecordType::Contact => {
                let state =
                    CompaniesRepositoryImpl::contact_merge_state(&mut tx, team, actor, targets)
                        .await?;
                contact_review(
                    targets,
                    &contact_facts(&mut tx, team, targets, state, false).await?,
                )
            }
        };
        tx.rollback().await.map_err(db)?;
        Ok(review.preview)
    }

    #[tracing::instrument(name = "crm.merge.commit_write", skip_all, fields(team_id = %scope.team_id), err)]
    async fn commit(
        &self,
        scope: &MergeScope,
        command: &MergeCommand,
    ) -> Result<MergeCommitted, MergeError> {
        let record_type = command.targets.record_type();
        let fingerprint = plan::request_fingerprint(
            &command.targets,
            &command.revision,
            command.sharing_rules,
            &command.people,
        );
        let mut tx = self.pool.begin().await.map_err(db)?;
        // A slow merge fails instead of holding the team's CRM writers.
        sqlx::query!("SET LOCAL lock_timeout = '5s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query!("SET LOCAL statement_timeout = '60s'")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // Another request with this key waits here for the privacy lock, then
        // finds the committed merge instead of records already merged.
        CompaniesRepositoryImpl::lock_merge_privacy(&mut tx, scope.team_id).await?;
        if let Some(outcome) = replayed(&mut tx, scope, command.request_key, &fingerprint).await? {
            tx.rollback().await.map_err(db)?;
            return Ok(MergeCommitted {
                outcome,
                replayed: true,
                changed_properties: Vec::new(),
                sharing_owners: Vec::new(),
            });
        }

        // The receipt's role can be gone by now: a demotion committed before
        // this read stops the merge, and the row lock holds off a later one.
        still_admin(&mut tx, scope, true).await?;

        let merge_id = Uuid::now_v7();
        insert_merge(
            &mut tx,
            merge_id,
            scope,
            &command.targets,
            command.request_key,
            &fingerprint,
        )
        .await?;

        let folded = match record_type {
            MergeRecordType::Company => {
                self.commit_company(&mut tx, scope, command, merge_id)
                    .await?
            }
            MergeRecordType::Contact => {
                self.commit_contact(&mut tx, scope, command, merge_id)
                    .await?
            }
        };
        save_result(&mut tx, merge_id, &folded.outcome).await?;
        // Last, so a value, reference or cell attached while the merge ran
        // is refused rather than left on an id that no longer names a record.
        refuse_leftovers(&mut tx, record_type, command.targets.sources()).await?;
        // Each people merge as a people merge on its own checks.
        for people in &folded.outcome.people_merges {
            refuse_leftovers(&mut tx, MergeRecordType::Contact, &people.merged_ids).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(MergeCommitted {
            outcome: folded.outcome,
            replayed: false,
            changed_properties: folded.written,
            sharing_owners: folded.sharing_owners,
        })
    }
}

/// Adds a later fold's writes to those of the earlier folds of the same
/// commit. A row an earlier fold wrote can belong to a record the later fold
/// merged away: moved to the one kept, which the later fold reports again, or
/// deleted. A row both folds wrote is published once, with the later fold's
/// value against the value before the commit. Publish no update naming the
/// record merged away, nor any for a row that is gone.
fn add_later_writes(
    written: &mut Vec<ChangedEntityProperty>,
    later: Vec<ChangedEntityProperty>,
    merged: &[Uuid],
    deleted: &[Uuid],
) {
    written.retain(|row| !deleted.contains(&row.entity_property_id));
    let mut at: HashMap<Uuid, usize> = written
        .iter()
        .enumerate()
        .map(|(index, row)| (row.entity_property_id, index))
        .collect();
    for row in later {
        match at
            .get(&row.entity_property_id)
            .and_then(|&index| written.get_mut(index))
        {
            Some(earlier) => {
                let previous_value = earlier.previous_value.take().or(row.previous_value);
                *earlier = ChangedEntityProperty {
                    previous_value,
                    ..row
                };
            }
            None => {
                at.insert(row.entity_property_id, written.len());
                written.push(row);
            }
        }
    }
    let merged: Vec<String> = merged.iter().map(Uuid::to_string).collect();
    written.retain(|row| !merged.contains(&row.entity_id));
}

/// What a merge's fold committed, for the commit to report.
struct Folded {
    outcome: MergeOutcome,
    written: Vec<ChangedEntityProperty>,
    /// Property rows the fold deleted, which a merge folding several records
    /// in one commit must not report as written.
    deleted: Vec<Uuid>,
    sharing_owners: Vec<SharingOwner>,
}

/// The people merges a company commit runs, as the review it confirmed
/// listed them: none when nothing blocked it, else exactly one per group,
/// each group able to merge. A commit naming no people where they share an
/// address is refused as before.
/// Each with the revision of the people merge's review it confirmed.
fn confirmed_people(
    blocked: Option<&MergeBlock>,
    people: Option<PeopleReviews>,
    named: &[PeopleMergeChoice],
) -> Result<Vec<(MergeTargets, ContactFacts, String, SharingRulesChoice)>, MergeError> {
    let Some(block) = blocked else {
        return if named.is_empty() {
            Ok(Vec::new())
        } else {
            Err(MergeError::PreviewStale)
        };
    };
    let resolvable = matches!(block, MergeBlock::SameAddressPeople { .. }) && !named.is_empty();
    let Some(people) = people.filter(|people| resolvable && people.mergeable()) else {
        return Err(MergeError::Conflict(block.clone()));
    };
    let groups: Vec<plan::SameAddressGroup> = people
        .groups
        .iter()
        .map(|group| group.group.clone())
        .collect();
    if !plan::people_merges_match(&groups, named) {
        return Err(MergeError::PreviewStale);
    }
    Ok(people
        .groups
        .into_iter()
        .filter_map(|group| group.merge)
        .map(|(targets, facts, review)| {
            let choice = named
                .iter()
                .find(|merge| merge.targets.survivor() == targets.survivor())
                .map_or(SharingRulesChoice::Keep, |merge| merge.sharing_rules);
            (targets, facts, review.preview.revision, choice)
        })
        .collect())
}

/// Start a merge's log row; its result is written once it commits.
async fn insert_merge(
    conn: &mut PgConnection,
    merge_id: Uuid,
    scope: &MergeScope,
    targets: &MergeTargets,
    request_key: Uuid,
    fingerprint: &str,
) -> Result<(), MergeError> {
    sqlx::query!(
        r#"INSERT INTO crm_merges (id, team_id, user_id, record_type, request_key, request_fingerprint,
                                       survivor_id, source_ids, result)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, '{}'::jsonb)"#,
        merge_id,
        scope.team_id,
        scope.actor.as_ref(),
        targets.record_type().as_str(),
        request_key,
        fingerprint,
        targets.survivor(),
        targets.sources(),
    )
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// The merge's result, which a retry with its request key gets back.
async fn save_result(
    conn: &mut PgConnection,
    merge_id: Uuid,
    outcome: &MergeOutcome,
) -> Result<(), MergeError> {
    sqlx::query!(
        "UPDATE crm_merges SET result = $2 WHERE id = $1",
        merge_id,
        serde_json::to_value(outcome).map_err(|error| CrmError::StorageLayerError(error.into()))?,
    )
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Refuse a merge that would leave a value, reference or cell on an id that
/// no longer names a record: one attached while the merge ran.
async fn refuse_leftovers(
    conn: &mut PgConnection,
    record_type: MergeRecordType,
    sources: &[Uuid],
) -> Result<(), MergeError> {
    if sources.is_empty() {
        return Ok(());
    }
    let text: Vec<String> = sources.iter().map(Uuid::to_string).collect();
    let property = property_type(record_type);
    if property_merge::values_remain_in(&mut *conn, property, &text)
        .await
        .map_err(db)?
    {
        return Err(MergeError::PreviewStale);
    }
    let referenced = !property_merge::referencing_rows_in(&mut *conn, property, &text)
        .await
        .map_err(db)?
        .is_empty();
    let named = !pipeline_cells(&mut *conn, sources).await?.is_empty()
        || !database_cells(&mut *conn, sources).await?.is_empty();
    if referenced || named {
        return Err(MergeError::PreviewStale);
    }
    Ok(())
}

/// Notices through the notification service, one per member, from no one:
/// what changed is the member's own sharing, not something the admin shares.
/// Each is filed under the team, the entity the inbox lists team notices
/// under while the member belongs to it.
pub struct SharingNotices<I>(pub Arc<I>);

#[async_trait::async_trait]
impl<I: notification_core::service::NotificationIngress>
    crm_core::record_merge::service::MergeNotices for SharingNotices<I>
{
    #[tracing::instrument(name = "crm.merge.sharing_notices", skip_all, fields(team_id = %team_id, merge_id = %merge_id, owners = owners.len(), failed = tracing::field::Empty))]
    async fn sharing_rules_changed(&self, team_id: Uuid, merge_id: Uuid, owners: &[SharingOwner]) {
        let mut failed = 0usize;
        for SharingOwner {
            user_id: owner,
            record_type,
        } in owners
        {
            let reason = match record_type {
                MergeRecordType::Company => {
                    model_notifications::CrmEmailSharingChangeReason::CompaniesMerged
                }
                MergeRecordType::Contact => {
                    model_notifications::CrmEmailSharingChangeReason::ContactsMerged
                }
            };
            let Ok(recipient) = macro_user_id::user_id::MacroUserIdStr::parse_from_str(owner)
            else {
                failed += 1;
                tracing::warn!("a merge's sharing notice has no valid recipient");
                continue;
            };
            let request = notification_core::models::SendNotificationRequestBuilder {
                notification_entity: entity_kind::EntityType::Team
                    .with_entity_string(team_id.to_string()),
                secondary_notification_entity: None,
                sender_id: None,
                recipient_ids: std::collections::HashSet::from([recipient]),
                notification: model_notifications::CrmEmailSharingChangedMetadata {
                    team_id,
                    reason,
                    trashed_companies: None,
                    trashed_contacts: None,
                },
            }
            // One per member per merge, however often it is sent.
            .into_request_with_id(Uuid::new_v5(&merge_id, owner.as_bytes()))
            .with_conn_gateway();
            if let Err(error) = self.0.send_notification(request).await {
                failed += 1;
                tracing::warn!(error = ?error, "failed to send a merge's sharing notice");
            }
        }
        tracing::Span::current().record("failed", failed);
    }
}

#[async_trait::async_trait]
impl<I: notification_core::service::NotificationIngress>
    crm_core::mailbox_removal::service::RemovalNotices for SharingNotices<I>
{
    #[tracing::instrument(name = "crm.mailbox_removal.sharing_notice", skip_all, fields(team_id = %team_id, companies = trashed.companies, contacts = trashed.contacts))]
    async fn sharing_stopped(
        &self,
        team_id: Uuid,
        member: &str,
        key: Uuid,
        trashed: crm_core::mailbox_removal::TrashedCounts,
    ) {
        let Ok(recipient) = macro_user_id::user_id::MacroUserIdStr::parse_from_str(member) else {
            tracing::warn!("a stopped mailbox's notice has no valid recipient");
            return;
        };
        let request = notification_core::models::SendNotificationRequestBuilder {
            notification_entity: entity_kind::EntityType::Team
                .with_entity_string(team_id.to_string()),
            secondary_notification_entity: None,
            sender_id: None,
            recipient_ids: std::collections::HashSet::from([recipient]),
            notification: model_notifications::CrmEmailSharingChangedMetadata {
                team_id,
                reason: model_notifications::CrmEmailSharingChangeReason::StoppedByAdmin,
                trashed_companies: Some(trashed.companies),
                trashed_contacts: Some(trashed.contacts),
            },
        }
        .into_request_with_id(Uuid::new_v5(&key, member.as_bytes()))
        .with_conn_gateway();
        if let Err(error) = self.0.send_notification(request).await {
            tracing::warn!(error = ?error, "failed to send a stopped mailbox's notice");
        }
    }
}

/// Pipeline grants as the pipeline list reads them.
pub struct PipelineGrants<A>(pub Arc<A>);

#[async_trait::async_trait]
impl<A: entity_access_core::ports::AccessiblePipelines>
    crm_core::record_merge::service::MergePipelineAccess for PipelineGrants<A>
{
    async fn readable(
        &self,
        user: &macro_user_id::user_id::MacroUserIdStr<'static>,
        pipelines: &[Uuid],
    ) -> Result<std::collections::HashSet<Uuid>, MergeError> {
        let grants = self
            .0
            .pipelines_access(user, pipelines)
            .await
            .map_err(|error| CrmError::StorageLayerError(anyhow::anyhow!(error)))?;
        Ok(grants.into_keys().collect())
    }
}

/// Entity access as the properties API decides it before showing an
/// entity's properties. A failed check counts as no access, so a review
/// never counts what it couldn't confirm.
pub struct ReferenceGrants<A>(
    pub properties_outbound::permission_service::PermissionServiceImpl<A>,
);

impl<A: entity_access_core::ports::EntityAccessService> ReferenceGrants<A> {
    /// Check access through `access`, reading owners from `pool`.
    pub fn new(pool: PgPool, access: Arc<A>) -> Self {
        Self(properties_outbound::permission_service::PermissionServiceImpl::new(pool, access))
    }
}

#[async_trait::async_trait]
impl<A: entity_access_core::ports::EntityAccessService>
    crm_core::record_merge::service::MergeReferenceAccess for ReferenceGrants<A>
{
    #[tracing::instrument(name = "crm.merge.reference_access", skip_all, fields(entities = entities.len(), readable = tracing::field::Empty))]
    async fn readable(
        &self,
        user: &macro_user_id::user_id::MacroUserIdStr<'static>,
        entities: &[(PropertyEntityType, String)],
    ) -> Result<std::collections::HashSet<(PropertyEntityType, String)>, MergeError> {
        use properties_core::ports::PermissionService;
        let mut readable = std::collections::HashSet::new();
        for chunk in entities.chunks(8) {
            let checks = futures::future::join_all(chunk.iter().map(|(entity_type, entity_id)| {
                self.0.mint_view_receipt(
                    Some(user),
                    entity_id,
                    properties_core::model::canonical_entity_type(*entity_type),
                )
            }))
            .await;
            for ((entity_type, entity_id), check) in chunk.iter().zip(checks) {
                if check.is_ok() {
                    readable.insert((*entity_type, entity_id.clone()));
                }
            }
        }
        tracing::Span::current().record("readable", readable.len());
        Ok(readable)
    }
}

/// Merging is on only for users the rollout flag names. Missing or failed
/// flags keep it off.
pub struct FlaggedMerge<F>(pub F);

impl<F> std::fmt::Debug for FlaggedMerge<F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FlaggedMerge").finish_non_exhaustive()
    }
}

#[async_trait::async_trait]
impl<F: feature_flags_core::FeatureFlags + Send + Sync> crm_core::record_merge::service::MergeGate
    for FlaggedMerge<F>
{
    #[tracing::instrument(name = "crm.merge.availability", skip_all, fields(outcome = tracing::field::Empty))]
    async fn enabled_for(
        &self,
        user: macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<bool, MergeError> {
        let span = tracing::Span::current();
        match self.0.load(&user).await {
            Ok(flags) => {
                let enabled = flags.is_enabled(crm_core::record_merge::MERGE_FLAG);
                span.record("outcome", if enabled { "on" } else { "off" });
                Ok(enabled)
            }
            // An unread flag is not an off one: the caller tries again.
            Err(error) => {
                span.record("outcome", "unknown");
                tracing::warn!(error = ?error, "failed to load the merge flag");
                Err(MergeError::AvailabilityUnknown)
            }
        }
    }
}

/// Publishes the property rows a merge wrote, as the property service does
/// after its own writes, so search and open lists catch up. The events carry
/// no actor: a merge's rewrites are not edits anyone's activity should show.
pub struct PropertyMergeEffects<Broker>(pub Broker);

impl<Broker> crm_core::record_merge::service::MergeEffects for PropertyMergeEffects<Broker>
where
    Broker: macro_event_broker_core::MacroEventBroker + Send + Sync,
{
    fn properties_changed(&self, changes: &[ChangedEntityProperty]) {
        use {
            properties_core::events::EntityPropertyUpdatedMetadata,
            properties_core::events::PropertyMacroEvent,
        };
        for change in changes {
            let event =
                PropertyMacroEvent::entity_property_updated(EntityPropertyUpdatedMetadata {
                    entity_property_id: change.entity_property_id,
                    entity_id: change.entity_id.clone(),
                    entity_type: change.entity_type,
                    property_definition_id: change.property_definition_id,
                    actor_user_id: None,
                    actor: None,
                    on_behalf_of: None,
                    source: None,
                    inherited_from_project: None,
                    value: change.value.clone(),
                    previous_value: change.previous_value.clone(),
                    updated_at: change.updated_at,
                });
            drop(self.0.send_event(&event).inspect_err(|error| {
                tracing::error!(error = ?error, "failed to schedule a merged property's event");
            }));
        }
    }
}
