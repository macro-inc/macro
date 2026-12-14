//! Telling a record's viewers that its own fields changed, or that it was
//! archived or restored.

use macro_user_id::{cowlike::CowLike as _, user_id::MacroUserIdStr};

use super::{
    companies_repo::CompaniesRepository, company_metadata_resolver::CompanyMetadataResolver,
    service::CrmServiceImpl,
};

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

    /// Tell the viewers of each of `records`, as [`Self::record_changed`]
    /// does for one.
    fn records_changed(&self, records: Vec<ChangedRecord>) {
        for record in records {
            self.record_changed(record);
        }
    }

    /// Tell the viewers of `records`, which a create just made (a company and
    /// the person filed under it at once, say), as [`Self::records_changed`]
    /// does for changed ones: lists open elsewhere show them without a reload.
    fn records_created(&self, records: Vec<ChangedRecord>) {
        self.records_changed(records);
    }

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

/// Each of `people`, private records, as seen by its owner alone. Owners
/// that aren't user ids are left out.
pub(crate) fn seen_by_owners(people: &[(uuid::Uuid, String)]) -> Vec<RecordViewers> {
    people
        .iter()
        .filter_map(|(id, owner)| {
            Some(RecordViewers {
                record: ChangedRecord::Contact(*id),
                users: vec![MacroUserIdStr::parse_from_str(owner).ok()?.into_owned()],
            })
        })
        .collect()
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

    /// Call after the create of `records` committed. A replayed create,
    /// which returns the record it made before, tells its viewers again.
    pub(crate) fn records_created(&self, records: Vec<ChangedRecord>) {
        if let Some(changes) = &self.record_changes
            && !records.is_empty()
        {
            changes.records_created(records);
        }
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

    /// Call after a company's archive or restore committed, for the private
    /// `people` at it, each with their owner: an archive may take them from
    /// that owner, a restore gives them back.
    pub(crate) fn owned_people_changed(&self, people: Vec<(uuid::Uuid, String)>, hidden: bool) {
        let viewers_before = if hidden {
            seen_by_owners(&people)
        } else {
            Vec::new()
        };
        self.visibility_changed(
            people
                .into_iter()
                .map(|(id, _)| ChangedRecord::Contact(id))
                .collect(),
            viewers_before,
        );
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
