//! OpenAPI document for the agent harness service's session routes.

use agent_harness_core::mode_choice::AgentMode;
use agent_harness_inbound::capability_discovery;
use agent_session_core::coding_agents::CodingAgent;
use utoipa::{
    Modify, OpenApi,
    openapi::security::{Http, HttpAuthScheme, SecurityScheme},
};
use {
    agent_changes_inbound::axum_router as changes_router,
    agent_changes_inbound::axum_router::AgentSessionChangesPatchResponse,
    agent_changes_inbound::axum_router::AgentSessionChangesResponse,
    agent_changes_inbound::axum_router::CaptureAttemptDto,
    agent_changes_inbound::axum_router::CaptureOutcomeDto,
    agent_changes_inbound::axum_router::ChangedFileDto,
    agent_changes_inbound::axum_router::ChangesetDto,
    agent_changes_inbound::axum_router::ChangesetSourceDto,
    agent_changes_inbound::axum_router::FileChangeKindDto,
    agent_changes_inbound::axum_router::GitRefDto,
};
use {
    agent_harness_inbound::app_connections,
    agent_harness_inbound::app_connections::AppConnectedRequest,
};
use {
    agent_harness_inbound::mode_choice, agent_harness_inbound::mode_choice::AgentModeChoiceRequest,
    agent_harness_inbound::mode_choice::AgentModeChoiceResponse,
};
use {
    agent_harness_inbound::model_load, agent_harness_inbound::model_load::AgentModelDto,
    agent_harness_inbound::model_load::AgentModelsStatusDto,
    agent_harness_inbound::model_load::CredentialRejectedResponse,
    agent_harness_inbound::model_load::LoadAgentModelsRequest,
    agent_harness_inbound::model_load::LoadAgentModelsResponse,
    agent_harness_inbound::model_load::ModelHarnessDto,
};
use {
    agent_harness_inbound::repositories,
    agent_harness_inbound::repositories::AgentRepositoriesResponse,
    agent_harness_inbound::repositories::AgentRepositoryBranchesResponse,
    agent_harness_inbound::repositories::AgentRepositoryDto,
};
use {
    agent_harness_inbound::tool_approvals,
    agent_harness_inbound::tool_approvals::AnswerToolApprovalRequest,
    agent_harness_inbound::tool_approvals::AnswerToolApprovalResponse,
    agent_harness_inbound::tool_approvals::ToolApprovalAnswerDto,
    agent_harness_inbound::tool_approvals::ToolApprovalStatusDto,
};
use {
    agent_runtime_protocol_core::action::AgentAction,
    agent_runtime_protocol_core::action::AgentActionId,
    agent_runtime_protocol_core::action::PromptAttachment,
};
use {
    agent_session_core::model::ArchiveCause, agent_session_core::model::SandboxSize,
    agent_session_core::model::SessionBot,
};
use {
    agent_session_core::pull_request_links::PullRequestLinkSource,
    agent_session_core::pull_request_links::PullRequestLinkedSession,
    agent_session_core::pull_request_links::PullRequestSessions,
    agent_session_core::pull_request_links::SessionPullRequestLink,
};
use {
    agent_session_core::updates::AgentUpdate, agent_session_core::updates::AgentUpdateKind,
    agent_session_core::updates::AgentUpdates,
};
use {
    agent_session_inbound::axum_router,
    agent_session_inbound::axum_router::AgentSessionFoldedLogResponse,
    agent_session_inbound::axum_router::AgentSessionLogEntryDto,
    agent_session_inbound::axum_router::AgentSessionLogResponse,
    agent_session_inbound::axum_router::AgentSessionPreviewData,
    agent_session_inbound::axum_router::AgentSessionPreviewDto,
    agent_session_inbound::axum_router::AgentSessionQueueResponse,
    agent_session_inbound::axum_router::AgentSessionResponse,
    agent_session_inbound::axum_router::CodingPreferencesBody,
    agent_session_inbound::axum_router::ControlRequest,
    agent_session_inbound::axum_router::ControlResponse,
    agent_session_inbound::axum_router::ControlStatusDto,
    agent_session_inbound::axum_router::CreateAgentSessionRequest,
    agent_session_inbound::axum_router::CreateAgentSessionResponse,
    agent_session_inbound::axum_router::CreateSessionThread,
    agent_session_inbound::axum_router::EditQueuedActionRequest,
    agent_session_inbound::axum_router::LogDirectionDto,
    agent_session_inbound::axum_router::LogFrameDto,
    agent_session_inbound::axum_router::PreviewAgentSessionsRequest,
    agent_session_inbound::axum_router::PreviewAgentSessionsResponse,
    agent_session_inbound::axum_router::QueuedActionDto,
    agent_session_inbound::axum_router::RenameAgentSessionRequest,
    agent_session_inbound::axum_router::SandboxSizeBody,
    agent_session_inbound::axum_router::SessionStatusDto,
    agent_session_inbound::axum_router::SetAgentSessionArchivedRequest,
    agent_session_inbound::axum_router::WithAgentSessionId,
};
use {
    agent_session_inbound::axum_router::auto_archive::AutoArchiveOverridesBody,
    agent_session_inbound::axum_router::auto_archive::AutoArchivePreferencesBody,
    agent_session_inbound::axum_router::auto_archive::SessionAutoArchiveResponse,
};
use {
    agent_session_inbound::axum_router::pull_requests::PullRequestSessionsResponse,
    agent_session_inbound::axum_router::pull_requests::PullRequestUrl,
    agent_session_inbound::axum_router::pull_requests::PullRequestUrls,
    agent_session_inbound::axum_router::pull_requests::PullRequestsSessionsResponse,
    agent_session_inbound::axum_router::pull_requests::SessionPullRequestsResponse,
};
use {
    agent_session_inbound::axum_router::task::LinkTaskRequest,
    agent_session_inbound::axum_router::task::LinkedTaskResponse,
};
use {
    agent_session_inbound::coding_agents,
    agent_session_inbound::coding_agents::CodingAgentsResponse,
};

struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "bearerAuth",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            );
        }
    }
}

/// Keeps each operation's tag as the published clients know it. utoipa tags a
/// path with its handler's module path, and moving handlers into layer crates
/// renamed those paths (`universal_input_inbound::...` was `universal_input_inbound::...`); the SDK and
/// the generated clients group operations by tag, so the tag text is contract.
struct StableTags;

/// Layer-crate module prefixes and the module prefixes they had before the
/// split.
const STABLE_TAG_PREFIXES: &[(&str, &str)] =
    &[("universal_input_inbound::", "universal_input::inbound::")];

impl Modify for StableTags {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            for operation in [
                &mut item.get,
                &mut item.put,
                &mut item.post,
                &mut item.delete,
                &mut item.options,
                &mut item.head,
                &mut item.patch,
                &mut item.trace,
            ]
            .into_iter()
            .flatten()
            {
                for tag in operation.tags.iter_mut().flatten() {
                    if let Some((layer, before)) = STABLE_TAG_PREFIXES
                        .iter()
                        .find(|(layer, _)| tag.starts_with(layer))
                    {
                        *tag = format!("{before}{}", &tag[layer.len()..]);
                    }
                }
            }
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    modifiers(&SecurityAddon, &StableTags),
    info(terms_of_service = "https://macro.com/terms"),
    paths(
        crate::voice_gateway::catalog,
        crate::voice_gateway::sample,
        team_agents_inbound::browser_network_router::own_browser_network_handler,
        team_agents_inbound::browser_network_router::renew_browser_proxy_lease_handler,
        team_agents_inbound::browser_network_router::report_browser_proxy_failed_handler,
        team_agents_inbound::browser_network_router::browser_network_events_handler,
        team_agents_inbound::people_router::list_teammate_people,
        team_agents_inbound::people_router::get_teammate_person,
        universal_input_inbound::axum_router::classify,
        universal_input_inbound::axum_router::extract,
        agent_code_mode_inbound::axum_router::get_code_execution,
        agent_session_inbound::axum_router::activity::get_agent_session_activity,
        agent_code_mode_inbound::axum_router::create_review,
        agent_code_mode_inbound::axum_router::present_view,
        agent_code_mode_inbound::axum_router::open_in_app,
        agent_code_mode_inbound::axum_router::get_review,
        agent_code_mode_inbound::axum_router::list_reviews,
        agent_code_mode_inbound::axum_router::decide_review,
        agent_code_mode_inbound::axum_router::list_connected_apps,
        agent_code_mode_inbound::axum_router::list_connected_app_tools,
        agent_code_mode_inbound::axum_router::call_connected_app_tool,
        agent_code_mode_inbound::axum_router::search_connected_app_tools,
        agent_code_mode_inbound::axum_router::discover_connected_apps,
        agent_code_mode_inbound::axum_router::add_connected_mcp_server,
        agent_code_mode_inbound::teammate_router::list_own_connected_apps,
        agent_code_mode_inbound::teammate_router::search_own_connected_app_tools,
        agent_code_mode_inbound::teammate_router::list_own_connected_app_tools,
        agent_code_mode_inbound::teammate_router::call_own_connected_app_tool,
        axum_router::create_agent_session_handler,
        axum_router::warm_agent_session_handler,
        axum_router::get_agent_session_handler,
        axum_router::preview_agent_sessions_handler,
        axum_router::rename_agent_session_handler,
        axum_router::set_agent_session_archived_handler,
        axum_router::sharing::get_agent_session_permissions,
        axum_router::sharing::update_agent_session_permissions,
        axum_router::pull_requests::list_session_pull_requests,
        axum_router::pull_requests::link_session_pull_request,
        axum_router::pull_requests::unlink_session_pull_request,
        axum_router::pull_requests::sessions_for_pull_request,
        axum_router::pull_requests::sessions_for_pull_requests,
        axum_router::task::link_agent_session_task,
        axum_router::updates::list_agent_session_updates,
        axum_router::get_agent_session_log_handler,
        axum_router::get_agent_session_folded_log_handler,
        axum_router::control_agent_session_handler,
        axum_router::get_agent_session_queue_handler,
        axum_router::edit_queued_action_handler,
        axum_router::remove_queued_action_handler,
        axum_router::steer_queued_action_handler,
        axum_router::delete_agent_session_handler,
        axum_router::put_agent_session_sandbox_size_handler,
        axum_router::get_agent_sandbox_size_handler,
        axum_router::put_agent_sandbox_size_handler,
        axum_router::get_agent_coding_preferences_handler,
        axum_router::put_agent_coding_preferences_handler,
        axum_router::auto_archive::get_auto_archive_preferences,
        axum_router::auto_archive::put_auto_archive_preferences,
        axum_router::auto_archive::get_session_auto_archive,
        axum_router::auto_archive::put_session_auto_archive,
        model_load::load_agent_models_handler,
        capability_discovery::discover_agent_capabilities_handler,
        agent_harness_inbound::conversations::list_agent_conversations,
        agent_harness_inbound::conversations::retry_agent_conversation_turn,
        agent_harness_inbound::conversations::start_fresh_agent_conversation,
        repositories::list_agent_repositories_handler,
        coding_agents::list_coding_agents_handler,
        repositories::list_agent_repository_branches_handler,
        mode_choice::choose_agent_mode_handler,
        changes_router::get_agent_session_changes_handler,
        changes_router::get_agent_session_changes_patch_handler,
        changes_router::refresh_agent_session_changes_handler,
        tool_approvals::answer_tool_approval_handler,
        app_connections::app_connected_handler,
        crate::computers::claude::claude_sign_in_handler,
        crate::computers::claude::claude_sign_in_complete_handler,
        crate::computers::claude::claude_sign_out_handler,
        crate::computers::claude::claude_mode_handler,
        crate::computers::next_wake::set_next_wake_handler,
        crate::computers::events::list_teammate_events_handler,
        crate::computers::events::ack_teammate_events_handler,
        crate::computers::screen::ticket_handler,
    ),
    components(schemas(
        team_agents_core::voice::Voice,
        team_agents_core::browser_network::AgentBrowserNetwork,
        team_agents_core::browser_network::DirectReason,
        team_agents_core::browser_network::LeaseRenewal,
        team_agents_core::browser_network::RenewLease,
        team_agents_core::browser_network::LeaseRenewed,
        team_agents_core::browser_network::ProxyFailed,
        team_agents_core::browser_network::ProxyCountry,
        team_agents_core::browser_network::ProxyScheme,
        team_agents_core::browser_network::ProxyUpstream,
        team_agents_core::browser_proxies::BrowserNetworkEvents,
        team_agents_core::browser_proxies::BrowserNetworkEvent,
        team_agents_core::browser_proxies::BrowserNetworkEventKind,
        team_agents_core::browser_proxies::BrowserNetworkEventReason,
        team_agents_core::browser_proxies::EventCursor,
        team_agents_core::people::PeopleAnswer,
        team_agents_core::people::PersonAnswer,
        team_agents_core::people::PeopleList,
        team_agents_core::people::PersonCard,
        team_agents_core::people::PersonRow,
        team_agents_core::people::PersonView,
        team_agents_core::people::PersonKey,
        team_agents_core::people::Feeling,
        team_agents_core::people::Stance,
        team_agents_core::people::Channel,
        team_agents_core::people::Importance,
        team_agents_core::people::ByChannel,
        team_agents_core::people::Reflection,
        team_agents_core::people::Interaction,
        team_agents_core::people::FeelingPoint,
        team_agents_core::people::UnavailableReason,
        CodingAgent,
        CodingAgentsResponse,
        CreateAgentSessionRequest,
        CreateAgentSessionResponse,
        CreateSessionThread,
        ControlRequest,
        ControlResponse,
        ControlStatusDto,
        AgentSessionQueueResponse,
        QueuedActionDto,
        EditQueuedActionRequest,
        AgentAction,
        AgentActionId,
        PromptAttachment,
        AgentSessionResponse,
        PreviewAgentSessionsRequest,
        PreviewAgentSessionsResponse,
        AgentSessionPreviewDto,
        AgentSessionPreviewData,
        WithAgentSessionId,
        RenameAgentSessionRequest,
        SetAgentSessionArchivedRequest,
        PullRequestUrl,
        SessionPullRequestsResponse,
        PullRequestSessionsResponse,
        PullRequestUrls,
        PullRequestsSessionsResponse,
        LinkTaskRequest,
        LinkedTaskResponse,
        AgentUpdates,
        AgentUpdate,
        AgentUpdateKind,
        PullRequestSessions,
        PullRequestLinkedSession,
        SessionPullRequestLink,
        PullRequestLinkSource,
        SessionStatusDto,
        AgentSessionLogResponse,
        AgentSessionFoldedLogResponse,
        AgentSessionLogEntryDto,
        SessionBot,
        LogFrameDto,
        LogDirectionDto,
        SandboxSize,
        SandboxSizeBody,
        CodingPreferencesBody,
        AutoArchivePreferencesBody,
        AutoArchiveOverridesBody,
        ArchiveCause,
        SessionAutoArchiveResponse,
        LoadAgentModelsRequest,
        LoadAgentModelsResponse,
        CredentialRejectedResponse,
        AgentModelDto,
        AgentModelsStatusDto,
        ModelHarnessDto,
        AgentRepositoriesResponse,
        AgentModeChoiceRequest,
        AgentModeChoiceResponse,
        AgentMode,
        AgentRepositoryBranchesResponse,
        AgentRepositoryDto,
        AgentSessionChangesResponse,
        AgentSessionChangesPatchResponse,
        ChangesetDto,
        ChangedFileDto,
        GitRefDto,
        CaptureAttemptDto,
        CaptureOutcomeDto,
        ChangesetSourceDto,
        FileChangeKindDto,
        AnswerToolApprovalRequest,
        AppConnectedRequest,
        AnswerToolApprovalResponse,
        ToolApprovalAnswerDto,
        ToolApprovalStatusDto,
        crate::computers::claude::ClaudeSignInStarted,
        crate::computers::next_wake::NextWakeRequest,
        crate::computers::next_wake::NextWakeRecorded,
        crate::computers::events::TeammateEventPage,
        crate::computers::events::AckTeammateEventsRequest,
        crate::computers::events::TeammateEventsAcked,
        teammate_events::domain::models::LoggedEvent,
        teammate_events::domain::event::TeammateEvent,
        teammate_events::domain::event::MessagePosted,
        teammate_events::domain::event::MailReceived,
        teammate_events::domain::event::ComputerControl,
        teammate_events::domain::event::UsageRestored,
        teammate_events::domain::event::EventsOverflowed,
        crate::computers::claude::ClaudeSignInError,
        crate::computers::claude::SignInRecoveryCode,
        crate::computers::claude::ClaudeSignInComplete,
        crate::computers::claude::ClaudeSignedIn,
        crate::computers::claude::ClaudeModeResponse,
        crate::computers::claude::ClaudeAccountStatus,
        crate::computers::screen::ScreenTicketRequest,
        crate::computers::screen::ScreenTicket,
    )),
    tags(
        (name = "agent-sessions", description = "Agent sessions"),
        (name = "teammates", description = "Agent teammates: their own connected apps, and who they know, for their owners"),
        (name = "agent-models", description = "Fresh provider model discovery"),
        (name = "agent-repositories", description = "Repositories a coding session can work on"),
        (name = "agent-mode-choice", description = "Whether a composer prompt goes to a chat or a coding agent"),
        (name = "computers", description = "Claude sign-in on Macro computers"),
        (name = "voices", description = "Voices agent teammates speak with on calls"),
        (name = "team-agents", description = "Agent teammates' browser networks: residential proxy leases and their events")
    )
)]
pub struct ApiDoc;
