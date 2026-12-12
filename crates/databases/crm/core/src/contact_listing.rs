//! Viewer-scoped contact listings and their pagination contract.

use filter_ast::Expr;
use item_filters::ast::crm_contact::CrmContactLiteral;
use uuid::Uuid;

use super::companies_repo::{CrmCompanyListSort, CrmCompanySoupCursor};
use super::service::MAX_CONTACT_SEARCH_LIMIT;

pub use super::model::CrmContactForSoup;

/// Filtering and ordering applied to an authorized contact listing.
#[derive(Debug, Clone)]
pub struct CrmContactListQuery {
    /// Predicates over authorized records, evaluated before deduplication.
    pub filter: Expr<CrmContactLiteral>,
    /// Timestamp ordering, using first/last interaction for created/updated
    /// sorts, or the name the list shows.
    pub sort: CrmCompanyListSort,
    /// Seek strictly past this position and record ID after deduplication.
    pub cursor: Option<CrmCompanySoupCursor>,
    /// Whether a timestamp sort runs oldest first; a name sort carries its
    /// own direction.
    pub ascending: bool,
    /// Maximum records returned, bounded by the domain service.
    pub limit: u16,
    /// Who reads the listing, which bounds `limit` and decides what is read
    /// of each record.
    pub listing: CrmContactListing,
}

/// Most contacts one read of the cache sync's contact lanes returns.
pub const MAX_CONTACT_SYNC_CHUNK: u16 = 5_000;

/// Who reads a contact listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrmContactListing {
    /// A page someone sees: every field, at most [`MAX_CONTACT_SEARCH_LIMIT`]
    /// records.
    Page,
    /// A read of a cache sync lane: every field, at most
    /// [`MAX_CONTACT_SYNC_CHUNK`] records.
    SyncChunk,
    /// A read of a cache sync membership listing, which needs each record's
    /// id and timestamps only: no company name, emails, phones or company
    /// domain emails, at most [`MAX_CONTACT_SYNC_CHUNK`] records.
    SyncMembership,
}

impl CrmContactListing {
    /// The most records one read returns.
    pub fn max_limit(self) -> u16 {
        match self {
            Self::Page => MAX_CONTACT_SEARCH_LIMIT,
            Self::SyncChunk | Self::SyncMembership => MAX_CONTACT_SYNC_CHUNK,
        }
    }
}

/// Authorized scope chosen by the CRM service, never by a query filter.
#[derive(Debug, Clone, Copy)]
pub enum CrmContactListScope<'a> {
    /// Every team where the viewer currently has CRM access. Hidden access is
    /// checked separately against the viewer's role on each owning team.
    Viewer(&'a str),
    /// A verified team-scoped bot receipt, restricted to that team's records.
    Team {
        /// Team encoded by the verified receipt.
        team_id: Uuid,
        /// Whether that receipt permits hidden records.
        include_hidden: bool,
    },
}

/// Exact ID hydration keeps each requested team record, even if emails match.
pub fn contact_ids_only(filter: &Expr<CrmContactLiteral>) -> bool {
    match filter {
        Expr::Literal(CrmContactLiteral::Id(_)) => true,
        Expr::Or(a, b) => contact_ids_only(a) && contact_ids_only(b),
        _ => false,
    }
}

/// A query must explicitly address hidden state to include hidden rows.
pub fn contact_hidden_requested(filter: &Expr<CrmContactLiteral>) -> bool {
    match filter {
        Expr::Literal(CrmContactLiteral::Hidden(_)) => true,
        Expr::And(a, b) | Expr::Or(a, b) => {
            contact_hidden_requested(a) || contact_hidden_requested(b)
        }
        Expr::Not(a) => contact_hidden_requested(a),
        _ => false,
    }
}
