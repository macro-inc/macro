//! `POST /search/email/correspondents`: suggests correspondents from the
//! caller's readable mail for `from:` and `to:` operators in Mail search.

use axum::{
    extract::{self, State},
    response::Json,
};
use macro_authorization_inbound::{MacroAuthorizationExtractor, UserOrInternal};
use macro_user_id::user_id::MacroUserId;
use search_service_core::adapters::SearchAdapters;
use search_service_core::email_correspondents::{
    CorrespondentOperator, CorrespondentQuery, CorrespondentSuggestError,
};
use search_types::email::{
    EmailCorrespondentOperator, EmailCorrespondentSuggestion, EmailCorrespondentSuggestionsRequest,
    EmailCorrespondentSuggestionsResponse,
};
use shared_types::response::ErrorResponse;

use crate::api::{
    context::SearchHandlerState,
    search::{
        caller::{caller_label, draws_api_key_allowance},
        simple::SearchError,
    },
};

#[cfg(test)]
mod test;

fn core_operator(operator: EmailCorrespondentOperator) -> CorrespondentOperator {
    match operator {
        EmailCorrespondentOperator::From => CorrespondentOperator::From,
        EmailCorrespondentOperator::To => CorrespondentOperator::To,
    }
}

/// Suggest email correspondents matching a `from:` or `to:` operator value
#[utoipa::path(
    post,
    path = "/search/email/correspondents",
    operation_id = "suggest_email_correspondents",
    request_body = EmailCorrespondentSuggestionsRequest,
    responses(
        (status = 200, body = EmailCorrespondentSuggestionsResponse),
        (status = 401, body = ErrorResponse),
        (status = 429, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
        (status = 504, body = ErrorResponse),
    )
)]
#[tracing::instrument(
    name = "search.email_correspondents_http",
    skip_all,
    fields(search.caller = tracing::field::Empty)
)]
pub async fn handler<Adapters: SearchAdapters>(
    State(ctx): State<SearchHandlerState<Adapters>>,
    authorization: MacroAuthorizationExtractor<Adapters::Authorization, UserOrInternal>,
    extract::Json(req): extract::Json<EmailCorrespondentSuggestionsRequest>,
) -> Result<Json<EmailCorrespondentSuggestionsResponse>, SearchError> {
    let user = &authorization.authorization.user;
    tracing::Span::current().record("search.caller", caller_label(user));

    let raw_user_id = &user.user_context.user_id;
    if raw_user_id.is_empty() {
        return Err(SearchError::NoUserId);
    }
    let user_id = MacroUserId::parse_from_str(raw_user_id)
        .map_err(|_| SearchError::InvalidUserId)?
        .lowercase();

    if draws_api_key_allowance(user) {
        search_service_core::admission::draw_search_allowance(
            &*ctx.api_key_search_buckets,
            &user_id,
        )
        .await?;
    }

    let suggestions = ctx
        .email_correspondents()
        .suggest(
            &user_id,
            CorrespondentQuery {
                operator: core_operator(req.operator),
                query: req.query,
                limit: req.limit,
            },
        )
        .await
        .map_err(|error| match error {
            CorrespondentSuggestError::TimedOut => SearchError::CorrespondentLookupTimedOut,
            CorrespondentSuggestError::Source(report) => {
                SearchError::InternalError(anyhow::anyhow!("{report}"))
            }
        })?;

    Ok(Json(EmailCorrespondentSuggestionsResponse {
        results: suggestions
            .into_iter()
            .map(|item| EmailCorrespondentSuggestion {
                email: item.email,
                name: item.name,
            })
            .collect(),
    }))
}
