//! HTTP adapter for live database question proposals.

use super::context::{ApiContext, DcsAuthorizationService, DcsChatModelAccess};
use super::structured_completion::StructuredCompletionError;
use crate::cognition::service::database_query::{self, DatabaseQueryAnswer, DatabaseQueryRequest};
use ai_billing_inbound::admission::admission_status;
use axum::{Json, extract::State, http::StatusCode};
use std::sync::Arc;
use std::time::Duration;
use tracing::Instrument;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

const QUERY_TIMEOUT: Duration = Duration::from_secs(90);

#[cfg(test)]
mod test;

fn discovery_tools() -> ai_toolset::AsyncToolCollection<agent_tools::ToolServiceContext> {
    ai_toolset::AsyncToolCollection::new().add_subtoolset::<agent_tools::ToolDatabasesToolContext>(
        databases_inbound::toolset::databases_read_only_toolset(),
    )
}

#[utoipa::path(post, path = "/database-query", request_body = DatabaseQueryRequest,
    responses((status = 200, body = DatabaseQueryAnswer),
        (status = 401, description = "Unauthorized"),
        (status = 402, body = StructuredCompletionError),
        (status = 403, body = StructuredCompletionError),
        (status = 500, body = StructuredCompletionError),
        (status = 503, body = StructuredCompletionError),
        (status = 504, body = StructuredCompletionError)))]
#[tracing::instrument(skip_all, fields(fusionauth_user_id = %user.authorization.user.user_context.fusion_user_id,
    database_query.model = %request.model), err)]
pub async fn generate_database_query(
    State(state): State<ApiContext>,
    model_access: DcsChatModelAccess,
    user: MacroAuthorizationExtractor<DcsAuthorizationService, UserOrInternal>,
    Json(mut request): Json<DatabaseQueryRequest>,
) -> Result<Json<DatabaseQueryAnswer>, StructuredCompletionError> {
    // A caller that has not reloaded since a model retired still names it.
    request.model =
        agent_loop::current_model(&request.model, ai_chat_core::models::CHAT_MODELS).to_owned();
    if !model_access.has_access(&request.model) {
        return Err(StructuredCompletionError {
            error: format!("No access to model {}", request.model),
            status: StatusCode::FORBIDDEN,
            code: None,
        });
    }
    let user_id = user.authorization.user.macro_user_id.clone();
    state
        .ai_admission
        .admit(&user_id, ai_usage_core::AiFeature::DynamicCompletionsApi)
        .instrument(tracing::info_span!("database_query.admission"))
        .await
        .map_err(|error| StructuredCompletionError {
            error: error.to_string(),
            status: admission_status(error),
            code: Some(error.code().to_string()),
        })?;
    // The adapter wires only view-capped database tools; no connector discovery.
    let reference = database_sql_runner_inbound::toolset::SQL_READ_GUIDE.to_owned();
    let tools = Arc::new(discovery_tools());
    let result = tokio::time::timeout(
        QUERY_TIMEOUT,
        database_query::generate(
            request,
            reference,
            tools,
            state.tool_service_context.clone(),
            ai_usage_core::UsageContext::new(
                ai_usage_core::AiFeature::DynamicCompletionsApi,
                user_id,
            ),
        ),
    )
    .await;
    match result {
        Ok(Ok(answer)) => Ok(Json(answer)),
        Ok(Err(error)) => Err(StructuredCompletionError {
            error: format!("Database query generation failed: {error}"),
            status: StatusCode::INTERNAL_SERVER_ERROR, code: None,
        }),
        Err(_) => Err(StructuredCompletionError {
            error: "The database question took too long. Try a more specific question or choose a database.".into(),
            status: StatusCode::GATEWAY_TIMEOUT, code: None,
        }),
    }
}
