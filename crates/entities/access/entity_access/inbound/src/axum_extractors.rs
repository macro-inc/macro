//! Axum extractors for entity access control.
//!
//! These extractors validate that the requesting user has sufficient
//! access to the entity being accessed.

#[cfg(test)]
mod test;
#[cfg(test)]
mod test_support;

mod account_manager;
mod agent_session;
mod bot;
mod call;
mod channel;
mod chat;
mod database;
mod document;
mod entity_body;
mod entity_permission;
mod foreign_entity;
mod form;
mod history;
mod initiative;
mod pin;
mod principal;
mod project;
mod reminder;
mod scheduled_action;
mod team;
mod thread;

pub use account_manager::{document_scopes, entity_scopes, refuse_out_of_scope};
pub use agent_session::AgentSessionAccessLevelExtractor;
pub use call::{CallAccessLevelExtractor, CallWithChannelIdAccessLevelExtractor};
pub use channel::ChannelAccessLevelExtractor;
pub use chat::ChatAccessLevelExtractor;
pub use database::DatabaseAccessLevelExtractor;
pub use document::{DocumentAccessExtractor, MissingDocument, missing_document};
pub use entity_body::EntityBodyAccessLevelExtractor;
pub use entity_permission::EntityPermissionExtractor;
pub use foreign_entity::ForeignEntityAccessLevelExtractor;
pub use form::FormAccessLevelExtractor;
pub use history::HistoryAccessExtractor;
pub use initiative::InitiativeAccessExtractor;
pub use pin::PinAccessLevelExtractor;
pub use principal::{message_sender_entity_access_receipt, principal_entity_access_receipt};
pub use project::{ProjectAccessLevelExtractor, ProjectBodyAccessLevelExtractorV2};
pub use reminder::ReminderAccessExtractor;
pub use scheduled_action::ScheduledActionAccessExtractor;
pub use team::{MacroUserTeamExtractorV2, OptionalMacroUserTeamExtractorV2, user_team_receipt};
pub use thread::ThreadAccessLevelExtractor;

use std::borrow::Cow;

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use entity_access_core::models::AccessError;
use macro_authorization_core::models::ScopeSet;
use macro_authorization_inbound::MacroAuthorizationRejection;
use model_error_response::ErrorResponse;

pub use entity_access_core::models::RequiredPermission;

/// Error type for access extractors that can be returned as HTTP responses.
#[derive(Debug, thiserror::Error)]
pub enum ExtractorError {
    /// User does not have access to the requested resource.
    #[error("User does not have access to the requested resource")]
    Unauthorized,

    /// User credentials were rejected by the authorization service.
    #[error("{message}")]
    Authorization {
        /// HTTP status returned by the authorization extractor.
        status: StatusCode,
        /// Error message returned by the authorization extractor.
        message: Cow<'static, str>,
        /// The scopes an account manager's grant lacks, kept for the
        /// response header.
        account_manager_scope: Option<ScopeSet>,
    },

    /// User does not have access with a specific message.
    #[error("{0}")]
    UnauthorizedWithMessage(&'static str),

    /// Bad request parameters.
    #[error("Bad request: {0}")]
    BadRequest(&'static str),

    /// Requested resource was not found.
    #[error("Not found: {0}")]
    NotFound(&'static str),

    /// Internal server error.
    #[error("Internal server error")]
    Internal,

    /// Database error.
    #[error("Database error")]
    Database,
}

impl From<AccessError> for ExtractorError {
    fn from(err: AccessError) -> Self {
        match err {
            AccessError::Unauthorized => ExtractorError::Unauthorized,
            AccessError::UnauthorizedWithMessage(msg) => {
                ExtractorError::UnauthorizedWithMessage(msg)
            }
            AccessError::BadRequest(msg) => ExtractorError::BadRequest(msg),
            AccessError::NotFound(msg) => ExtractorError::NotFound(msg),
            AccessError::Unavailable(_) => ExtractorError::Database,
            AccessError::Internal(_) => ExtractorError::Internal,
        }
    }
}

impl From<MacroAuthorizationRejection> for ExtractorError {
    fn from(
        MacroAuthorizationRejection {
            status,
            message,
            account_manager_scope,
        }: MacroAuthorizationRejection,
    ) -> Self {
        Self::Authorization {
            status,
            message,
            account_manager_scope,
        }
    }
}

impl IntoResponse for ExtractorError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ExtractorError::Authorization {
                status,
                message,
                account_manager_scope,
            } => {
                // The authorization rejection renders itself, header and all.
                return MacroAuthorizationRejection {
                    status,
                    message,
                    account_manager_scope,
                }
                .into_response();
            }
            error @ (ExtractorError::Unauthorized | ExtractorError::UnauthorizedWithMessage(_)) => {
                (StatusCode::UNAUTHORIZED, error.to_string().into())
            }
            error @ ExtractorError::BadRequest(_) => {
                (StatusCode::BAD_REQUEST, error.to_string().into())
            }
            error @ ExtractorError::NotFound(_) => {
                (StatusCode::NOT_FOUND, error.to_string().into())
            }
            error @ (ExtractorError::Internal | ExtractorError::Database) => {
                (StatusCode::INTERNAL_SERVER_ERROR, error.to_string().into())
            }
        };

        (status, Json(ErrorResponse { message })).into_response()
    }
}

mod external_chat;
pub use external_chat::ExternalChatAccessLevelExtractor;
