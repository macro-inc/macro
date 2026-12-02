//! The adapters the search routes read through, as one type the host picks.

use crate::agent_session::AgentSessionSearchSource;
use crate::content::ContentIndex;
use crate::email_search::EmailSearchSource;
use crate::operator_names::OperatorNameSource;

/// The outbound adapters behind the search routes. The host builds one value
/// holding the handles they read through and puts it in the route state.
pub trait SearchAdapters: Clone + Send + Sync + 'static {
    /// Resolves the caller's team membership to mint CRM capability receipts.
    type TeamAccess: entity_access_core::ports::EntityAccessService;
    /// Reads the email threads a search's filters reach.
    type Emails: EmailSearchSource + Send + Sync;
    /// Reads what the names typed into search operators name.
    type OperatorNames: OperatorNameSource;
    /// Reads the agent sessions the caller may search.
    type AgentSessions: AgentSessionSearchSource + Send + Sync;
    /// Why a content index query failed.
    type IndexError: Send;
    /// The content index.
    type Content<'a>: ContentIndex<Error = Self::IndexError>
    where
        Self: 'a;

    /// The email thread reads for one request.
    fn emails(&self) -> Self::Emails;

    /// The operator name reads for one request.
    fn operator_names(&self) -> Self::OperatorNames;

    /// The agent session reads for one request.
    fn agent_sessions(&self) -> Self::AgentSessions;

    /// The content index for one request.
    fn content(&self) -> Self::Content<'_>;
}
