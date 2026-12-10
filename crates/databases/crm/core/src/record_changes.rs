//! Telling a record's viewers that its own fields changed.

use super::{
    companies_repo::CompaniesRepository, company_metadata_resolver::CompanyMetadataResolver,
    service::CrmServiceImpl,
};

/// A record whose own fields changed, as opposed to its custom properties,
/// which announce themselves as property events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangedRecord {
    /// A company: its name, logo, domains or email sync.
    Company(uuid::Uuid),
    /// A person: their name, role, addresses, phones, LinkedIn or company.
    Contact(uuid::Uuid),
}

/// Tells the people who can see a record now that it changed, so the lists
/// and records they have open read it again. Every writer of a record's own
/// fields calls it once the write commits.
///
/// Best effort, off the caller's task: a write never waits for it or fails
/// with it, and a viewer who misses one sees the change on their next read.
pub trait RecordChanges: std::fmt::Debug + Send + Sync {
    /// Tell the viewers of `record`.
    fn record_changed(&self, record: ChangedRecord);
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
}
