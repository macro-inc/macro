use chrono::Utc;
use email_types::email::service::message::RecentMailFolder;
use email_types::service::{address::ContactInfo, attachment::Attachment, message::Message};
use reqwest::Method;
use serde_json::json;
use uuid::Uuid;

use super::{
    OutlookApiClientRepository,
    transport::{GraphFailure, decode, invalid_response, read_body, read_json},
    wire,
};
use email_api_client_core::models::{
    AccessToken, Attention, DraftContent, EmailApiError, FolderRole, MailFolder, MailFolderCatalog,
    MailboxMessage, MailboxState, MessageAction, MessageWithCalendarParts, MessageWriteReceipt,
    ProviderId, StreamToken, SubmissionOutcome,
};
use email_api_client_core::ports::{
    MailboxActionWriter, MailboxCalendarClient, MailboxContentReader,
};

const MESSAGE_FIELDS: &str = "id,conversationId,parentFolderId,changeKey,internetMessageId,subject,bodyPreview,body,from,toRecipients,ccRecipients,bccRecipients,replyTo,isRead,isDraft,flag,categories,inferenceClassification,receivedDateTime,sentDateTime,createdDateTime,lastModifiedDateTime,internetMessageHeaders,webLink";

/// Enough to read who wrote and what about, without bodies or headers.
pub(super) const RECENT_MESSAGE_FIELDS: &str = "id,conversationId,parentFolderId,subject,bodyPreview,from,toRecipients,ccRecipients,isRead,isDraft,flag,categories,inferenceClassification,receivedDateTime,sentDateTime";

/// Most pages one recent read follows. Graph answers up to `$top` messages
/// a page, so a read takes one page unless Graph answers short.
const MAX_RECENT_PAGES: u32 = 10;
const MESSAGE_FLAGS_PROPERTY: &str = "Integer 0x0E07";

const ARCHIVE_ROLE_PROPERTY: &str =
    "String {81f532e3-7ace-4e0b-bae9-312ce0d50c8c} Name MacroFolderRole";

impl OutlookApiClientRepository {
    async fn archive_destination(&self, token: &AccessToken) -> Result<ProviderId, EmailApiError> {
        match self
            .get::<wire::Folder>(token, self.endpoint(&["me", "mailFolders", "archive"])?)
            .await
        {
            Ok(folder) => return ProviderId::new(folder.id),
            Err(EmailApiError::NotFound) => {}
            Err(error) => return Err(error),
        }
        let mut url = self.endpoint(&["me", "mailFolders"])?;
        url.query_pairs_mut().append_pair("$filter",&format!("singleValueExtendedProperties/any(p:p/id eq '{ARCHIVE_ROLE_PROPERTY}' and p/value eq 'archive')"));
        let mut visited = std::collections::HashSet::new();
        loop {
            if !visited.insert(url.as_str().to_owned()) {
                return Err(invalid_response("archive folder pages repeat"));
            }
            let page: wire::Page<wire::Folder> = self.get(token, url).await?;
            if let Some(folder) = page.value.into_iter().min_by(|a, b| a.id.cmp(&b.id)) {
                return ProviderId::new(folder.id);
            }
            match page.next {
                Some(next) => url = self.continuation(&StreamToken::new(next))?,
                None => break,
            }
        }
        // The marker recovers lost create responses. A stable unique name also
        // prevents simultaneous first archives from creating duplicate folders.
        let suffix = self
            .mailbox
            .map(|m| m.link_id.simple().to_string())
            .unwrap_or_else(|| "macro".into());
        let body = json!({"displayName":format!("Macro Archive ({})",&suffix[..suffix.len().min(8)]),"singleValueExtendedProperties":[{"id":ARCHIVE_ROLE_PROPERTY,"value":"archive"}]});
        let response = self
            .request(
                token,
                Method::POST,
                self.endpoint(&["me", "mailFolders"])?,
                Some(&body),
            )
            .await?;
        let folder: wire::Folder = read_json(response).await?;
        ProviderId::new(folder.id)
    }
}

impl MailboxContentReader for OutlookApiClientRepository {
    async fn organization(
        &self,
        token: &AccessToken,
        link_id: Uuid,
        id: &ProviderId,
        folders: &[MailFolder],
    ) -> Result<Option<email_api_client_core::models::MailboxOrganization>, EmailApiError> {
        let mut url = self.endpoint(&["me", "messages", id.as_str()])?;
        url.query_pairs_mut().append_pair("$select","id,conversationId,parentFolderId,changeKey,isRead,isDraft,flag,categories,inferenceClassification")
            .append_pair("$expand","singleValueExtendedProperties($filter=id eq 'Integer 0x0E07')");
        match self.get::<wire::Message>(token, url).await {
            Ok(message) => Ok(Some(
                normalize(message, Vec::new(), link_id, folders)?.into(),
            )),
            Err(EmailApiError::NotFound) => Ok(None),
            Err(error) => Err(error),
        }
    }
    async fn folders(&self, token: &AccessToken) -> Result<MailFolderCatalog, EmailApiError> {
        // Every mailbox has an Inbox. Graph answers 404 to it only when the
        // account has no mailbox it will serve, and then to every other
        // mailbox call too.
        let inbox = self.endpoint(&["me", "mailFolders", "inbox"])?;
        let inbox: wire::Folder = match self
            .graph_request(token, Method::GET, inbox, None, None)
            .await
        {
            Ok(response) => read_json(response).await?,
            Err(GraphFailure {
                error: EmailApiError::NotFound,
                code,
                ..
            }) => return Ok(MailFolderCatalog::NoMailbox { error_code: code }),
            Err(failure) => return Err(failure.error),
        };
        let mut roles = vec![(inbox.id, FolderRole::Inbox)];
        for (name, role) in [
            ("sentitems", FolderRole::Sent),
            ("drafts", FolderRole::Drafts),
            ("archive", FolderRole::Archive),
            ("deleteditems", FolderRole::Trash),
            ("junkemail", FolderRole::Junk),
        ] {
            let folder: wire::Folder = match self
                .get(token, self.endpoint(&["me", "mailFolders", name])?)
                .await
            {
                Ok(folder) => folder,
                // Archive may not exist before the user's first archive action.
                Err(EmailApiError::NotFound) if role == FolderRole::Archive => continue,
                Err(error) => return Err(error),
            };
            roles.push((folder.id, role));
        }
        let mut result = Vec::new();
        let mut pending = vec![self.endpoint(&["me", "mailFolders"])?];
        let mut visited = std::collections::HashSet::new();
        let mut visited_pages = std::collections::HashSet::new();
        while let Some(mut url) = pending.pop() {
            url.query_pairs_mut()
                .append_pair("$top", "100")
                .append_pair(
                    "$expand",
                    &format!(
                        "singleValueExtendedProperties($filter=id eq '{ARCHIVE_ROLE_PROPERTY}')"
                    ),
                );
            loop {
                if !visited_pages.insert(url.as_str().to_owned()) {
                    return Err(invalid_response("mailFolders pages repeat"));
                }
                let page: wire::Page<wire::Folder> = self.get(token, url).await?;
                for folder in page.value {
                    if !visited.insert(folder.id.clone()) {
                        continue;
                    }
                    if folder.child_folder_count > 0 {
                        pending.push(self.endpoint(&[
                            "me",
                            "mailFolders",
                            &folder.id,
                            "childFolders",
                        ])?);
                    }
                    let role = roles
                        .iter()
                        .find(|(id, _)| id == &folder.id)
                        .map(|(_, role)| *role)
                        .unwrap_or_else(|| {
                            if folder.single_value_extended_properties.iter().any(|p| {
                                p["id"] == ARCHIVE_ROLE_PROPERTY && p["value"] == "archive"
                            }) {
                                FolderRole::Archive
                            } else {
                                FolderRole::Other
                            }
                        });
                    result.push(MailFolder {
                        sync_enabled: true,
                        id: ProviderId::new(folder.id)?,
                        parent_id: folder.parent_folder_id.map(ProviderId::new).transpose()?,
                        name: folder.display_name,
                        role,
                        has_children: folder.child_folder_count > 0,
                        total_items: folder.total_item_count,
                    });
                }
                match page.next {
                    Some(next) => url = self.continuation(&StreamToken::new(next))?,
                    None => break,
                }
            }
        }
        Ok(MailFolderCatalog::Folders(result))
    }

    async fn message(
        &self,
        token: &AccessToken,
        link_id: Uuid,
        id: &ProviderId,
        folders: &[MailFolder],
    ) -> Result<Option<MailboxMessage>, EmailApiError> {
        let mut url = self.endpoint(&["me", "messages", id.as_str()])?;
        url.query_pairs_mut().append_pair("$select", MESSAGE_FIELDS);
        url.query_pairs_mut().append_pair(
            "$expand",
            &format!(
                "singleValueExtendedProperties($filter=id eq 'Integer 0x0E07' or id eq '{}')",
                super::drafts::CORRELATION_PROPERTY
            ),
        );
        let body = match self.request(token, Method::GET, url, None).await {
            Ok(response) => read_body(response).await?,
            Err(EmailApiError::NotFound) => return Ok(None),
            Err(error) => return Err(error),
        };
        let message: wire::Message = decode(body.as_ref())?;
        let draft_content = match message.is_draft {
            Some(true) => {
                super::drafts::content_of(&decode(body.as_ref())?).map(|content| DraftContent {
                    version: message.etag.clone(),
                    ..content
                })
            }
            _ => None,
        };
        let mut attachments = Vec::new();
        let mut url = self.endpoint(&["me", "messages", id.as_str(), "attachments"])?;
        // hasAttachments excludes inline attachments, so always enumerate metadata.
        url.query_pairs_mut().append_pair(
            "$select",
            "id,name,contentType,size,microsoft.graph.fileAttachment/contentId",
        );
        let mut visited_pages = std::collections::HashSet::new();
        loop {
            if !visited_pages.insert(url.as_str().to_owned()) {
                return Err(invalid_response("attachments pages repeat"));
            }
            let page: wire::Page<wire::Attachment> = self.get(token, url).await?;
            attachments.extend(page.value.into_iter().map(|a| {
                Attachment {
                    db_id: Uuid::now_v7(),
                    provider_id: Some(a.id),
                    filename: a.name,
                    mime_type: a.content_type,
                    size_bytes: a.size,
                    content_id: a.content_id,
                    data_url: None,
                    reference_url: (a.resource_type.as_deref()
                        == Some("#microsoft.graph.referenceAttachment"))
                    .then(|| reference_url(message.web_link.as_deref())),
                    sfs_id: None,
                }
            }));
            match page.next {
                Some(next) => url = self.continuation(&StreamToken::new(next))?,
                None => break,
            }
        }
        let has_invitation = message
            .resource_type
            .as_deref()
            .is_some_and(|kind| kind.contains("eventMessage"))
            || attachments.iter().any(|attachment| {
                attachment
                    .mime_type
                    .as_deref()
                    .is_some_and(|mime| mime.eq_ignore_ascii_case("text/calendar"))
            });
        let calendar_parts = if has_invitation {
            match self.get_calendar_parts(token, id.as_str()).await {
                Ok(parts) => Some(parts),
                // Throttling and credentials concern the mailbox, so the read
                // fails and is retried as a whole.
                Err(
                    error @ (EmailApiError::RateLimited { .. }
                    | EmailApiError::AuthRequired
                    | EmailApiError::CredentialsUnavailable { .. }),
                ) => return Err(error),
                // Graph answers 500 on some invitations' `$value` every time;
                // the message itself still reads. The caller decides whether
                // to wait for the parts or import without them.
                Err(_) => None,
            }
        } else {
            Some(Vec::new())
        };
        let mut normalized = normalize(message, attachments, link_id, folders)?;
        normalized.calendar_parts_unavailable = calendar_parts.is_none();
        normalized.draft_content = draft_content;
        normalized.content.calendar_parts = calendar_parts.unwrap_or_default();
        Ok(Some(normalized))
    }

    async fn recent_inbox_messages(
        &self,
        token: &AccessToken,
        link_id: Uuid,
        folder: RecentMailFolder,
        limit: u16,
        since: Option<chrono::DateTime<Utc>>,
        folders: &[MailFolder],
    ) -> Result<Vec<MailboxMessage>, EmailApiError> {
        // Received mail is dated by its arrival, sent mail by when it was
        // sent: the window's start and its order read the same date.
        let (mut url, dated_by) = match folder {
            RecentMailFolder::Inbox => (
                self.endpoint(&["me", "mailFolders", "inbox", "messages"])?,
                "receivedDateTime",
            ),
            RecentMailFolder::Sent => (
                self.endpoint(&["me", "mailFolders", "sentitems", "messages"])?,
                "sentDateTime",
            ),
            RecentMailFolder::All => (self.endpoint(&["me", "messages"])?, "receivedDateTime"),
        };
        let catalog;
        let folders = if folder == RecentMailFolder::All && folders.is_empty() {
            catalog = match self.folders(token).await? {
                MailFolderCatalog::Folders(folders) => folders,
                MailFolderCatalog::NoMailbox { .. } => return Err(EmailApiError::NotFound),
            };
            catalog.as_slice()
        } else {
            folders
        };
        let drafts = folders
            .iter()
            .find(|folder| folder.role == FolderRole::Drafts);
        // A received message in a folder the person made reads, without its
        // folder, as archived; it is left out instead.
        let own_folder = |id: Option<&ProviderId>| {
            id.and_then(|id| folders.iter().find(|folder| &folder.id == id))
                .is_some_and(|folder| folder.role == FolderRole::Other)
        };
        url.query_pairs_mut()
            .append_pair("$select", RECENT_MESSAGE_FIELDS)
            .append_pair("$orderby", &format!("{dated_by} desc"))
            .append_pair("$top", &limit.to_string());
        if folder != RecentMailFolder::Sent {
            // The FromMe flag identifies sent mail even after a folder move.
            url.query_pairs_mut().append_pair(
                "$expand",
                &format!("singleValueExtendedProperties($filter=id eq '{MESSAGE_FLAGS_PROPERTY}')"),
            );
        }
        // Graph orders by a filtered property only when the filter names it
        // first, as this one does.
        if let Some(since) = since {
            url.query_pairs_mut().append_pair(
                "$filter",
                &format!(
                    "{dated_by} ge {}",
                    since.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                ),
            );
        }
        // Graph may answer a page short of `$top`, even empty, with more to
        // come: follow its pages until the limit, a page it has read already
        // (its query in any order), or [`MAX_RECENT_PAGES`]. A message
        // that can't be read is left out and counted, so one bad message keeps
        // the rest, and the limit counts the messages kept. A later page that
        // fails, or a link to it that can't be followed, keeps what the
        // earlier ones read.
        let limit = usize::from(limit);
        let mut messages = Vec::new();
        let mut failed = 0usize;
        let mut followed = std::collections::HashSet::from([page_key(&url)]);
        let mut pages = 0u32;
        loop {
            let page: wire::Page<serde_json::Value> = match self.get(token, url).await {
                Ok(page) => page,
                Err(error) if pages > 0 => {
                    tracing::warn!(%link_id, error = %error, "stopped reading recent Outlook messages at a page that failed");
                    break;
                }
                Err(error) => return Err(error),
            };
            pages += 1;
            // Each message decodes on its own, so one Graph can't describe
            // leaves the rest of its page; rows past the limit are never read.
            for message in page.value {
                if messages.len() >= limit {
                    break;
                }
                let read = serde_json::from_value::<wire::Message>(message)
                    .map_err(|_| invalid_response("a message that does not decode"))
                    .and_then(|message| normalize(message, Vec::new(), link_id, folders));
                match read {
                    Ok(mut message) => {
                        match folder {
                            RecentMailFolder::Inbox => message.state.in_inbox = true,
                            RecentMailFolder::Sent => message.content.message.is_sent = true,
                            RecentMailFolder::All => {
                                let state = &message.state;
                                if state.is_draft
                                    || state.in_junk
                                    || state.in_trash
                                    || drafts.is_some_and(|drafts| {
                                        message.folder_id.as_ref() == Some(&drafts.id)
                                    })
                                    || (!message.content.message.is_sent
                                        && own_folder(message.folder_id.as_ref()))
                                {
                                    continue;
                                }
                            }
                        }
                        messages.push(message);
                    }
                    Err(error) => {
                        failed += 1;
                        tracing::debug!(%link_id, error = %error, "could not read a recent Outlook message");
                    }
                }
            }
            let Some(next) = page.next else { break };
            if messages.len() >= limit || pages >= MAX_RECENT_PAGES {
                break;
            }
            match self.continuation(&StreamToken::new(next)) {
                Ok(next) if followed.insert(page_key(&next)) => url = next,
                Ok(_) => break,
                Err(error) => {
                    tracing::warn!(%link_id, error = %error, "stopped reading recent Outlook messages at a link that can't be followed");
                    break;
                }
            }
        }
        if failed > 0 {
            tracing::warn!(%link_id, failed_message_count = failed, "left out recent Outlook messages that failed to read");
        }
        messages.truncate(limit);
        Ok(messages)
    }

    async fn attachment(
        &self,
        token: &AccessToken,
        message_id: &ProviderId,
        attachment_id: &ProviderId,
    ) -> Result<Vec<u8>, EmailApiError> {
        let url = self.endpoint(&[
            "me",
            "messages",
            message_id.as_str(),
            "attachments",
            attachment_id.as_str(),
            "$value",
        ])?;
        self.request(token, Method::GET, url, None)
            .await?
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|_| EmailApiError::Transient {
                message: "Microsoft Graph attachment download was interrupted".into(),
            })
    }

    async fn mime(
        &self,
        token: &AccessToken,
        message_id: &ProviderId,
    ) -> Result<Vec<u8>, EmailApiError> {
        let url = self.endpoint(&["me", "messages", message_id.as_str(), "$value"])?;
        self.request(token, Method::GET, url, None)
            .await?
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|_| EmailApiError::Transient {
                message: "Microsoft Graph message download was interrupted".into(),
            })
    }
}

fn reference_url(web_link: Option<&str>) -> String {
    web_link
        .and_then(|value| reqwest::Url::parse(value).ok())
        .filter(|url| {
            url.scheme() == "https"
                && url.username().is_empty()
                && url.password().is_none()
                && url.port_or_known_default() == Some(443)
                && matches!(
                    url.host_str(),
                    Some("outlook.office.com" | "outlook.office365.com" | "outlook.live.com")
                )
        })
        .map(String::from)
        .unwrap_or_else(|| "https://outlook.office.com/mail/".into())
}

/// A sender or recipient without an address can't be written to or matched to
/// a contact, so it is left out, as an address header without an address is
/// for Gmail.
fn contact(recipient: wire::Recipient) -> Option<ContactInfo> {
    let wire::Address { address, name } = recipient.email_address?;
    Some(ContactInfo {
        email: address.filter(|address| !address.trim().is_empty())?,
        name,
        photo_url: None,
    })
}

pub(super) fn normalize(
    source: wire::Message,
    attachments: Vec<Attachment>,
    link_id: Uuid,
    folders: &[MailFolder],
) -> Result<MailboxMessage, EmailApiError> {
    ProviderId::new(source.id.clone())?;
    ProviderId::new(source.conversation_id.clone())?;
    let folder_id = source.parent_folder_id.map(ProviderId::new).transpose()?;
    let role = MailFolder::effective_role(folders, folder_id.as_ref());
    let state = MailboxState {
        is_read: source.is_read.unwrap_or(false),
        is_draft: source.is_draft.unwrap_or(false),
        is_flagged: source.flag.flag_status.as_deref() == Some("flagged"),
        in_inbox: role == FolderRole::Inbox,
        in_trash: role == FolderRole::Trash,
        in_junk: role == FolderRole::Junk,
        attention: match source.inference_classification.as_deref() {
            Some("focused") => Attention::Primary,
            Some("other") => Attention::Other,
            _ => Attention::Unknown,
        },
    };
    let (body_text, body_html_sanitized) = match source.body {
        Some(body) if body.content_type.eq_ignore_ascii_case("html") => {
            let sanitized = email_utils::sanitize_email_html(&body.content);
            (
                email_utils::body_parsed::html_to_plaintext(&sanitized),
                Some(sanitized),
            )
        }
        Some(body) => (Some(body.content), None),
        None => (None, None),
    };
    let snippet = email_utils::body_replyless::reply_snippet(
        source.subject.as_deref(),
        body_html_sanitized.as_deref(),
        body_text.as_deref(),
    )
    .or(source.body_preview);
    let headers = serde_json::to_value(source.internet_message_headers)
        .map_err(|_| invalid_response("internetMessageHeaders do not serialize"))?;
    let now = Utc::now();
    let message = Message {
        db_id: Uuid::now_v7(),
        provider_id: Some(source.id),
        thread_db_id: Uuid::now_v7(),
        provider_thread_id: Some(source.conversation_id),
        replying_to_id: None,
        global_id: source.internet_message_id,
        link_id,
        subject: source.subject,
        snippet,
        provider_history_id: None,
        internal_date_ts: source.received_date_time.or(source.sent_date_time),
        sent_at: source.sent_date_time,
        size_estimate: None,
        is_read: state.is_read,
        is_starred: state.is_flagged,
        // PidTagMessageFlags.mfFromMe survives folder moves. Once ingested,
        // sent provenance is retained independently of current folder membership.
        is_sent: role == FolderRole::Sent
            || (!state.is_draft
                && source
                    .single_value_extended_properties
                    .iter()
                    .any(|property| {
                        property.id.eq_ignore_ascii_case(MESSAGE_FLAGS_PROPERTY)
                            && property
                                .value
                                .parse::<u32>()
                                .is_ok_and(|flags| flags & 0x20 != 0)
                    })),
        is_draft: state.is_draft,
        scheduled_send_time: None,
        has_attachments: !attachments.is_empty(),
        from: source.from.and_then(contact),
        to: source
            .to_recipients
            .into_iter()
            .filter_map(contact)
            .collect(),
        cc: source
            .cc_recipients
            .into_iter()
            .filter_map(contact)
            .collect(),
        bcc: source
            .bcc_recipients
            .into_iter()
            .filter_map(contact)
            .collect(),
        labels: Vec::new(),
        body_text,
        body_html_sanitized,
        body_macro: None,
        attachments,
        attachments_draft: Vec::new(),
        attachments_forwarded: Vec::new(),
        headers_json: Some(headers),
        created_at: source.created_date_time.unwrap_or(now),
        updated_at: source.last_modified_date_time.unwrap_or(now),
    };
    Ok(MailboxMessage {
        draft_correlation: source
            .single_value_extended_properties
            .iter()
            .find(|p| p.id == super::drafts::CORRELATION_PROPERTY)
            .and_then(|p| Uuid::parse_str(&p.value).ok()),
        content: MessageWithCalendarParts {
            message,
            calendar_parts: Vec::new(),
        },
        calendar_parts_unavailable: false,
        state,
        folder_id,
        tags: source.categories,
        version: source.etag,
        draft_content: None,
    })
}

impl MailboxActionWriter for OutlookApiClientRepository {
    async fn apply_message_action(
        &self,
        token: &AccessToken,
        message: &ProviderId,
        action: &MessageAction,
        expected_version: Option<&str>,
    ) -> Result<MessageWriteReceipt, EmailApiError> {
        if matches!(action, MessageAction::SetTags(_)) && expected_version.is_none() {
            return Err(EmailApiError::Conflict);
        }
        let (method, url, body) = match action {
            MessageAction::SetRead(value) => (
                Method::PATCH,
                self.endpoint(&["me", "messages", message.as_str()])?,
                json!({"isRead":value}),
            ),
            MessageAction::SetFlagged(value) => (
                Method::PATCH,
                self.endpoint(&["me", "messages", message.as_str()])?,
                json!({"flag":{"flagStatus":if *value {"flagged"} else {"notFlagged"}}}),
            ),
            MessageAction::SetTags(tags) => (
                Method::PATCH,
                self.endpoint(&["me", "messages", message.as_str()])?,
                json!({"categories":tags}),
            ),
            MessageAction::Archive => (
                Method::POST,
                self.endpoint(&["me", "messages", message.as_str(), "move"])?,
                json!({"destinationId":self.archive_destination(token).await?.as_str()}),
            ),
            MessageAction::MoveToFolder(folder) => (
                Method::POST,
                self.endpoint(&["me", "messages", message.as_str(), "move"])?,
                json!({"destinationId":folder.as_str()}),
            ),
        };
        let conditional_patch = method == Method::PATCH && expected_version.is_some();
        let result: serde_json::Value = self
            .conditional_request(token, method, url, Some(&body), expected_version)
            .await?
            .json()
            .await
            .map_err(|_| EmailApiError::Transient {
                message: "Microsoft Graph write response was interrupted".into(),
            })?;
        Ok(MessageWriteReceipt {
            id: ProviderId::new(
                result
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| invalid_response("message action response has no id"))?,
            )?,
            // Move actions do not document conditional-write support. Their
            // response cannot prove an unchanged draft baseline.
            version: conditional_patch
                .then(|| result["@odata.etag"].as_str().map(str::to_owned))
                .flatten(),
        })
    }

    async fn submit_draft(
        &self,
        token: &AccessToken,
        draft: &ProviderId,
    ) -> Result<SubmissionOutcome, EmailApiError> {
        let result = self
            .request(
                token,
                Method::POST,
                self.endpoint(&["me", "messages", draft.as_str(), "send"])?,
                None,
            )
            .await;
        match result {
            Ok(_) => Ok(SubmissionOutcome::Accepted),
            // A 5xx or lost response after a write might follow a committed send.
            Err(EmailApiError::Transient { .. }) => Ok(SubmissionOutcome::Unknown),
            Err(error) => Err(error),
        }
    }
}

/// What makes two links one page of a list: the same path and the same
/// query pairs, in any order and however the pairs are encoded. A path
/// spelled two ways reads as two pages, which [`MAX_RECENT_PAGES`] bounds.
fn page_key(url: &url::Url) -> (String, Vec<(String, String)>) {
    let mut pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    pairs.sort();
    (url.path().to_owned(), pairs)
}
