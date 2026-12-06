//! Link-scoped gateway over the in-process IMAP engine.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use email::domain::mailbox::{
    MailboxGateway, MailboxKey,
    credentials::{CredentialHealth, MailboxCredentialHealthRepository},
    projection::MailboxAttachmentAccess,
};
use email_api_client::domain::models::*;
use imap_engine::domain::{inbound::ImapEngine, models};
use std::sync::Arc;

mod drafts;
#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod in_process_test;
mod mime;
#[cfg(test)]
mod test;

/// The IMAP adapter uses a fenced mailbox binding, never an OAuth token.
#[derive(Clone)]
pub struct ImapMailboxGateway {
    pub engine: Arc<dyn ImapEngine>,
    /// Admission class of every call this gateway makes.
    pub class: models::OperationClass,
    pub health: email::outbound::mailbox_pg::PgMailboxSync,
}

/// Inbox credentials whose `$` tags stay, so their server is read only once.
static KEYWORD_CLEANUP_SKIPPED: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashSet<(uuid::Uuid, i64)>>,
> = std::sync::LazyLock::new(Default::default);

impl ImapMailboxGateway {
    /// Drop the `$` keywords this inbox imported as tags before they were
    /// recognized as the server's. Gmail labels are tags even when they start
    /// with `$`, so a Gmail account, or one whose server is unknown, is left as is.
    #[tracing::instrument(skip_all, fields(mailbox.link_id = %mailbox.link_id), err)]
    async fn prune_internal_keyword_tags(&self, mailbox: MailboxKey) -> Result<(), EmailApiError> {
        let unavailable = |_| EmailApiError::Transient {
            message: "IMAP keyword cleanup unavailable".into(),
        };
        let credentials = (mailbox.link_id, mailbox.grant_generation);
        if KEYWORD_CLEANUP_SKIPPED
            .lock()
            .is_ok_and(|set| set.contains(&credentials))
        {
            return Ok(());
        }
        if !self
            .health
            .has_internal_keyword_labels(mailbox.link_id)
            .await
            .map_err(unavailable)?
        {
            return Ok(());
        }
        let settings = self.engine.mail_settings(binding(mailbox)).await;
        let settings = self.record(mailbox, settings).await?;
        if settings
            .features
            .is_none_or(|features| features.gmail_extensions)
        {
            if let Ok(mut set) = KEYWORD_CLEANUP_SKIPPED.lock() {
                set.insert(credentials);
            }
            return Ok(());
        }
        self.health
            .prune_internal_keyword_labels(mailbox)
            .await
            .map_err(unavailable)
    }
}

pub(super) fn binding(mailbox: MailboxKey) -> models::Binding {
    models::Binding {
        link_id: mailbox.link_id,
        sync_generation: imap_engine::domain::models::SyncGeneration::new(mailbox.sync_generation),
        grant_generation: imap_engine::domain::models::GrantGeneration::new(
            mailbox.grant_generation,
        ),
    }
}

/// The engine's id for a provider id. The engine never issues one outside its
/// id rules, so such an id names nothing.
pub(super) fn message_id(id: &str) -> Result<models::MessageId, EmailApiError> {
    models::MessageId::new(id).map_err(|_| EmailApiError::NotFound)
}

impl ImapMailboxGateway {
    pub fn with_operation_class(mut self, class: models::OperationClass) -> Self {
        self.class = class;
        self
    }

    pub async fn record<T>(
        &self,
        mailbox: MailboxKey,
        result: Result<T, models::Error>,
    ) -> Result<T, EmailApiError> {
        if matches!(result, Err(models::Error::CredentialsRejected)) {
            let recorded = self
                .health
                .record(
                    MailboxAccess {
                        link_id: mailbox.link_id,
                        sync_generation: mailbox.sync_generation,
                        grant_generation: mailbox.grant_generation,
                    },
                    CredentialHealth::ReauthorizationRequired,
                )
                .await;
            if let Err(error) = recorded {
                tracing::warn!(?error, mailbox.link_id = %mailbox.link_id, "IMAP credential health update failed");
            }
        }
        result.map_err(error)
    }

    pub(crate) async fn mime(
        &self,
        mailbox: MailboxKey,
        id: &str,
    ) -> Result<Vec<u8>, EmailApiError> {
        let id = message_id(id)?;
        let result = self.engine.mime(binding(mailbox), self.class, &id).await;
        self.record(mailbox, result).await
    }

    pub(crate) async fn recent(
        &self,
        mailbox: MailboxKey,
        limit: u16,
    ) -> Result<Vec<models_email::service::message::Message>, EmailApiError> {
        let result = self
            .engine
            .recent_inbox(binding(mailbox), self.class, u32::from(limit))
            .await;
        let sources = self.record(mailbox, result).await?;
        let received = sources.len();
        let messages = sources
            .into_iter()
            .filter_map(|source| {
                let bytes = STANDARD.decode(&source.mime_base64).ok()?;
                mime::parse(mailbox.link_id, &source, &bytes)
                    .ok()
                    .map(|content| content.message)
            })
            .collect::<Vec<_>>();
        let omitted = received - messages.len();
        if omitted > 0 {
            tracing::warn!(mailbox.link_id = %mailbox.link_id, omitted, "IMAP recent inbox omitted unreadable messages");
        }
        Ok(messages)
    }
}

impl MailboxGateway for ImapMailboxGateway {
    #[tracing::instrument(skip_all, fields(mailbox.link_id = %mailbox.link_id), err)]
    async fn folders(&self, mailbox: MailboxKey) -> Result<MailFolderCatalog, EmailApiError> {
        let result = self.engine.folders(binding(mailbox), self.class).await;
        let folders = self
            .record(mailbox, result)
            .await?
            .into_iter()
            .map(|folder| {
                Ok(MailFolder {
                    sync_enabled: folder.sync_enabled,
                    id: ProviderId::new(folder.id)?,
                    parent_id: folder.parent_id.map(ProviderId::new).transpose()?,
                    name: folder.name,
                    role: match folder.role {
                        models::FolderRole::Inbox => FolderRole::Inbox,
                        models::FolderRole::Sent => FolderRole::Sent,
                        models::FolderRole::Drafts => FolderRole::Drafts,
                        models::FolderRole::Archive => FolderRole::Archive,
                        models::FolderRole::Trash => FolderRole::Trash,
                        models::FolderRole::Junk => FolderRole::Junk,
                        models::FolderRole::Other => FolderRole::Other,
                    },
                    has_children: folder.has_children,
                    total_items: folder.total_items,
                })
            })
            .collect::<Result<Vec<_>, EmailApiError>>()?;
        Ok(MailFolderCatalog::Folders(folders))
    }
    #[tracing::instrument(skip_all, fields(mailbox.link_id = %mailbox.link_id), err)]
    async fn changes(
        &self,
        mailbox: MailboxKey,
        folder: &ProviderId,
        position: Option<&StreamToken>,
        _start: RoundStart,
    ) -> Result<MailboxChangePage, EmailApiError> {
        let folder = models::FolderId::new(folder.as_str()).map_err(|_| EmailApiError::NotFound)?;
        let position =
            position.map(|token| models::JournalPosition::new(token.expose().to_owned()));
        let result = self
            .engine
            .changes(binding(mailbox), self.class, &folder, position.as_ref())
            .await;
        let page = self.record(mailbox, result).await?;
        let token = StreamToken::new(page.position.into_string());
        Ok(MailboxChangePage {
            changed: page
                .changed
                .into_iter()
                .map(ProviderId::new)
                .collect::<Result<_, _>>()?,
            removed: page
                .removed
                .into_iter()
                .map(ProviderId::new)
                .collect::<Result<_, _>>()?,
            position: if page.has_more {
                StreamPosition::Continue(token)
            } else {
                StreamPosition::Checkpoint(token)
            },
            reader_revision: page.reader_revision,
        })
    }
    #[tracing::instrument(skip_all, fields(mailbox.link_id = %mailbox.link_id), err)]
    async fn message(
        &self,
        mailbox: MailboxKey,
        id: &ProviderId,
        folders: &[MailFolder],
    ) -> Result<Option<MailboxMessage>, EmailApiError> {
        let result = self
            .engine
            .message(binding(mailbox), self.class, &message_id(id.as_str())?)
            .await;
        let source = match self.record(mailbox, result).await {
            Ok(Some(source)) => source,
            Ok(None) | Err(EmailApiError::NotFound) => return Ok(None),
            Err(error) => return Err(error),
        };
        let bytes = STANDARD
            .decode(&source.mime_base64)
            .map_err(|_| EmailApiError::Transient {
                message: "IMAP service returned invalid message bytes".into(),
            })?;
        let content = mime::parse(mailbox.link_id, &source, &bytes)?;
        let folder = ProviderId::new(source.folder_id.clone())?;
        let role = MailFolder::effective_role(folders, Some(&folder));
        Ok(Some(MailboxMessage {
            draft_correlation: source.draft_correlation,
            content,
            calendar_parts_unavailable: false,
            state: mailbox_state(&source.flags, role),
            folder_id: Some(folder),
            tags: user_tags(source.tags, &source.flags),
            version: Some(source.version),
            // Per-version draft content is an Outlook baseline; IMAP drafts
            // keep comparing versions.
            draft_content: None,
        }))
    }
    async fn admitted_requests(&self, _mailbox: MailboxKey) -> Option<u64> {
        None
    }
    async fn after_catalog(&self, mailbox: MailboxKey) {
        // Convergent cleanup; a failure is retried by the next catalog pass.
        let _ = self.prune_internal_keyword_tags(mailbox).await;
    }
}

impl email::domain::mailbox::commands::MailboxCommandGateway for ImapMailboxGateway {
    async fn organization(
        &self,
        mailbox: MailboxKey,
        message: &ProviderId,
        folders: &[MailFolder],
    ) -> Result<Option<MailboxOrganization>, EmailApiError> {
        let result = self
            .engine
            .organization(binding(mailbox), self.class, &message_id(message.as_str())?)
            .await;
        let Some(source) = self.record(mailbox, result).await? else {
            return Ok(None);
        };
        imap_organization_snapshot(source, folders).map(Some)
    }
    async fn live_organization(
        &self,
        mailbox: MailboxKey,
        message: &ProviderId,
        folders: &[MailFolder],
    ) -> Result<Option<MailboxOrganization>, EmailApiError> {
        let result = self
            .engine
            .live_organization(binding(mailbox), self.class, &message_id(message.as_str())?)
            .await;
        let Some(source) = self.record(mailbox, result).await? else {
            return Ok(None);
        };
        imap_organization_snapshot(source, folders).map(Some)
    }
    #[tracing::instrument(skip_all, fields(mailbox.link_id = %mailbox.link_id), err)]
    async fn apply(
        &self,
        mailbox: MailboxKey,
        message: &ProviderId,
        action: &MessageAction,
        expected_version: Option<&str>,
    ) -> Result<MessageWriteReceipt, EmailApiError> {
        let request = models::ActionRequest {
            action: action.clone(),
            expected_version: expected_version.map(str::to_owned),
        };
        let result = self
            .engine
            .apply(
                binding(mailbox),
                self.class,
                &message_id(message.as_str())?,
                request,
            )
            .await;
        let receipt = self.record(mailbox, result).await?;
        Ok(MessageWriteReceipt {
            id: ProviderId::new(receipt.id)?,
            version: receipt.version,
        })
    }
}

impl MailboxAttachmentAccess for ImapMailboxGateway {
    async fn download(
        &self,
        provider: models_email::service::link::UserProvider,
        mailbox: MailboxKey,
        message_id: &str,
        attachment_id: &str,
    ) -> Result<Vec<u8>, email::domain::mailbox::MailboxError> {
        if provider != models_email::service::link::UserProvider::Imap {
            return Err(email::domain::mailbox::MailboxError::Stale);
        }
        let id = self::message_id(message_id)?;
        let part = attachment_id
            .parse::<models::PartPath>()
            .map_err(|_| EmailApiError::NotFound)?;
        let result = self
            .engine
            .attachment(binding(mailbox), self.class, &id, &part)
            .await;
        Ok(self.record(mailbox, result).await?)
    }
}

pub(crate) fn error(error: models::Error) -> EmailApiError {
    match error {
        models::Error::CredentialsRejected => EmailApiError::AuthRequired,
        models::Error::CredentialsUnreadable => EmailApiError::CredentialsUnavailable {
            message: "Macro cannot read this mailbox's saved password; reconnect to continue"
                .into(),
        },
        models::Error::CredentialsUnavailable => EmailApiError::CredentialsUnavailable {
            message: "IMAP credentials are temporarily unavailable".into(),
        },
        models::Error::Forbidden => EmailApiError::Forbidden,
        models::Error::NotFound => EmailApiError::NotFound,
        models::Error::Conflict => EmailApiError::Conflict,
        models::Error::CursorOutdated => EmailApiError::OutdatedCursor,
        models::Error::ConnectionUnavailable
        | models::Error::DnsUnavailable
        | models::Error::TcpUnavailable
        | models::Error::TlsUnavailable
        | models::Error::ConnectionTimedOut => EmailApiError::Transient {
            message: "IMAP service is temporarily unavailable".into(),
        },
        models::Error::SendRejected => EmailApiError::SendRejected {
            reason: SendRejectionReason::ProviderRejected,
            refusal: None,
            message: "SMTP server refused submission".into(),
        },
        models::Error::SendUnavailable => EmailApiError::SendRejected {
            reason: SendRejectionReason::ConnectionUnavailable,
            refusal: None,
            message: "SMTP connection unavailable; no message was submitted".into(),
        },
        models::Error::AccountBusy => EmailApiError::RateLimited {
            retry_after: Some(std::time::Duration::from_secs(5)),
            origin: RateLimitOrigin::Local,
        },
        models::Error::MessageTooLarge => EmailApiError::ContentTooLarge,
        // A stopping engine refused the work before any provider IO.
        models::Error::ShuttingDown => EmailApiError::Transient {
            message: "Email service is restarting".into(),
        },
        models::Error::RateLimited {
            retry_after_seconds,
        } => EmailApiError::RateLimited {
            retry_after: Some(std::time::Duration::from_secs(u64::from(
                retry_after_seconds,
            ))),
            origin: RateLimitOrigin::Provider { concurrency: false },
        },
        models::Error::Throttled => EmailApiError::RateLimited {
            retry_after: Some(std::time::Duration::from_secs(60)),
            origin: RateLimitOrigin::Provider { concurrency: false },
        },
        models::Error::Invalid => EmailApiError::Permanent {
            message: "IMAP service rejected the request".into(),
        },
    }
}

/// Tags without the `$` keywords an engine read before recognizing them as the
/// server's. A tag that is also a flag is a keyword; a Gmail label is not one,
/// so Gmail labels pass unchanged.
fn user_tags(tags: Vec<String>, flags: &[String]) -> Vec<String> {
    tags.into_iter()
        .filter(|tag| !(tag.starts_with('$') && flags.contains(tag)))
        .collect()
}

fn imap_organization_snapshot(
    source: models::Message,
    folders: &[MailFolder],
) -> Result<MailboxOrganization, EmailApiError> {
    let folder = ProviderId::new(source.folder_id)?;
    let role = MailFolder::effective_role(folders, Some(&folder));
    Ok(MailboxOrganization {
        state: mailbox_state(&source.flags, role),
        folder_id: Some(folder),
        tags: user_tags(source.tags, &source.flags),
        version: Some(source.version),
        is_sent: source.is_sent,
    })
}

fn mailbox_state(flags: &[String], role: FolderRole) -> MailboxState {
    let has_flag = |value: &str| flags.iter().any(|flag| flag.eq_ignore_ascii_case(value));
    MailboxState {
        is_read: has_flag("\\Seen"),
        is_flagged: has_flag("\\Flagged"),
        is_draft: has_flag("\\Draft"),
        in_inbox: role == FolderRole::Inbox,
        in_trash: role == FolderRole::Trash,
        in_junk: role == FolderRole::Junk,
        attention: Attention::Unknown,
    }
}
