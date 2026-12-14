//! The adapters the search routes read through, as one type the host picks.

use std::{collections::HashMap, future::Future};

use channels_core::channel_search::ChannelSearchReads;
use crm_core::search_service::CrmSearchService;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_user_id::user_id::MacroUserIdStr;
use messages_core::channel_message_search::ChannelMessageSearch;
use properties_types::EntityReference;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use uuid::Uuid;

use crate::agent_session::AgentSessionSearchSource;
use crate::content::ContentIndex;
use crate::email_correspondents::EmailCorrespondentSource;
use crate::email_search::EmailSearchSource;
use crate::operator_names::OperatorNameSource;

/// Adapter doubles for search tests that use internal authentication and skip CRM.
#[cfg(feature = "test-utils")]
pub mod test_support;

/// The host's authentication and data access choices for the search routes.
/// The host builds the adapters and puts them in the route state.
pub trait SearchAdapters: Clone + Send + Sync + 'static {
    /// Authenticates search requests using the host's authorization service.
    type Authorization: MacroAuthorizationService;
    /// Searches and enriches CRM companies with the caller's CRM capability.
    type Crm: CrmSearchService;
    /// Resolves the caller's team membership to mint CRM capability receipts.
    type TeamAccess: entity_access_core::ports::EntityAccessService;
    /// Reads the email threads a search's filters reach.
    type Emails: EmailSearchSource + Send + Sync;
    /// Reads `from:` and `to:` correspondent suggestions from the caller's mail.
    type Correspondents: EmailCorrespondentSource + Send + Sync;
    /// Reads what the names typed into search operators name.
    type OperatorNames: OperatorNameSource;
    /// Reads the inboxes the caller owns or was delegated.
    type EmailLinks: email_links_core::ports::InboxDirectory;
    /// Reads the agent sessions the caller may search.
    type AgentSessions: AgentSessionSearchSource + Send + Sync;
    /// Reads the channels a search reaches and the caller's history with them.
    type Channels: ChannelSearchReads;
    /// Reads the deletion states of the channel messages a search hit.
    type ChannelMessages: ChannelMessageSearch;
    /// Why a content index query failed.
    type IndexError: Send;
    /// The content index.
    type Content<'a>: ContentIndex<Error = Self::IndexError>
    where
        Self: 'a;

    /// The CRM service used for name search and enrichment.
    fn crm_search(&self) -> &Self::Crm;

    /// Read enrichment properties keyed by entity ID, including tags visible to the viewer.
    fn entity_properties(
        &self,
        entity_refs: &[EntityReference],
        property_ids: &[Uuid],
        viewer: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = anyhow::Result<HashMap<String, Vec<EntityPropertyWithDefinition>>>> + Send;

    /// The email thread reads for one request.
    fn emails(&self) -> Self::Emails;

    /// The email correspondent reads for one request.
    fn correspondents(&self) -> Self::Correspondents;

    /// The operator name reads for one request.
    fn operator_names(&self) -> Self::OperatorNames;

    /// The caller's inboxes for one request.
    fn email_links(&self) -> Self::EmailLinks;

    /// The agent session reads for one request.
    fn agent_sessions(&self) -> Self::AgentSessions;

    /// The channel reads for one request.
    fn channels(&self) -> Self::Channels;

    /// The channel message reads for one request.
    fn channel_messages(&self) -> Self::ChannelMessages;

    /// The content index for one request.
    fn content(&self) -> Self::Content<'_>;
}
