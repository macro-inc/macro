//! Issue reports: `POST /brain/teammate/issue-reports`, a teammate's runtime
//! telling Macro's engineers what it found broken, and the channel the
//! "Teammate Reports" bot posts them to (`crates/teammate_issue_reports`).

use std::sync::Arc;

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use entity_access::domain::models::{
    BotReceiptScope, Entity, EntityAccessReceipt, EntityPermission, EntityType, ParticipantRole,
};
use macro_env::Environment;
use messages::domain::{
    api::MessageCommands,
    models::{MessageAttribution, PostMessage, PostMessageNotificationPolicy},
};
use teammate_issue_reports::{
    domain::{
        models::{IssueCategory, IssueReport, IssueReportError, TraceId},
        ports::ReportChannel,
        service::IssueReports,
    },
    outbound::pg_issue_reports::PgIssueReports,
    target::ReportTarget,
};
use tracing::{Instrument, field::Empty};
use uuid::Uuid;

use super::{BAD_WAKE, HarnessTeams, TeammateRoutes, caller, named_wake, refusal};

/// The reports the harness files.
pub(crate) type Reports = IssueReports<PgIssueReports, EngineersChannel>;

/// What the routes need: the reports, the teammates' names, and where the
/// harness runs.
pub(crate) struct IssueReportRoutes {
    pub(crate) reports: Reports,
    pub(crate) teams: HarnessTeams,
    pub(crate) environment: Environment,
}

/// Compose the reports on the harness's pool, posting to `channel`, this
/// environment's engineers' channel, when it has one.
pub(crate) fn issue_reports(
    pool: sqlx::PgPool,
    teams: HarnessTeams,
    environment: Environment,
    channel: Option<EngineersChannel>,
) -> Arc<IssueReportRoutes> {
    Arc::new(IssueReportRoutes {
        reports: IssueReports::new(PgIssueReports::new(pool), channel),
        teams,
        environment,
    })
}

/// The engineers' channel, posted to as the "Teammate Reports" system bot.
pub(crate) struct EngineersChannel {
    messages: Arc<dyn MessageCommands>,
    channel_id: Uuid,
}

impl EngineersChannel {
    /// Post through `messages` to `target`.
    pub(crate) fn new(messages: Arc<dyn MessageCommands>, target: ReportTarget) -> Self {
        Self {
            messages,
            channel_id: target.channel_id,
        }
    }
}

impl ReportChannel for EngineersChannel {
    async fn post(
        &self,
        id: Uuid,
        thread: Option<Uuid>,
        markdown: String,
    ) -> Result<(), rootcause::Report> {
        // The channel is this environment's typed constant, never the
        // teammate's choice, so the bot's right to post in it is Macro's own
        // configuration: no membership row backs it, as no `bots` row
        // backs a system bot.
        let access = EntityAccessReceipt::try_new_bot(
            bot_id::TEAMMATE_REPORTS_BOT_ID.into_storage_id(),
            BotReceiptScope::Channel {
                channel_id: self.channel_id,
            },
            Entity {
                entity_id: self.channel_id.to_string(),
                entity_type: EntityType::Channel,
            },
            EntityPermission::ChannelRole {
                role: ParticipantRole::Member,
            },
        )
        .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        // A new problem notifies the channel; a repeat is quiet, in its thread.
        let notification_policy = if thread.is_some() {
            PostMessageNotificationPolicy::Silent
        } else {
            PostMessageNotificationPolicy::Default
        };
        self.messages
            .post_from_event(
                access,
                id,
                PostMessage {
                    id: None,
                    attribution: MessageAttribution::Unprompted,
                    notification_policy,
                    content: markdown,
                    thread_id: thread,
                    anchor: None,
                    mentions: Vec::new(),
                    attachments: Vec::new(),
                    nonce: None,
                },
            )
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        Ok(())
    }
}

/// A report as the runtime sends it (`reportIssue` in the teammate package).
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ReportBody {
    id: Uuid,
    category: IssueCategory,
    capability: Option<String>,
    summary: String,
    what_i_was_doing: String,
    what_i_tried: String,
    trace_id: Option<String>,
    runtime_version: Option<String>,
}

/// `POST /brain/teammate/issue-reports`: file a report in the wake
/// `X-Macro-Agent-Session-Id` names, if any, and post it to the engineers.
/// Idempotent on its id. Answers `{outcome}` (`posted`, `repeated` with
/// `reports`, `recorded`, `rateLimited`).
pub(super) async fn report_issue(
    State(state): State<Arc<TeammateRoutes>>,
    headers: HeaderMap,
    Json(body): Json<ReportBody>,
) -> Response {
    let span = tracing::info_span!(
        "teammate.report_issue",
        report.id = %body.id,
        report.category = <&'static str>::from(body.category),
        agent.wake.id = Empty,
        agent.user.id = Empty,
        agent.team.id = Empty,
        outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let brain = match caller(&state, &headers, &span).await {
            Ok(brain) => brain,
            Err(response) => return response,
        };
        let wake = match named_wake(&headers, Utc::now()) {
            Ok(wake) => wake,
            Err(_) => {
                return refusal(&span, StatusCode::BAD_REQUEST, "invalid_input", BAD_WAKE);
            }
        };
        if let Some(wake) = wake {
            span.record("agent.wake.id", tracing::field::display(wake));
        }
        let trace_id = match body.trace_id.as_deref().map(TraceId::parse).transpose() {
            Ok(trace_id) => trace_id,
            Err(error) => {
                return refusal(
                    &span,
                    StatusCode::BAD_REQUEST,
                    "invalid_input",
                    &error.to_string(),
                );
            }
        };
        let routes = &state.issue_reports;
        let agent_name = match routes.teams.name_of(&brain.user_id).await {
            Ok(Some(name)) => name,
            Ok(None) => {
                return refusal(
                    &span,
                    StatusCode::FORBIDDEN,
                    "forbidden",
                    "only a teammate reports issues",
                );
            }
            Err(report) => {
                tracing::error!(parent: &span, error = ?report, "could not read a teammate's name");
                return refusal(
                    &span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    "try again",
                );
            }
        };
        let report = IssueReport {
            id: body.id,
            agent: brain.user_id.clone(),
            agent_name,
            team_id: brain.team_id,
            category: body.category,
            capability: body.capability,
            summary: body.summary,
            what_i_was_doing: body.what_i_was_doing,
            what_i_tried: body.what_i_tried,
            trace_id,
            wake_id: wake.map(|wake| wake.0),
            runtime_version: body.runtime_version,
            environment: routes.environment,
        };
        match routes.reports.report(report, Utc::now()).await {
            Ok(outcome) => {
                span.record("outcome", <&'static str>::from(outcome));
                span.record("http.response.status_code", 200);
                Json(outcome).into_response()
            }
            Err(IssueReportError::InvalidInput(message)) => {
                refusal(&span, StatusCode::BAD_REQUEST, "invalid_input", &message)
            }
            Err(error @ IssueReportError::Internal(_)) => {
                tracing::error!(parent: &span, error = ?error, "could not file a teammate's issue report");
                refusal(
                    &span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    "try again with the same id",
                )
            }
        }
    }
    .instrument(span.clone())
    .await
}
