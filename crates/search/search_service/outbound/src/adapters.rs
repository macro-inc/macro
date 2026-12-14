//! The adapters the search routes read through, over Postgres and OpenSearch.

use std::{collections::HashMap, marker::PhantomData, sync::Arc};

use agent_session_core::search::AgentSessionSearchMetadataService;
use calendar_events_core::ports::CalendarEventLabelReader;
use channels_outbound::pg_channel_search::PgChannelSearch;
use crm_core::search_service::CrmSearchService;
use email_links_outbound::PgEmailLinks;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use favorites_outbound::pg_favorites_repo::PgFavoritesRepo;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_user_id::user_id::MacroUserIdStr;
use messages_outbound::pg_channel_message_search::PgChannelMessageSearch;
use opensearch_client::OpensearchClient;
use properties_outbound::entity_properties_get_query::get_bulk_entity_properties_values_filtered;
use properties_types::EntityReference;
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use readonly_pool::ReadOnlyPool;
use search_service_core::adapters::SearchAdapters;
use search_service_core::operator_names::SearchPeopleNames;
use uuid::Uuid;

use crate::agent_session::AgentSessionSearchMetadataSource;
use crate::content_index::OpensearchContentIndex;
use crate::email_correspondents::EmailCorrespondentsPgSource;
use crate::email_search::{EmailSearchPgSource, WindowIndexes};
use crate::operator_names::OperatorNamesPgSource;

/// The production search adapters: read-only Postgres and OpenSearch.
#[derive(Clone)]
pub struct PgSearchAdapters<Authorization, Crm> {
    /// Marker for the authorization service used by the HTTP router.
    pub authorization: PhantomData<fn() -> Authorization>,
    /// CRM service composed with the host's primary and replica pools.
    pub crm: Crm,
    /// Read-only database connection for search queries.
    pub db: ReadOnlyPool,
    /// OpenSearch client for full-text search.
    pub opensearch_client: Arc<OpensearchClient>,
    /// Whether the index a sender search's window reads is ready on `db`.
    pub window_indexes: WindowIndexes,
    /// Agent-session domain service used after the search layer resolves its
    /// authorized session allowlist.
    pub agent_session_search_metadata: Arc<dyn AgentSessionSearchMetadataService>,
    /// The people a name after `from:`, `assignee:` or `author:` names in the
    /// caller's directory.
    pub people_names: Arc<dyn SearchPeopleNames>,
    /// The calendar's reader of the caller's own organizers.
    pub calendar_event_labels: Arc<dyn CalendarEventLabelReader>,
}

impl<Authorization, Crm> SearchAdapters for PgSearchAdapters<Authorization, Crm>
where
    Authorization: MacroAuthorizationService,
    Crm: CrmSearchService,
{
    type Authorization = Authorization;
    type Crm = Crm;
    type TeamAccess = EntityAccessServiceImpl<PgAccessRepository>;
    type Emails = EmailSearchPgSource;
    type Correspondents = EmailCorrespondentsPgSource;
    type OperatorNames = OperatorNamesPgSource;
    type EmailLinks = PgEmailLinks;
    type AgentSessions = AgentSessionSearchMetadataSource;
    type Channels = PgChannelSearch;
    type ChannelMessages = PgChannelMessageSearch;
    type IndexError = opensearch_client::error::OpensearchClientError;
    type Content<'a> = OpensearchContentIndex<'a>;

    fn crm_search(&self) -> &Crm {
        &self.crm
    }

    async fn entity_properties(
        &self,
        entity_refs: &[EntityReference],
        property_ids: &[Uuid],
        viewer: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<HashMap<String, Vec<EntityPropertyWithDefinition>>> {
        get_bulk_entity_properties_values_filtered(
            &self.db,
            entity_refs,
            property_ids,
            Some(viewer),
        )
        .await
    }

    fn emails(&self) -> EmailSearchPgSource {
        EmailSearchPgSource {
            db: self.db.clone(),
            favorites: PgFavoritesRepo::new((*self.db).clone()),
            window_indexes: self.window_indexes.clone(),
        }
    }

    fn correspondents(&self) -> EmailCorrespondentsPgSource {
        EmailCorrespondentsPgSource {
            db: self.db.clone(),
            opensearch_client: self.opensearch_client.clone(),
        }
    }

    fn operator_names(&self) -> OperatorNamesPgSource {
        OperatorNamesPgSource {
            db: self.db.clone(),
            people: self.people_names.clone(),
            calendar: self.calendar_event_labels.clone(),
        }
    }

    fn email_links(&self) -> PgEmailLinks {
        PgEmailLinks::new((*self.db).clone())
    }

    fn agent_sessions(&self) -> AgentSessionSearchMetadataSource {
        AgentSessionSearchMetadataSource {
            db: self.db.clone(),
            service: self.agent_session_search_metadata.clone(),
        }
    }

    fn channels(&self) -> PgChannelSearch {
        PgChannelSearch::new((*self.db).clone())
    }

    fn channel_messages(&self) -> PgChannelMessageSearch {
        PgChannelMessageSearch::new((*self.db).clone())
    }

    fn content(&self) -> OpensearchContentIndex<'_> {
        OpensearchContentIndex(&self.opensearch_client)
    }
}
