use document_sub_type::DocumentSubType;
use utoipa::OpenApi;

use crate::api::search;

use item_filters::{
    ChannelFilters, ChatFilters, DocumentFilters, EmailFilters, EntityFilters, NotificationFilters,
    ProjectFilters, PropertyFilter, SharedEmailFilter, TaskFilters,
};
use search_types::channel::{
    ChannelSearchRequest, ChannelSearchResponse, ChannelSearchResponseItem, ChannelSearchResult,
    SimpleChannelSearchReponseItem, SimpleChannelSearchResponse,
};
use search_types::chat::{
    ChatMessageSearchResult, ChatSearchRequest, ChatSearchResponse, ChatSearchResponseItem,
    SimpleChatSearchResponse, SimpleChatSearchResponseItem,
};
use search_types::document::{
    DocumentSearchRequest, DocumentSearchResponse, DocumentSearchResponseItem,
    DocumentSearchResult, SimpleDocumentSearchResponse, SimpleDocumentSearchResponseItem,
};
use search_types::email::{
    EmailCorrespondentOperator, EmailCorrespondentSuggestion, EmailCorrespondentSuggestionsRequest,
    EmailCorrespondentSuggestionsResponse, EmailSearchRequest, EmailSearchResponse,
    EmailSearchResponseItem, EmailSearchResult, SimpleEmailSearchResponse,
    SimpleEmailSearchResponseItem,
};
use search_types::unified::{
    SimpleUnifiedSearchResponse, SimpleUnifiedSearchResponseItem, UnifiedSearchRequest,
    UnifiedSearchResponse, UnifiedSearchResponseItem,
};
use shared_types::{document::FileType, response::EmptyResponse};

use search_types::project::{
    ProjectSearchMetadata, ProjectSearchRequest, ProjectSearchResponse, ProjectSearchResponseItem,
    ProjectSearchResult, SimpleProjectSearchResponse, SimpleProjectSearchResponseItem,
};

use search_types::{MatchType, SearchHighlight, TermMatching};

#[derive(OpenApi)]
#[openapi(
        info(
                // The service's name, not this adapter package's default.
                title = "search_service",
                terms_of_service = "https://macro.com/terms",
        ),
        paths(
                /// /search
                search::unified::handler,

                /// /search/email/correspondents
                search::email_correspondents::handler,

                /// /search/simple
                search::simple::simple_unified::handler,
        ),
        components(
            schemas(
                        EmptyResponse,
                        MatchType,
                        TermMatching,
                        SearchHighlight,
                        DocumentSubType,

                        // Document
                        FileType, DocumentSearchRequest, DocumentSearchResult, DocumentSearchResponseItem, DocumentSearchResponse,

                        // Chat
                        ChatSearchRequest, ChatMessageSearchResult, ChatSearchResponseItem, ChatSearchResponse,

                        // Email
                        EmailSearchRequest, EmailSearchResult, EmailSearchResponseItem, EmailSearchResponse,
                        EmailCorrespondentOperator, EmailCorrespondentSuggestionsRequest,
                        EmailCorrespondentSuggestion, EmailCorrespondentSuggestionsResponse,

                        // Channel
                        ChannelSearchRequest, ChannelSearchResponse, ChannelSearchResponseItem, ChannelSearchResult,

                        // Unified
                        UnifiedSearchRequest, UnifiedSearchResponseItem, UnifiedSearchResponse,

                        // Entity filters (shared with soup)
                        EntityFilters, DocumentFilters, ChatFilters, EmailFilters, ChannelFilters, ProjectFilters,
                        PropertyFilter, NotificationFilters, TaskFilters, SharedEmailFilter,

                        // Project
                        ProjectSearchRequest, ProjectSearchResponse, ProjectSearchResponseItem, ProjectSearchResult, ProjectSearchMetadata,

                        // Simple
                        // SimpleDocument
                        SimpleDocumentSearchResponseItem, SimpleDocumentSearchResponse,
                        // SimpleChat
                        SimpleChatSearchResponseItem, SimpleChatSearchResponse,
                        // SimpleEmail
                        SimpleEmailSearchResponseItem, SimpleEmailSearchResponse,
                        // SimpleChannel
                        SimpleChannelSearchReponseItem, SimpleChannelSearchResponse,
                        // SimpleProject
                        SimpleProjectSearchResponseItem, SimpleProjectSearchResponse,
                        // SimpleUnified
                        SimpleUnifiedSearchResponseItem, SimpleUnifiedSearchResponse
                ),
        ),
        tags(
            (name = "search service", description = "Macro Search Service")
        )
    )]
pub struct ApiDoc;
