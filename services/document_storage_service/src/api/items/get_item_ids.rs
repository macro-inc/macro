use crate::api::MACRO_INTERNAL_USER_ID;
use crate::api::context::{ApiContext, AuthorizationService};
use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use macro_db_client::item_access::get_accessible_items::OwnItems;
use shared_types::document_storage_service_internal::GetItemIDsResponse;
use {
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternal,
};

#[derive(serde::Deserialize)]
pub struct Params {
    pub item_type: Option<String>,
    pub exclude_owned: Option<bool>,
}

/// Gets the ids of the items the user has access to
#[tracing::instrument(skip(ctx, user), fields(user_id=?user.authorization.user.macro_user_id))]
pub async fn get_item_ids_handler(
    State(ctx): State<ApiContext>,
    user: MacroAuthorizationExtractor<AuthorizationService, UserOrInternal>,
    Query(Params {
        item_type,
        exclude_owned,
    }): Query<Params>,
) -> Result<(StatusCode, Json<GetItemIDsResponse>), (StatusCode, String)> {
    tracing::info!("get_item_ids");

    let user_id = user.authorization.user.user_context.user_id.clone();

    if matches!(user_id.as_str(), "" | MACRO_INTERNAL_USER_ID) {
        return Err((
            StatusCode::UNAUTHORIZED,
            "No user id found in context".to_string(),
        ));
    }

    let items = match macro_db_client::item_access::get_accessible_items::get_user_accessible_items(
        &ctx.db,
        &user_id,
        item_type,
        if exclude_owned.unwrap_or_default() {
            OwnItems::Excluded
        } else {
            OwnItems::Included
        },
    )
    .await
    {
        Ok(items) => items,
        Err(e) => {
            tracing::error!(error=?e, "unable to get item ids");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "unable to get item ids".to_string(),
            ));
        }
    };

    Ok((StatusCode::OK, Json(GetItemIDsResponse { items })))
}
