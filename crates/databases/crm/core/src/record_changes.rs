//! Telling a record's viewers that its own fields changed, or that it was
//! archived or restored.

use macro_user_id::user_id::MacroUserIdStr;

use super::{
    companies_repo::CompaniesRepository, company_metadata_resolver::CompanyMetadataResolver,
    model::CrmCompanyContactsQuery, service::CrmServiceImpl,
};

/// The most people an archive or restore of one company tells their viewers
/// about one by one. Every person costs a message per viewer, so a larger
/// company is told only as itself, and its viewers' open people read again.
pub const MAX_PEOPLE_TOLD: usize = 50;

/// A record whose own fields changed, as opposed to its custom properties,
/// which announce themselves as property events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangedRecord {
    /// A company: its name, logo, domains or email sync.
    Company(uuid::Uuid),
    /// A person: their name, role, addresses, phones, LinkedIn or company.
    Contact(uuid::Uuid),
}

/// The users who could see a record at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordViewers {
    /// The record.
    pub record: ChangedRecord,
    /// Who could see it.
    pub users: Vec<MacroUserIdStr<'static>>,
}

/// Tells the people who can see a record now that it changed, so the lists
/// and records they have open read it again. Every writer of a record's own
/// fields calls it once the write commits.
///
/// Best effort, off the caller's task: a write never waits for it or fails
/// with it, and a viewer who misses one sees the change on their next read.
/// Only [`Self::viewers`], which an archive reads before it commits, is
/// awaited.
// `async_trait`: the service holds it as `Arc<dyn RecordChanges>`.
#[async_trait::async_trait]
pub trait RecordChanges: std::fmt::Debug + Send + Sync {
    /// Tell the viewers of `record`.
    fn record_changed(&self, record: ChangedRecord);

    /// Who can see each of `records` now. Records whose viewers can't be read
    /// are left out.
    async fn viewers(&self, records: &[ChangedRecord]) -> Vec<RecordViewers>;

    /// Tell the viewers of `records`, which an archive or restore just
    /// changed: those who can see them now get them as they are, and those
    /// in `viewers_before` who no longer can are told to drop them.
    fn visibility_changed(&self, records: Vec<ChangedRecord>, viewers_before: Vec<RecordViewers>);

    /// Tell the viewers of `company`, whose visibility just changed, and of
    /// its `people`, who follow it: those who can see them now get them as
    /// they are, and those in `viewers_before`, the company's, who no longer
    /// can see the company are told to drop it and its people.
    fn company_visibility_changed(
        &self,
        company: uuid::Uuid,
        people: Vec<uuid::Uuid>,
        viewers_before: Vec<MacroUserIdStr<'static>>,
    );
}

impl<CR, R> CrmServiceImpl<CR, R>
where
    CR: CompaniesRepository,
    R: CompanyMetadataResolver,
{
    /// Call after the write to `record` committed.
    pub(crate) fn record_changed(&self, record: ChangedRecord) {
        if let Some(changes) = &self.record_changes {
            changes.record_changed(record);
        }
    }

    /// The records an archive or restore of a company changes: the company
    /// and every person in it visible to `actor`, since the write sets them
    /// all, or the company alone past [`MAX_PEOPLE_TOLD`] people. Empty when no
    /// one is told.
    pub(crate) async fn company_and_its_people(
        &self,
        team_id: &uuid::Uuid,
        company_id: uuid::Uuid,
        actor: Option<&str>,
    ) -> Vec<ChangedRecord> {
        if self.record_changes.is_none() {
            return Vec::new();
        }
        let company = vec![ChangedRecord::Company(company_id)];
        let mut people = Vec::new();
        for archived in [false, true] {
            let query = CrmCompanyContactsQuery {
                archived,
                search: String::new(),
                cursor: None,
                limit: (MAX_PEOPLE_TOLD + 1) as i64,
            };
            match self
                .companies_repository
                .list_company_contacts_page_for_viewer(team_id, &company_id, true, actor, &query)
                .await
            {
                Ok(page) => people.extend(
                    page.contacts
                        .into_iter()
                        .map(|contact| ChangedRecord::Contact(contact.id)),
                ),
                Err(error) => {
                    tracing::warn!(error = ?error, "failed to list the people an archive changes");
                    return company;
                }
            }
            if people.len() > MAX_PEOPLE_TOLD {
                tracing::info!(
                    crm.record_id = %company_id,
                    "archive or restore tells only the company: it has more people than are told one by one"
                );
                return company;
            }
        }
        [company, people].concat()
    }

    /// Who can see `records` before an archive takes them from some of their
    /// viewers. A restore takes them from no one.
    pub(crate) async fn viewers_before(
        &self,
        records: &[ChangedRecord],
        hidden: bool,
    ) -> Vec<RecordViewers> {
        match &self.record_changes {
            Some(changes) if hidden && !records.is_empty() => changes.viewers(records).await,
            _ => Vec::new(),
        }
    }

    /// Call after a change of `company`'s visibility committed.
    pub(crate) fn company_visibility_changed(
        &self,
        company: uuid::Uuid,
        people: Vec<uuid::Uuid>,
        viewers_before: Vec<MacroUserIdStr<'static>>,
    ) {
        if let Some(changes) = &self.record_changes {
            changes.company_visibility_changed(company, people, viewers_before);
        }
    }

    /// Call after the archive or restore of `records` committed.
    pub(crate) fn visibility_changed(
        &self,
        records: Vec<ChangedRecord>,
        viewers_before: Vec<RecordViewers>,
    ) {
        if let Some(changes) = &self.record_changes
            && !records.is_empty()
        {
            changes.visibility_changed(records, viewers_before);
        }
    }
}
