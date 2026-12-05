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
    crm_core::mailbox_removal::RemovedRecord, crm_core::mailbox_removal::RestoreOutcome,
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

/// A record to restore from the CRM Trash.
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
            let records = input
                .records
                .map(|records| {
                    records
                        .iter()
                        .map(|record| {
                            let id = parse_id(&record.id, "records")?;
                            Ok(match record.record_type {
                                CrmTrashRecordType::Company => RemovedRecord::Company { id },
                                CrmTrashRecordType::Contact => RemovedRecord::Contact { id },
                            })
                        })
                        .collect::<async_graphql::Result<Vec<_>>>()
                })
                .transpose()?;
            let receipt = self.receipt(viewer).await?;
            self.removals
                .restore(&receipt, removal_id, records.as_deref())
                .await
                .map_err(removal_error)
        })
    }
}

fn removal_error(error: RemovalError) -> async_graphql::Error {
    let code = error.code();
    if code == "storage_error" {
        tracing::error!(?error, "CRM mailbox removal failed");
        return coded_error("CRM mailbox removal failed", code);
    }
    coded_error(error.to_string(), code)
}
