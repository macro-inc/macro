use crate::api::email::attachments::get::GetAttachmentResponse;
use crate::api::email::attachments::get_document_id::GetAttachmentDocumentIDResponse;
use crate::api::email::backfill::cancel::CancelBackfillParams;
use crate::api::email::backfill::get::{
    GetActiveBackfillJobResponse, GetBackfillJobResponse, ListBackfillJobsResponse,
};
use crate::api::email::contacts::block_sender::BlockSenderRequest;
use crate::api::email::contacts::list::ListContactsResponse;
use crate::api::email::contacts::list_blocked::ListBlockedResponse;
use crate::api::email::contacts::unblock_sender::UnblockSenderRequest;
use crate::api::email::drafts::add_attachment::{
    AddDraftAttachmentRequest, AddDraftAttachmentResponse,
};
use crate::api::email::drafts::add_forwarded_attachment::{
    AddForwardedAttachmentRequest, AddForwardedAttachmentResponse,
};
use crate::api::email::init::{InitConflictResponse, InitErrorCodeResponse, InitResponse};
use crate::api::email::labels::create::CreateLabelRequest;
use crate::api::email::labels::create::CreateLabelResponse;
use crate::api::email::links::list::ListLinksResponse;
use crate::api::email::links::resync::ResyncResponse;
use crate::api::email::messages::labels::{UpdateLabelBatchRequest, UpdateLabelBatchResponse};
use crate::api::email::settings::patch::{PatchSettingsRequest, PatchSettingsResponse};
use crate::api::email::threads::archived::{
    ArchiveThreadRequest, ArchiveThreadsRequest, ArchiveThreadsResponse,
};
use crate::api::{email, health};
use ::email_inbound as inbound;
use ::email_inbound::axum::axum_impls::GetPreviewsCursorParams;
use ::email_inbound::axum::list_labels_router::ListLabelsResponse as HexListLabelsResponse;
use email_types::api::link::SyncStatus;
use email_types::api::refresh::{BackfillStatus, RefreshEmailEvent};
use email_types::api::settings::Settings;
use email_types::email::service;
use email_types::email::service::address::ContactInfoWithInteraction;
use email_types::email::service::backfill::BackfillJob;
use email_types::email::service::link::Link;
use email_types::email::service::settings::AliasSignature;
use email_types::email::service::thread::{PreviewView, PreviewViewStandardLabel};
use email_types::service::label::Label;
use email_types::service::message::ParsedMessage;
use email_types::service::thread::ThreadPreviewCursor;
use shared_types::response::EmptyResponse;
use utoipa::OpenApi;
use {
    ::email_inbound::axum::api_types::ApiDraftContactInfo,
    ::email_inbound::axum::api_types::ApiDraftInput,
    ::email_inbound::axum::api_types::ApiDraftOutput,
    ::email_inbound::axum::api_types::ApiPaginatedThreadCursor,
    ::email_inbound::axum::api_types::ApiSortMethod, ::email_inbound::axum::api_types::ApiThread,
    ::email_inbound::axum::api_types::CreateDraftRequest as HexCreateDraftRequest,
    ::email_inbound::axum::api_types::CreateDraftResponse as HexCreateDraftResponse,
    ::email_inbound::axum::api_types::GetThreadResponse,
    ::email_inbound::axum::api_types::SendMessageRequest as HexSendMessageRequest,
    ::email_inbound::axum::api_types::SendMessageResponse as HexSendMessageResponse,
};
use {
    ::email_inbound::axum::email_filter_router::ApiEmailFilter,
    ::email_inbound::axum::email_filter_router::EmailFilterDeletePushStatus,
    ::email_inbound::axum::email_filter_router::ListEmailFiltersResponse,
    ::email_inbound::axum::email_filter_router::UpsertEmailFilterRequest,
    ::email_inbound::axum::email_filter_router::UpsertEmailFilterResponse,
};
use {
    ::email_inbound::axum::thread_labels_router::UpdateThreadLabelRequest,
    ::email_inbound::axum::thread_labels_router::UpdateThreadLabelsResponse,
};
use {
    ::email_inbound::axum::thread_project_router::UpdateThreadProjectRequest,
    ::email_inbound::axum::thread_project_router::UpdateThreadProjectResponse,
};

#[derive(OpenApi)]
#[openapi(
    info(
        terms_of_service = "https://macro.com/terms",
    ),
    paths(
        agent_mailbox_inbound::axum_router::get_own_mailbox,
        agent_mailbox_inbound::axum_router::list_messages,
        agent_mailbox_inbound::axum_router::read_message,
        agent_mailbox_inbound::axum_router::list_arrivals,
        agent_mailbox_inbound::axum_router::send_message,
        agent_mailbox_inbound::axum_router::reply_to_message,
        agent_mailbox_inbound::axum_router::cancel_queued,
        agent_mailbox_inbound::axum_router::send_caps,
        agent_mailbox_inbound::axum_router::expect_mail,
        agent_mailbox_inbound::axum_router::take_snapshot,
        agent_mailbox_inbound::axum_router::read_snapshot,
        crate::api::calendar_invitations::handler,
        crate::api::calendar_invitations::copy_handler,
        crate::api::calendar_event_forward::handler,
        crate::api::read_receipts::pixel,
        crate::api::read_receipts::thread,
        crate::api::read_receipts::message_events,
        crate::api::read_receipts::record_authenticated,
        crate::api::read_receipts::recent_events,
        crate::api::draft_reply::draft,
        crate::api::draft_reply::origins,
        crate::api::draft_reply::get_settings,
        crate::api::draft_reply::put_settings,
        health::health_handler,
        crate::api::imap::suggestion,
        crate::api::imap::discover,
        crate::api::imap::connect,
        crate::api::imap_settings::get_settings,
        crate::api::imap_settings::update_settings,
        email::attachments::get::handler,
        email::attachments::get_document_id::handler,
        email::backfill::cancel::handler,
        email::backfill::get::handler,
        email::backfill::get::active_handler,
        email::backfill::get::list_handler,
        email::init::handler,
        inbound::axum::draft_router::create_draft_handler,
        inbound::axum::draft_router::resolve_message_operation_handler,
        inbound::axum::draft_router::message_operation_status_handler,
        email::drafts::delete::handler,
        email::drafts::scheduled::list::handler,
        email::drafts::scheduled::remove::handler,
        email::drafts::scheduled::upsert::handler,
        email::drafts::add_attachment::handler,
        email::drafts::complete_attachment::handler,
        email::drafts::transfer::handler,
        email::drafts::transfer::recover,
        email::drafts::remove_attachment::handler,
        email::drafts::add_forwarded_attachment::handler,
        email::drafts::remove_forwarded_attachment::handler,
        email::messages::get::handler,
        email::messages::eml::handler,
        email::messages::get::batch_handler,
        email::messages::labels::handler,
        inbound::axum::send_router::send_message_handler,
        email::threads::seen::seen_handler,
        email::threads::get::get_thread_messages_handler,
        email::threads::archived::archived_handler,
        email::threads::archived::archived_batch_handler,
        inbound::axum::thread_labels_router::update_thread_labels_handler,
        inbound::axum::thread_labels_router::update_thread_state_handler,
        inbound::axum::thread_labels_router::thread_operations_handler,
        inbound::axum::previews_router::cursor_handler,
        inbound::axum::get_thread_router::get_thread_handler,
        inbound::axum::thread_project_router::update_thread_project_handler,
        email::links::list::list_links_handler,
        email::links::health_check::health_check_handler,
        email::links::delete::delete_link_handler,
        email::links::calendar::disable_link_calendar_handler,
        email::links::resync::resync_link_handler,
        email::labels::create::handler,
        email::labels::delete::handler,
        email::labels::refresh::handler,
        email::labels::rename::handler,
        inbound::axum::list_labels_router::list_labels_handler,
        inbound::axum::email_filter_router::upsert_email_filter_handler,
        inbound::axum::email_filter_router::delete_email_filter_handler,
        inbound::axum::email_filter_router::list_email_filters_handler,
        email::contacts::list::list_contacts_handler,
        email::contacts::block_sender::handler,
        email::contacts::unblock_sender::handler,
        email::contacts::list_blocked::handler,
        email::sync::disable::disable_handler,
        email::settings::patch::patch_settings_handler,
        email::settings::operations::handler,
    ),
    components(
        schemas(
            EmptyResponse,
            agent_mailbox_core::wire::AgentMailboxResponse,
            agent_mailbox_core::wire::AgentMailboxErrorBody,
            agent_mailbox_core::wire::SendAgentMessageRequest,
            agent_mailbox_core::wire::ReplyAgentMessageRequest,
            agent_mailbox_core::wire::ExpectMailRequest,
            agent_mailbox_core::expectations::MailExpectation,
            agent_mailbox_core::models::MessageList,
            agent_mailbox_core::models::MailMessage,
            agent_mailbox_core::models::SentMessage,
            agent_mailbox_core::models::SendOutcome,
            agent_mailbox_core::models::QueuedSend,
            agent_mailbox_core::models::SendState,
            agent_mailbox_core::models::SendCaps,
            agent_mailbox_core::models::CapUse,
            agent_mailbox_core::models::QueueUse,
            agent_mailbox_core::models::WakeArrivals,
            agent_mailbox_core::models::WakeArrival,
            agent_mailbox_core::wire::CreateMailSnapshotRequest,
            agent_mailbox_core::wire::MailSnapshotCreated,
            agent_mailbox_core::snapshots::MailSnapshot,
            agent_mailbox_core::snapshots::MailSnapshotId,
            // Backfill types
            CancelBackfillParams,
            GetBackfillJobResponse,
            GetActiveBackfillJobResponse,
            ListBackfillJobsResponse,
            BackfillJob,
            // Draft types
            HexCreateDraftRequest,
            HexCreateDraftResponse,
            ApiDraftInput,
            ApiDraftOutput,
            ApiDraftContactInfo,
            AddDraftAttachmentRequest,
            AddDraftAttachmentResponse,
            AddForwardedAttachmentRequest,
            AddForwardedAttachmentResponse,
            // Init types
            InitErrorCodeResponse,
            InitResponse,
            InitConflictResponse,
            // Label types
            CreateLabelRequest,
            CreateLabelResponse,
            HexListLabelsResponse,
            Label,
            // Message types
            UpdateLabelBatchRequest,
            UpdateLabelBatchResponse,
            HexSendMessageRequest,
            HexSendMessageResponse,
            ParsedMessage,
            // Thread types
            ArchiveThreadRequest,
            ArchiveThreadsRequest,
            ArchiveThreadsResponse,
            UpdateThreadLabelRequest,
            UpdateThreadLabelsResponse,
            UpdateThreadProjectRequest,
            UpdateThreadProjectResponse,
            ThreadPreviewCursor,
            GetThreadResponse,
            ApiThread,
            // Preview types
            GetPreviewsCursorParams,
            ApiPaginatedThreadCursor,
            PreviewView,
            PreviewViewStandardLabel,
            // Attachment types
            GetAttachmentResponse,
            GetAttachmentDocumentIDResponse,
            // Link types
            ListLinksResponse,
            Link,
            SyncStatus,
            RefreshEmailEvent,
            BackfillStatus,
            ResyncResponse,
            Settings,
            AliasSignature,
            // Contact types
            ListContactsResponse,
            ContactInfoWithInteraction,
            BlockSenderRequest,
            UnblockSenderRequest,
            ListBlockedResponse,
            // Email filter types
            UpsertEmailFilterRequest,
            UpsertEmailFilterResponse,
            EmailFilterDeletePushStatus,
            ListEmailFiltersResponse,
            ApiEmailFilter,
            // Sort/filter types
            ApiSortMethod,
            // Legacy service types (keeping for backward compatibility)
            service::thread::ThreadList,
            service::address::ContactInfo,
            service::label::LabelInfo,
            service::attachment::Attachment,
            service::thread::Thread,
            service::message::Message,
            PatchSettingsRequest,
            PatchSettingsResponse
        ),
    ),
    tags(
            (name = "Email Service", description = "Macro Email Service")
    )
)]
pub struct ApiDoc;
