use crate::cognition::api::{
    attachments::get_chats_for_attachment,
    chats::{chat_history, chat_history_batch_messages},
    citations, confirmed_actions, database_query, decisions, health,
    preview::get_batch_preview,
    stream::chat_message::{
        self, ChatMessageError, HttpSendChatMessageRequest, SendChatMessageResponse,
    },
    stream::stop::{
        self as stream_stop, StopChatStreamError, StopChatStreamRequest, StopChatStreamResponse,
    },
    structured_completion::{
        self, StructuredCompletionError, StructuredCompletionRequest, StructuredCompletionResponse,
    },
};
use crate::cognition::model::{
    response::attachments::GetChatsForAttachmentResponse,
    stream::{ChatStream, SendChatMessagePayload, StreamError, ToolSet},
};
use ai_usage_inbound::axum_router as ai_usage_api;
use image_generation_inbound::axum_router as image_generation_api;
use integrations_inbound::axum_router as connectors_api;
use integrations_inbound::callbacks as connectors_callbacks;
use {import_inbound::axum_router as import_api, import_inbound::axum_router::RunImportRequest};
use {
    integrations_inbound::dto::AddServerRequest, integrations_inbound::dto::CatalogAppResponse,
    integrations_inbound::dto::CatalogAvailability, integrations_inbound::dto::CatalogNoticeKind,
    integrations_inbound::dto::CatalogNoticeResponse,
    integrations_inbound::dto::CatalogPageResponse,
    integrations_inbound::dto::CatalogSurfacesResponse,
    integrations_inbound::dto::ConnectStepResponse, integrations_inbound::dto::ConnectorKind,
    integrations_inbound::dto::ConnectorNoticeKind,
    integrations_inbound::dto::ConnectorNoticeResponse,
    integrations_inbound::dto::ConnectorResponse, integrations_inbound::dto::ConnectorSource,
    integrations_inbound::dto::ConnectorStatus, integrations_inbound::dto::ConnectorTarget,
    integrations_inbound::dto::FinishConnectRequest,
    integrations_inbound::dto::PreviousAppResponse, integrations_inbound::dto::RemovedResponse,
    integrations_inbound::dto::ServerAuthInput, integrations_inbound::dto::ServerAuthResponse,
    integrations_inbound::dto::UpdateConnectorRequest,
    integrations_inbound::dto::VendorRevokeResponse,
};
use {
    memory_inbound::axum_router as memory_api, memory_inbound::axum_router::MemoryErrorBody,
    memory_inbound::axum_router::MemoryResponse,
    memory_inbound::axum_router::UpdateExplicitMemoryRequest,
};
use {
    onboarding_inbound::axum_router as onboarding_api,
    onboarding_inbound::axum_router::CompleteOnboardingRequest,
};

use crate::cognition::api::preview::get_batch_preview::{
    GetBatchPreviewRequest, GetBatchPreviewResponse,
};

use {
    ai_chat_core::models::ChatResponse, ai_chat_core::models::FreeTierModel,
    ai_chat_core::models::GetChatResponse, ai_chat_core::models::WebCitation,
};
use {
    ai_chat_inbound::http::router as chat_router, ai_chat_inbound::http::router::CallToolRequest,
    ai_chat_inbound::http::router::CallToolResponse,
    ai_chat_inbound::http::router::CreateChatRequest,
    ai_chat_inbound::http::router::GetChatPermissionsResponse,
    ai_chat_inbound::http::router::PatchChatRequest,
    ai_chat_inbound::http::router::RejectToolCallRequest,
    ai_chat_inbound::http::router::UpdateToolCallRequest,
    ai_chat_inbound::http::router::UpdateToolResponseRequest,
};

use shared_types::{
    chat::{
        AttachmentMetadata, AttachmentType, Chat, ChatAttachment, ChatHistory, ChatMessage,
        ChatMessageWithAttachments, ConversationRecord, MessageWithAttachments, NewAttachment,
        NewChatMessage, NewMessageAttachment,
    },
    response::{GenericErrorResponse, StringIDResponse},
    version::DocumentCognitionServiceApiVersion,
};

use dcs_types::api::ChatHistoryBatchMessagesRequest;
use permissions_types::share_permission::channel_share_permission::UpdateOperation;
use shared_types::citations::DocumentTextPart;
use utoipa::OpenApi;

// TODO: update to a real license - I added this bc it's required by orval
#[derive(OpenApi)]
#[openapi(
        info(
            title = "Document Cognition Service",
            version = "1.0.0",
            terms_of_service = "https://macro.com/terms",
            license(name = "Proprietary", identifier = "Proprietary"),
        ),
        paths(
            health::health_handler,
            chat_router::get_chat_handler,
            chat_router::create_chat_handler,
            chat_router::copy_chat_handler,
            chat_router::get_chat_permissions_handler,
            chat_router::delete_chat_handler,
            chat_router::permanently_delete_chat_handler,
            chat_router::patch_chat_handler,
            chat_router::revert_delete_handler,
            chat_router::update_tool_call_handler,
            chat_router::update_tool_response_handler,
            chat_router::call_tool_handler,
            chat_router::reject_tool_call_handler,
            get_chats_for_attachment::get_chats_for_attachment_handler,
            citations::get_citation_handler,
            get_batch_preview::handler,
            chat_history::get_chat_history_handler,
            chat_history_batch_messages::get_chat_history_batch_messages_handler,
            chat_message::send_chat_message,
            stream_stop::stop_chat_stream,
            structured_completion::structured_completion,
            decisions::decide,
            decisions::decide_in_batches,
            confirmed_actions::send_confirmed_email,
            confirmed_actions::create_confirmed_calendar_event,
            image_generation_api::generate_image_handler,
            web_search_inbound::axum_router::search_handler,
            web_search_inbound::axum_router::fetch_handler,
            message_translation_inbound::axum_router::translate_handler,
            skills_inbound::axum_router::list_skills_handler,
            skills_inbound::axum_router::read_skill_handler,
            database_query::generate_database_query,
            memory_api::get_memory_handler,
            memory_api::get_explicit_memory_handler,
            memory_api::update_explicit_memory_handler,
            memory_api::get_user_activity_handler,
            activity_inbound::axum_router::read_activity_handler,
            import_api::get_state_handler,
            import_api::run_import_handler,
            import_api::discover_handler,
            import_api::notion_report_handler,
            import_api::workspace_report_handler,
            import_api::cancel_workspace_handler,
            import_api::cancel_notion_handler,
            import_api::ledger::list_entities_handler,
            import_api::ledger::track_entity_handler,
            import_api::ledger::decline_entity_handler,
            import_api::ledger::import_notion_page_handler,
            onboarding_api::get_state_handler,
            onboarding_api::complete_handler,
            onboarding_api::dismissed_prompts_handler,
            onboarding_api::dismiss_prompt_handler,
            ai_usage_api::get_usage_handler,
            ai_usage_api::set_pricing_handler,
            ai_usage_api::list_usage_ledger_handler,
            connectors_api::list_connectors,
            connectors_api::add_server,
            connectors_api::browse_catalog,
            connectors_api::list_previous_apps,
            connectors_api::forget_previous_apps,
            connectors_api::start_connect,
            connectors_api::complete_connect,
            connectors_api::finish_connector_callback,
            connectors_api::update_connector,
            connectors_api::remove_connector,
            integrations_inbound::managed::list_managed_connectors,
            integrations_inbound::managed::add_managed_server,
            integrations_inbound::managed::start_managed_connect,
            integrations_inbound::managed::complete_managed_connect,
            integrations_inbound::managed::update_managed_connector,
            integrations_inbound::managed::remove_managed_connector,
            connectors_callbacks::oauth_callback,
            connectors_callbacks::client_metadata
        ),
        components(
            schemas(
                DocumentCognitionServiceApiVersion,
                // Generic
                StringIDResponse,
                GenericErrorResponse,
                // Permissions V2
                permissions_types::share_permission::LinkShare, permissions_types::share_permission::access_level::AccessLevel, permissions_types::share_permission::SharePermissionV2, permissions_types::share_permission::UpdateSharePermissionRequestV2, // Share permission
                permissions_types::share_permission::channel_share_permission::ChannelSharePermission, permissions_types::share_permission::channel_share_permission::UpdateChannelSharePermission, // Channel share permissions

                // Chat
                Chat,
                ChatAttachment,
                AttachmentType,
                ChatHistory,
                ConversationRecord,
                MessageWithAttachments,
                ChatMessage,
                ChatMessageWithAttachments,
                ChatResponse,
                NewChatMessage,
                NewMessageAttachment,
                WebCitation,

                // Chat History
                ChatHistoryBatchMessagesRequest,

                // Citation
                DocumentTextPart,

                // Chat Request
                CreateChatRequest,
                PatchChatRequest,
                AttachmentMetadata,
                // Chat Response
                GetChatPermissionsResponse,
                GetChatResponse,

                // Tool Operations
                UpdateToolCallRequest,
                UpdateToolResponseRequest,
                CallToolRequest,
                CallToolResponse,
                RejectToolCallRequest,

                // Share Permission
                UpdateOperation,

                //stream
                ChatStream,
                SendChatMessagePayload,
                StreamError,

                // Attachments
                GetChatsForAttachmentResponse,
                NewAttachment,

                // Preview
                GetBatchPreviewRequest,
                GetBatchPreviewResponse,

                // Stream HTTP API
                HttpSendChatMessageRequest,
                SendChatMessageResponse,
                ChatMessageError,
                StopChatStreamRequest,
                StopChatStreamResponse,
                StopChatStreamError,
                StreamError,
                ToolSet,
                FreeTierModel,
                StructuredCompletionRequest,
                StructuredCompletionResponse,
                StructuredCompletionError,
                jev_classifier_core::DecisionRequest,
                jev_classifier_core::DecisionResponse,
                jev_classifier_core::BatchDecisionRequest,
                jev_classifier_core::BatchDecisionResponse,
                decisions::DecisionErrorBody,
                image_generation_api::GenerateImageRequest,
                image_generation_api::GenerateImageResponse,
                image_generation_api::GenerateImageErrorBody,
                image_generation_api::GenerateImageAspectRatio,
                image_generation_api::GenerateImageReference,
                web_search_core::models::WebSearch,
                web_search_core::models::WebSearchResponse,
                web_search_core::models::WebSearchResult,
                web_search_core::models::WebSearchTopic,
                web_search_core::models::WebFetch,
                web_search_core::models::WebFetchResponse,
                web_search_inbound::axum_router::WebErrorBody,
                message_translation_core::TranslateRequest,
                message_translation_core::TranslateResponse,
                message_translation_inbound::axum_router::TranslationErrorBody,
                skills_inbound::axum_router::SkillsMatchType,
                skills_inbound::axum_router::SkillListing,
                skills_inbound::axum_router::SkillsResponse,
                skills_inbound::axum_router::SkillContentResponse,
                skills_inbound::axum_router::SkillErrorBody,
                agent_loop::structured_output::DynamicSchema,

                // Memory
                MemoryResponse,
                MemoryErrorBody,
                UpdateExplicitMemoryRequest,
                memory_core::models::ExplicitMemory,
                memory_core::models::MemoryEdit,
                memory_core::models::ActivityReports,
                memory_core::models::Activity,
                memory_core::models::Granularity,
                // Activity
                activity_core::activity_range::ReadActivityResponse,
                activity_core::activity_range::ToolActivityEvent,
                activity_core::activity_range::ToolActivityAction,
                activity_inbound::axum_router::ActivityErrorBody,

                // Import pipeline
                import_core::models::ImportState,
                import_core::models::ImportEntity,
                import_core::models::ImportRun,
                import_core::models::ImportSource,
                import_core::models::ImportKind,
                import_core::models::ImportStatus,
                import_core::models::Initiator,
                import_core::models::RunStatus,
                import_core::models::LinearIssueMeta,
                import_core::models::NotionDocMeta,
                import_core::models::NotionPlanItem,
                import_core::models::NotionDecision,
                import_core::models::NotionTaskFields,
                import_core::models::NotionImportReport,
                import_core::models::NotionReportItem,
                import_core::models::SlackChannelMeta,
                import_core::models::SlackParticipant,
                import_core::service::RunImportOutcome,
                RunImportRequest,
                import_api::ledger::ImportEntitiesResponse,
                import_api::ledger::TrackImportStatus,
                import_api::ledger::TrackImportEntityRequest,
                import_api::ledger::TrackImportOutcome,
                import_api::ledger::TrackImportEntityResponse,
                import_api::ledger::ImportNotionPageRequest,
                import_api::ledger::ImportNotionPageResult,
                import_api::ledger::ImportNotionPageResponse,

                // Onboarding
                onboarding_core::models::OnboardingState,
                onboarding_core::models::DismissedPrompts,
                onboarding_core::models::OnboardingRow,
                onboarding_core::models::OnboardingStatus,
                onboarding_core::models::ConnectedServer,
                CompleteOnboardingRequest,

                // AI cost
                ai_usage_api::UsageRequest,
                ai_usage_api::SetPricingRequest,
                ai_usage_api::ErrorBody,
                ai_usage_inbound::models::UsageSummary,
                ai_usage_inbound::models::FeatureUsage,
                ai_usage_inbound::models::CompletionUsage,
                ai_usage_inbound::models::Usage,
                ai_usage_inbound::models::Price,
                ai_usage_inbound::models::UsageLedgerResponse,
                ai_usage_inbound::models::UsageLedgerEntry,
                ai_usage_core::AiFeature,
                ai_usage_core::UsageEntityType,

                // Connectors
                ConnectorResponse,
                PreviousAppResponse,
                ConnectorNoticeResponse,
                ConnectorNoticeKind,
                ConnectorTarget,
                ConnectorStatus,
                ConnectorKind,
                ConnectStepResponse,
                FinishConnectRequest,
                RemovedResponse,
                VendorRevokeResponse,
                AddServerRequest,
                ServerAuthInput,
                ServerAuthResponse,
                UpdateConnectorRequest,
                CatalogPageResponse,
                CatalogAppResponse,
                CatalogSurfacesResponse,
                CatalogAvailability,
                ConnectorSource,
                CatalogNoticeResponse,
                CatalogNoticeKind,
                model_error_response::ErrorResponse,
            ),
        ),
        tags(
            (name = "macro document cognition service", description = "Document Cognition Service")
        )
    )]
pub struct ApiDoc;

#[cfg(test)]
mod test;
