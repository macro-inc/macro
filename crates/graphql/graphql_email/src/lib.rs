//! GraphQL inbound adapter for the email domain: email message object types
//! and the DataLoader-backed Soup email-message edge.
#![deny(missing_docs)]

mod focus;
mod loaders;
mod mutation;
mod send;
pub use send::{
    EmailSendAttemptInput, EmailSendAttemptPayload, GraphqlEmailSendMutation, PendingEmailSends,
    load_pending_sends, load_send_attempt,
};
mod objects;
mod operation;
#[cfg(test)]
mod test_support;
mod user_objects;
mod user_query;

pub use focus::{
    EmailFocusContext, EmailFocusReader, EmailThreadFocusLoader, GraphqlEmailFocusCategory,
    GraphqlEmailImportanceTrend, GraphqlEmailThreadFocus, email_thread_focus_loader,
    load_email_focus_thread_ids, load_email_thread_focus,
};
pub use loaders::{
    EmailContentKey, EmailContentLimits, EmailContentLoad, EmailContentLoader, EmailContentMessage,
    EmailServiceEmailContentReader, EmailThreadMailProjectionDataLoader,
    EmailThreadMailProjectionLoad, EmailThreadMailProjectionLoader, EmailThreadMetadataDataLoader,
    EmailThreadMetadataLoad, EmailThreadMetadataLoader, EmailThreadUnavailable,
    NoOpSoupEmailContentEdgeReader, SoupEmailContentEdgeReader, SoupEmailEdgeReader,
    SoupEmailThreadMailProjectionEdgeReader, SoupEmailThreadMetadataEdgeReader,
    email_content_loader, email_thread_mail_projection_loader, email_thread_metadata_loader,
};
pub use mutation::{
    DeleteEmailDraftInput, DeleteEmailDraftPayload, EmailMutationService,
    EmailThreadMutationLoadFuture, EmailThreadMutationOutput, GraphqlEmailMutation,
    MarkEmailThreadSeenInput, MarkEmailThreadUnreadInput, SaveEmailDraftContactInput,
    SaveEmailDraftInput, SaveEmailDraftPayload, UpdateEmailThreadLabelInput, draft_mutation_error,
};
pub use objects::{
    GraphqlMailDraftState, GraphqlMailPreviewMessage, GraphqlSoupEmailMessage,
    email_message_selection_requires_full_payload, load_email_messages,
    load_email_thread_mail_projection, load_email_thread_metadata, load_latest_email_message,
};
pub use user_objects::{
    GraphqlEmailLabel, GraphqlEmailLink, GraphqlEmailLinkSettings, GraphqlEmailProvider,
    GraphqlEmailSyncStatus,
};
pub use user_query::GraphqlEmailQuery;
