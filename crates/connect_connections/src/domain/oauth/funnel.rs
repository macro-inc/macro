//! The connect funnel's events and report.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::domain::funnel::{FunnelEvent, FunnelReport, FunnelStep, attempt_id};
use connect_core::domain::Error;

use super::{OAuthService, models::OAuthState};

impl OAuthService {
    /// Records a funnel step. A failed write is logged: counting never fails
    /// or stops a connect or a tool call.
    pub(super) async fn funnel(&self, event: FunnelEvent<'_>) {
        if let Err(error) = self.repository.record_funnel(&event).await {
            tracing::warn!(error = ?error, step = event.step.as_str(), "couldn't record a funnel step");
        }
    }

    /// A funnel step of the attempt `state` came from. A state with no
    /// connect session (the API consent that follows an MCP one) counts as
    /// part of the attempt before it, so records nothing.
    pub(super) async fn funnel_state(
        &self,
        state: &OAuthState,
        step: FunnelStep,
        detail: Option<&str>,
        workspace_id: Option<&str>,
        connection_id: Option<Uuid>,
    ) {
        let Some(token) = &state.session_token else {
            return;
        };
        self.funnel(FunnelEvent {
            attempt: &attempt_id(token),
            customer_id: state.customer_id,
            user_id: &state.user_id,
            app_id: &state.app_id,
            step,
            detail,
            workspace_id,
            connection_id,
        })
        .await;
    }

    /// Counts an agent's tool call toward the funnel: the first one after an
    /// install is its attempt's `first_tool_call`. Never fails.
    pub async fn record_tool_call(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    ) {
        // A vendor MCP client names any tool it likes: keep it short and printable.
        let tool: String = tool.chars().filter(|c| !c.is_control()).take(100).collect();
        let detail = if ok { tool } else { format!("{tool} failed") };
        if let Err(error) = self
            .repository
            .record_first_tool_call(customer_id, user_id, app_id, &detail)
            .await
        {
            tracing::warn!(error = ?error, "couldn't record a tool call in the funnel");
        }
    }

    /// The connect funnel of `app_id` for attempts that started in
    /// `[from, to)`, one customer's when given.
    #[tracing::instrument(name = "connect.funnel.report", skip_all, fields(app_id = %connect_core::domain::models::log_app_id(app_id), rows, outcome), err)]
    pub async fn funnel_report(
        &self,
        app_id: &str,
        customer_id: Option<Uuid>,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<FunnelReport, Error> {
        let rows = match self
            .repository
            .funnel_rows(app_id, customer_id, from, to)
            .await
        {
            Ok(rows) => rows,
            Err(error) => {
                tracing::Span::current().record("outcome", "error");
                return Err(error);
            }
        };
        tracing::Span::current().record("rows", rows.len());
        tracing::Span::current().record("outcome", "ok");
        Ok(crate::domain::funnel::report(app_id, from, to, rows))
    }
}
