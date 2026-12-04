extern crate notification as notification_crate;

use crate::notification::send::push::PushNotificationData;
use model::{
    response::{EmptyResponse, ErrorResponse},
    version::NotificationServiceApiVersion,
};
use model_notifications::{
    ChannelInviteMetadata, ChannelMentionMetadata, ChannelMessageReactionMetadata,
    ChannelMessageSendMetadata, ChannelReplyMetadata, CommentedOnDocumentMetadata,
    CommonChannelMetadata, DeviceType, DocumentMentionMetadata, GithubPrCheckRun,
    GithubPrCheckRunState, GithubPrComment, GithubPrCommentKind, GithubPrEventAction,
    GithubPrEventStatus, GithubPrMention, GithubPrMentionLocation, GithubPrNotificationCommon,
    GithubPrReview, GithubPrReviewState, GithubPrStatusChanged, GithubReviewRequested,
    InviteToTeamMetadata, ItemSharedMetadata, NewEmailMetadata,
    RepliedToDocumentCommentThreadMetadata, UserUnsubscribe,
};
use utoipa::OpenApi;

use crate::{
    api::{
        health, notification_settings, ping,
        unsubscribe::{self, unsubscribe_item::UnsubscribeItemPathParams},
        user_notification,
    },
    model::notification::CreateNotification,
};

#[derive(OpenApi)]
#[openapi(
        info(
            terms_of_service = "https://macro.com/terms",
        ),
        paths(
                /// /health
                health::health_handler,


                /// /user_notifications
                user_notification::list_typed_notifications,
                user_notification::bulk_get_typed_notifications_by_event_item_ids,
                user_notification::get_typed_by_event_item_id,
                user_notification::get_typed_notification_by_id,
                ping::send_ping,
                notification_crate::inbound::http::delete_notification,
                notification_crate::inbound::http::bulk_delete_notifications,
                notification_crate::inbound::http::bulk_mark_seen,
                notification_crate::inbound::http::bulk_mark_done,
                notification_crate::inbound::http::bulk_mark_undone,

                /// /user_notifications/preferences
                notification_crate::inbound::http::preferences::get_notification_type_preferences,
                notification_crate::inbound::http::preferences::disable_notification_type,
                notification_crate::inbound::http::preferences::enable_notification_type,

                /// /unsubscribe
                unsubscribe::get_unsubscribes::handler,
                unsubscribe::unsubscribe_item::handler,
                unsubscribe::items::unsubscribe_items,
                unsubscribe::items::remove_unsubscribe_items,
                unsubscribe::remove_unsubscribe_item::handler,
                unsubscribe::unsubscribe_email::handler,
                unsubscribe::remove_unsubscribe_all::handler,
                unsubscribe::unsubscribe_all::handler,

                /// /notification_settings
                notification_settings::list_channel_settings,
                notification_settings::update_channel_settings,
                notification_settings::reset_channel_settings,
                notification_settings::sections::list_section_settings,
                notification_settings::sections::update_section_settings,
                notification_settings::agent_sessions::list_agent_session_settings,
                notification_settings::agent_sessions::update_agent_session_settings,
        ),
        components(
            schemas(
                        NotificationServiceApiVersion,
                        EmptyResponse,
                        ErrorResponse,
                        CreateNotification,
                        notification_crate::domain::models::device::DeviceRequest,
                        UnsubscribeItemPathParams,
                        unsubscribe::items::BulkItem,
                        unsubscribe::items::BulkSetItemsRequest,
                        unsubscribe::items::BulkRemoveItemsRequest,
                        UserUnsubscribe,
                        notification_settings::ChannelNotificationSettingsResponse,
                        notification_settings::ListChannelNotificationSettingsResponse,
                        notification_settings::UpdateChannelNotificationSettingsRequest,
                        notification_crate::domain::channel_settings::ChannelNotificationKind,
                        notification_settings::sections::SectionNotificationSettingsResponse,
                        notification_settings::sections::ListSectionNotificationSettingsResponse,
                        notification_settings::sections::UpdateSectionNotificationSettingsRequest,
                        notification_settings::agent_sessions::AgentSessionNotificationSettingsResponse,
                        notification_settings::agent_sessions::ListAgentSessionNotificationSettingsResponse,
                        notification_settings::agent_sessions::UpdateAgentSessionNotificationSettingsRequest,
                        notification_crate::domain::agent_session_settings::AgentSessionNotificationKind,
                        notification_crate::domain::section_settings::ChannelSection,
                        notification_crate::domain::section_settings::SectionMute,
                        DeviceType,
                        PushNotificationData,
                        NewEmailMetadata,


                        // Metadata
                        CommonChannelMetadata,
                        ChannelInviteMetadata,
                        ChannelMessageSendMetadata,
                        ItemSharedMetadata,
                        InviteToTeamMetadata,
                        ChannelMentionMetadata,
                        ChannelMessageReactionMetadata,
                        ChannelReplyMetadata,
                        DocumentMentionMetadata,
                        RepliedToDocumentCommentThreadMetadata,
                        CommentedOnDocumentMetadata,
                        model_notifications::EntityAccessRequestedMetadata,
                        model_notifications::EntityAccessGrantedMetadata,
                        model_notifications::ChannelAccessRequestedMetadata,
                        model_notifications::RequestedAccessLevel,
                        GithubPrNotificationCommon,
                        GithubPrStatusChanged,
                        GithubPrEventStatus,
                        GithubPrEventAction,
                        GithubPrCheckRun,
                        GithubPrCheckRunState,
                        GithubReviewRequested,
                        GithubPrComment,
                        GithubPrCommentKind,
                        GithubPrMention,
                        GithubPrMentionLocation,
                        GithubPrReview,
                        GithubPrReviewState,

                        // v2 typed notifications
                        model_notifications::NotifEvent,
                        user_notification::ApiUserNotification,
                        user_notification::GetAllUserNotificationsResponse,

                        // WebSocket notification payload
                        notification_crate::domain::models::queue_message::ConnGatewayNotificationPayload,
                        notification_crate::inbound::http::BulkGetByEventItemIdsRequest,
                        notification_crate::inbound::http::preferences::GetNotificationTypePreferencesResponse,
                ),
        ),
        tags(
            (name = "notification service", description = "Macro Notification Service")
        )
    )]
pub struct ApiDoc;
