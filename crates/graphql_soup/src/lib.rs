//! GraphQL inbound adapter for Soup.
//!
//! This crate is intentionally additive: it maps GraphQL requests onto the
//! existing `soup` domain service without changing the existing REST API.
//! The schema itself is composed and served by the `complete_graph` crate.
#![deny(missing_docs)]
#![deny(clippy::missing_docs_in_private_items)]

/// User-scoped accessible folders query for the Drive sidebar.
mod folders;
/// GraphQL inputs and conversion into Soup domain requests.
mod inputs;
/// Stream-scoped ordered lists for the Soup lanes of a sync stream.
mod lane_list;
/// DataLoader-backed hydration for realtime Soup patches.
mod loaders;
/// Primary-backed email snapshots used only for mutation replies.
mod mutation_thread;
/// GraphQL objects representing Soup pages and entities.
mod objects;
/// Top-level Soup query resolver.
mod resolvers;

/// Viewer-relative share provenance, batched per request.
mod share_provenance;

pub use folders::{
    FoldersQuery, FoldersQueryError, FoldersQueryReader, NoOpFoldersQueryReader, resolve_folders,
};
pub use graphql_common::{GraphqlRequestParts, GraphqlSoupEntityType};
pub use graphql_soup_filter_input::GraphqlSimpleSortMethod;
pub use inputs::{GroupedSoupInput, SoupChannelReads, SoupInput};
pub use lane_list::{LaneRoom, SoupLaneLists};
pub use loaders::{
    AgentSessionEntityLoader, EntityAccessEmailThreadReader, PrimarySoupItemLoader,
    SoupEmailThreadReader, SoupItemDataLoader, SoupItemLoader, SoupItemLoaderError,
    SoupItemLoaderKey, soup_item_loader, soup_item_loader_with_team_access,
};
pub use mutation_thread::{
    EmailMutationThreadLoader, EmailMutationThreadReader, email_mutation_thread_loader,
};
pub use objects::{
    GraphqlFormAudience, GraphqlFormStatus, GraphqlReminderScheduleType, GraphqlSoupAgentSession,
    GraphqlSoupBin, GraphqlSoupCall, GraphqlSoupChannel, GraphqlSoupChannelMessage,
    GraphqlSoupChannelMessagePreview, GraphqlSoupChat, GraphqlSoupCrmCompany,
    GraphqlSoupCrmContact, GraphqlSoupDatabase, GraphqlSoupDatabaseRow, GraphqlSoupDocument,
    GraphqlSoupDocumentSubType, GraphqlSoupEmailThread, GraphqlSoupEntity,
    GraphqlSoupForeignEntity, GraphqlSoupForm, GraphqlSoupInitiative, GraphqlSoupProject,
    GraphqlSoupReminder, GraphqlSoupReminderReference, GroupedSoup, SoupCacheProjection,
    SoupEntityEdges, SoupPage, SoupPagePrefetch, SoupPatch, SoupUpdated,
};
pub use resolvers::{
    PRIMARY_CHANNEL_READS_REFUSED, PRIMARY_CHANNEL_SOUP_MISSING, PrimaryChannelSoup,
    SoupEmailThreadMutationOutput, SyncStreamSoup, load_soup_agent_session, resolve_grouped_soup,
    resolve_soup, resolve_soup_agent_session, resolve_soup_email_thread,
    resolve_soup_email_threads, resolve_soup_entity, resolve_soup_updates,
};
pub use share_provenance::{
    GraphqlShareProvenance, GraphqlShareProvenanceKind, NoOpShareProvenanceReader,
    ShareProvenanceDataLoader, ShareProvenancePerOperation, ShareProvenanceReader,
    ShareProvenanceSource, load_share_provenance, share_provenance_loader,
};
