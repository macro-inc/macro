use std::sync::Arc;

use async_graphql::{Enum, ID, InputObject, SimpleObject};
use entity_access_core::ports::EntityAccessService;
use entity_kind::EntityType;
use graphql_entity_mutation::GraphqlEntityMutationResult;
use graphql_soup::SoupEntityEdges;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;
use {
    crm_core::auth::CrmTeamReceipt, crm_core::mailbox_removal::RemovalCommand,
    crm_core::mailbox_removal::RemovalError, crm_core::mailbox_removal::RemovalOutcome,
    crm_core::mailbox_removal::RemovedRecord, crm_core::mailbox_removal::RestoreConflict,
    crm_core::mailbox_removal::RestoreConflictReason, crm_core::mailbox_removal::RestoreOutcome,
    crm_core::mailbox_removal::deletion::DeletionCommand,
    crm_core::mailbox_removal::deletion::DeletionOutcome,
    crm_core::mailbox_removal::service::MailboxRemovals,
};

use super::{WriteFuture, coded_error, parse_id};

/// Remove the companies and people a preview counted for one mailbox.
#[derive(InputObject)]
pub(super) struct RemoveCrmMailboxRecordsInput {
    /// The mailbox.
    pub(super) link_id: ID,
    /// The preview's revision.
    revision: String,
    /// The same key for every delivery of this removal.
    request_key: ID,
}

/// The kind of a record in the CRM Trash.
#[derive(Clone, Copy, Enum, Eq, PartialEq)]
enum CrmTrashRecordType {
    /// A company.
    Company,
    /// A person.
    Contact,
}

/// Why a restore left a record in the CRM Trash out.
#[derive(Clone, Copy, Enum, Eq, PartialEq)]
enum CrmTrashConflictReason {
    /// A company in CRM has one of the company's domains now.
    DomainInUse,
    /// Someone in CRM has one of the person's addresses now.
    AddressInUse,
    /// The person's company stayed out.
    CompanyLeftOut,
}

/// A record a restore left out.
#[derive(SimpleObject)]
struct CrmTrashRestoreConflict {
    /// Its kind.
    record_type: CrmTrashRecordType,
    /// Its id.
    id: ID,
    /// Why it stayed out.
    reason: CrmTrashConflictReason,
}

impl From<RestoreConflict> for CrmTrashRestoreConflict {
    fn from(conflict: RestoreConflict) -> Self {
        let (record_type, id) = match conflict.record {
            RemovedRecord::Company { id } => (CrmTrashRecordType::Company, id),
            RemovedRecord::Contact { id } => (CrmTrashRecordType::Contact, id),
        };
        Self {
            record_type,
            id: ID(id.to_string()),
            reason: match conflict.reason {
                RestoreConflictReason::DomainInUse => CrmTrashConflictReason::DomainInUse,
                RestoreConflictReason::AddressInUse => CrmTrashConflictReason::AddressInUse,
                RestoreConflictReason::CompanyLeftOut => CrmTrashConflictReason::CompanyLeftOut,
            },
        }
    }
}

/// A record to delete into, or restore from, the CRM Trash.
#[derive(InputObject)]
struct CrmTrashRecordInput {
    /// Its kind.
    record_type: CrmTrashRecordType,
    /// Its id.
    id: ID,
}

/// Restore records from one removal in the CRM Trash.
#[derive(InputObject)]
pub(super) struct RestoreCrmTrashRecordsInput {
    /// The removal.
    pub(super) removal_id: ID,
    /// The records to restore; every record of the removal when omitted.
    records: Option<Vec<CrmTrashRecordInput>>,
}

/// Delete the companies and people a preview counted into the CRM Trash.
#[derive(InputObject)]
pub(super) struct DeleteCrmRecordsInput {
    /// The records the preview named. A company takes its people.
    records: Vec<CrmTrashRecordInput>,
    /// The preview's revision.
    revision: String,
    /// The same key for every delivery of this deletion.
    request_key: ID,
    /// Block mail from the preview's domains until the deletion is restored.
    #[graphql(default)]
    block_domains: bool,
}

/// A deletion's identity and cache effects.
#[derive(SimpleObject)]
pub(super) struct CrmRecordDeletionPayload<E: SoupEntityEdges> {
    /// The deletion in the Trash.
    removal_id: ID,
    /// Deleted companies.
    company_ids: Vec<ID>,
    /// Deleted people, those of deleted companies included.
    contact_ids: Vec<ID>,
    /// Domains it blocked mail from.
    blocked_domains: Vec<String>,
    /// Tombstones for every deleted record.
    result: GraphqlEntityMutationResult<E>,
}

impl<E: SoupEntityEdges> From<DeletionOutcome> for CrmRecordDeletionPayload<E> {
    fn from(outcome: DeletionOutcome) -> Self {
        Self {
            removal_id: ID(outcome.removal_id.to_string()),
            company_ids: ids(&outcome.companies),
            contact_ids: ids(&outcome.contacts),
            result: GraphqlEntityMutationResult::from_updated_and_deleted_entities(
                [],
                entities(&outcome.companies, &outcome.contacts),
            ),
            blocked_domains: outcome.blocked_domains,
        }
    }
}

fn trash_records(records: &[CrmTrashRecordInput]) -> async_graphql::Result<Vec<RemovedRecord>> {
    records
        .iter()
        .map(|record| {
            let id = parse_id(&record.id, "records")?;
            Ok(match record.record_type {
                CrmTrashRecordType::Company => RemovedRecord::Company { id },
                CrmTrashRecordType::Contact => RemovedRecord::Contact { id },
            })
        })
        .collect()
}

/// A removal's identity and cache effects.
#[derive(SimpleObject)]
pub(super) struct CrmMailboxRemovalPayload<E: SoupEntityEdges> {
    /// The removal in the Trash; null when nothing could go.
    removal_id: Option<ID>,
    /// Whether this request stopped the mailbox sharing first.
    stopped_sharing: bool,
    /// Removed companies.
    company_ids: Vec<ID>,
    /// Removed people.
    contact_ids: Vec<ID>,
    /// Tombstones for every removed record.
    result: GraphqlEntityMutationResult<E>,
}

impl<E: SoupEntityEdges> From<RemovalOutcome> for CrmMailboxRemovalPayload<E> {
    fn from(outcome: RemovalOutcome) -> Self {
        Self {
            removal_id: outcome.removal_id.map(|id| ID(id.to_string())),
            stopped_sharing: outcome.stopped_sharing,
            company_ids: ids(&outcome.companies),
            contact_ids: ids(&outcome.contacts),
            result: GraphqlEntityMutationResult::from_updated_and_deleted_entities(
                [],
                entities(&outcome.companies, &outcome.contacts),
            ),
        }
    }
}

/// A restore's counts and cache effects.
#[derive(SimpleObject)]
pub(super) struct CrmTrashRestorePayload<E: SoupEntityEdges> {
    /// Companies back in CRM.
    restored_company_ids: Vec<ID>,
    /// People back in CRM.
    restored_contact_ids: Vec<ID>,
    /// Companies left out because CRM holds their domain again.
    skipped_companies: u32,
    /// People left out because CRM holds their address again, or their
    /// company was left out.
    skipped_contacts: u32,
    /// Companies still in the Trash.
    remaining_companies: u32,
    /// People still in the Trash.
    remaining_contacts: u32,
    /// Each record left out, and why. A deletion's stay in the Trash.
    conflicts: Vec<CrmTrashRestoreConflict>,
    /// Rows for every restored record.
    result: GraphqlEntityMutationResult<E>,
}

impl<E: SoupEntityEdges> From<RestoreOutcome> for CrmTrashRestorePayload<E> {
    fn from(outcome: RestoreOutcome) -> Self {
        Self {
            restored_company_ids: ids(&outcome.restored_companies),
            restored_contact_ids: ids(&outcome.restored_contacts),
            skipped_companies: outcome.skipped_companies,
            skipped_contacts: outcome.skipped_contacts,
            remaining_companies: outcome.remaining_companies,
            remaining_contacts: outcome.remaining_contacts,
            conflicts: outcome.conflicts.into_iter().map(Into::into).collect(),
            result: GraphqlEntityMutationResult::from_updated_entities(entities(
                &outcome.restored_companies,
                &outcome.restored_contacts,
            )),
        }
    }
}

fn ids(ids: &[Uuid]) -> Vec<ID> {
    ids.iter().map(|id| ID(id.to_string())).collect()
}

fn entities<'a>(
    companies: &'a [Uuid],
    contacts: &'a [Uuid],
) -> impl Iterator<Item = entity_kind::Entity<'static>> + 'a {
    companies
        .iter()
        .map(|id| EntityType::CrmCompany.with_entity_string(id.to_string()))
        .chain(
            contacts
                .iter()
                .map(|id| EntityType::CrmContact.with_entity_string(id.to_string())),
        )
}

pub(super) trait CrmRemovalWriteApi: Send + Sync {
    fn remove(
        &self,
        viewer: MacroUserIdStr<'static>,
        input: RemoveCrmMailboxRecordsInput,
    ) -> WriteFuture<'_, RemovalOutcome>;

    fn restore(
        &self,
        viewer: MacroUserIdStr<'static>,
        input: RestoreCrmTrashRecordsInput,
    ) -> WriteFuture<'_, RestoreOutcome>;

    fn delete(
        &self,
        viewer: MacroUserIdStr<'static>,
        input: DeleteCrmRecordsInput,
    ) -> WriteFuture<'_, DeletionOutcome>;
}

pub(super) struct CrmRemovalWriteAdapter<R, A> {
    pub(super) removals: Arc<R>,
    pub(super) access: Arc<A>,
}

impl<R: MailboxRemovals, A: EntityAccessService> CrmRemovalWriteAdapter<R, A> {
    async fn receipt(
        &self,
        viewer: MacroUserIdStr<'static>,
    ) -> async_graphql::Result<CrmTeamReceipt<entity_access_core::models::MemberTeamRole>> {
        CrmTeamReceipt::for_user(self.access.as_ref(), viewer)
            .await
            .map_err(|error| super::access_error(error, "removal_permission_required"))
    }
}

impl<R: MailboxRemovals, A: EntityAccessService> CrmRemovalWriteApi
    for CrmRemovalWriteAdapter<R, A>
{
    fn remove(
        &self,
        viewer: MacroUserIdStr<'static>,
        input: RemoveCrmMailboxRecordsInput,
    ) -> WriteFuture<'_, RemovalOutcome> {
        Box::pin(async move {
            let command = RemovalCommand {
                link_id: parse_id(&input.link_id, "linkId")?,
                revision: input.revision,
                request_key: parse_id(&input.request_key, "requestKey")?,
            };
            let receipt = self.receipt(viewer).await?;
            self.removals
                .remove(&receipt, &command)
                .await
                .map_err(removal_error)
        })
    }

    fn restore(
        &self,
        viewer: MacroUserIdStr<'static>,
        input: RestoreCrmTrashRecordsInput,
    ) -> WriteFuture<'_, RestoreOutcome> {
        Box::pin(async move {
            let removal_id = parse_id(&input.removal_id, "removalId")?;
            let records = input.records.as_deref().map(trash_records).transpose()?;
            let receipt = self.receipt(viewer).await?;
            self.removals
                .restore(&receipt, removal_id, records.as_deref())
                .await
                .map_err(removal_error)
        })
    }

    fn delete(
        &self,
        viewer: MacroUserIdStr<'static>,
        input: DeleteCrmRecordsInput,
    ) -> WriteFuture<'_, DeletionOutcome> {
        Box::pin(async move {
            let command = DeletionCommand {
                records: trash_records(&input.records)?,
                revision: input.revision,
                request_key: parse_id(&input.request_key, "requestKey")?,
                block_domains: input.block_domains,
            };
            let receipt = self.receipt(viewer).await?;
            self.removals
                .delete(&receipt, &command)
                .await
                .map_err(removal_error)
        })
    }
}

fn removal_error(error: RemovalError) -> async_graphql::Error {
    let code = error.code();
    if code == "storage_error" {
        tracing::error!(?error, "CRM Trash write failed");
        return coded_error("CRM Trash write failed", code);
    }
    coded_error(error.to_string(), code)
}
