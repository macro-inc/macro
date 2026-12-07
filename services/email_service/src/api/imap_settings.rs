//! Settings for one authenticated owner, fenced to the current credential generation.
use super::{
    context::{ApiContext, AuthorizationService},
    imap::{ConnectionError, ImapConnectionErrorResponse},
};
use axum::{
    Json,
    extract::{Path, State},
};
use email_core::mailbox::imap_settings::{ImapMailboxSettings, UpdateImapMailboxSettings};
use macro_authorization_inbound::AccountHolderOrInternal;
use macro_authorization_inbound::MacroAuthorizationExtractor;
use uuid::Uuid;

#[utoipa::path(
    get,
    path = "/email/links/{link_id}/imap/settings",
    params(
        ("link_id" = Uuid, Path)
    ),
    operation_id = "get_imap_mailbox_settings",
    responses(
        (status = 200, body = ImapMailboxSettings),
        (status = 404, body = ImapConnectionErrorResponse)
    )
)]
#[tracing::instrument(skip_all, fields(link_id = %link), err)]
pub(crate) async fn get_settings(
    State(ctx): State<ApiContext>,
    Path(link): Path<Uuid>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, AccountHolderOrInternal>,
) -> Result<Json<ImapMailboxSettings>, ConnectionError> {
    Ok(Json(
        ctx.imap_connections
            .mail_settings(&authorization.authorization.user.macro_user_id, link)
            .await?,
    ))
}

#[utoipa::path(
    patch,
    path = "/email/links/{link_id}/imap/settings",
    params(
        ("link_id" = Uuid, Path)
    ),
    operation_id = "update_imap_mailbox_settings",
    request_body = UpdateImapMailboxSettings,
    responses(
        (status = 200, body = ImapMailboxSettings),
        (status = 400, body = ImapConnectionErrorResponse),
        (status = 404, body = ImapConnectionErrorResponse),
        (status = 409, body = ImapConnectionErrorResponse)
    )
)]
#[tracing::instrument(skip_all, fields(link_id = %link), err)]
pub(crate) async fn update_settings(
    State(ctx): State<ApiContext>,
    Path(link): Path<Uuid>,
    authorization: MacroAuthorizationExtractor<AuthorizationService, AccountHolderOrInternal>,
    Json(change): Json<UpdateImapMailboxSettings>,
) -> Result<Json<ImapMailboxSettings>, ConnectionError> {
    Ok(Json(
        ctx.imap_connections
            .edit_mail_settings(
                &authorization.authorization.user.macro_user_id,
                link,
                &change,
            )
            .await?,
    ))
}
