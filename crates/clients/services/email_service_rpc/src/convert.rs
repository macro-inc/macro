//! The one place proto messages and the API's types meet.
//!
//! API type → proto is infallible (`From`); proto → API type validates
//! (`TryFrom`, or a function for a request whose parts are several
//! arguments) and fails with a [`ConversionError`] naming the field.

use macro_rpc::convert::{
    ConversionError, date_time, enumeration, invalid, narrow, optional_date_time, required,
    timestamp,
};
use uuid::Uuid;

use crate::api::{
    ContactInfo, DraftAheadOutcome, DraftSkipReason, ExistingMailbox, InboxWindow, IndexCursor,
    IndexPage, IndexedMessage, InjectionRisk, MacroUserIdStr, MailCommand, MailMessage,
    MailOutcome, MailboxOwnership, MailboxSetup, MailboxView, MessageDirection, MessageList,
    MessagePage, NewestMail, OverseenMessage, ProvisionFailure, RecentInboxMessage,
    RecentInboxMessagesResponse, RecentMailFolder, RecentRead, SendState, UnreadableMailbox,
    UnreadableMailboxReason,
};
use crate::generated as proto;

#[cfg(test)]
mod test;

pub(crate) fn uuid(value: &str, field: &'static str) -> Result<Uuid, ConversionError> {
    Uuid::parse_str(value).map_err(|error| invalid(field, error))
}

/// A Macro user id, as the HTTP routes read it.
pub(crate) fn macro_user_id(
    value: String,
    field: &'static str,
) -> Result<MacroUserIdStr<'static>, ConversionError> {
    MacroUserIdStr::try_from(value)
        // The id is an email: name the failure, not the value.
        .map_err(|_| invalid(field, "not a macro user id"))
}

fn non_empty(value: String, field: &'static str) -> Result<String, ConversionError> {
    if value.is_empty() {
        return Err(ConversionError::Missing { field });
    }
    Ok(value)
}

// RecentMail.

pub(crate) fn recent_messages_request(
    user: &MacroUserIdStr<'_>,
    read: RecentRead,
) -> proto::ListRecentMessagesRequest {
    use proto::list_recent_messages_request::Read;
    let read = match read {
        RecentRead::Newest {
            limit,
            snippet_chars,
        } => Read::Newest(proto::NewestRead {
            limit: limit.into(),
            snippet_chars: snippet_chars.map(Into::into),
        }),
        RecentRead::Window(window) => Read::Window(proto::WindowRead {
            folder: folder(window.folder).into(),
            days: window.days.into(),
            limit: window.limit.into(),
            texts: window.texts.into(),
            snippet_chars: window.snippet_chars.into(),
        }),
    };
    proto::ListRecentMessagesRequest {
        user_id: user.as_ref().to_owned(),
        read: Some(read),
    }
}

/// The user and the read a request asks for.
pub(crate) fn recent_read(
    request: proto::ListRecentMessagesRequest,
) -> Result<(MacroUserIdStr<'static>, RecentRead), ConversionError> {
    use proto::list_recent_messages_request::Read;
    let user = macro_user_id(request.user_id, "user_id")?;
    let read = match required(request.read, "read")? {
        Read::Newest(newest) => RecentRead::Newest {
            limit: narrow(newest.limit, "limit")?,
            snippet_chars: newest
                .snippet_chars
                .map(|chars| narrow(chars, "snippet_chars"))
                .transpose()?,
        },
        Read::Window(window) => RecentRead::Window(InboxWindow {
            folder: enumeration(window.folder, "folder", |folder| match folder {
                proto::RecentMailFolder::Unspecified => None,
                proto::RecentMailFolder::Inbox => Some(RecentMailFolder::Inbox),
                proto::RecentMailFolder::Sent => Some(RecentMailFolder::Sent),
            })?,
            days: narrow(window.days, "days")?,
            limit: narrow(window.limit, "limit")?,
            texts: narrow(window.texts, "texts")?,
            snippet_chars: narrow(window.snippet_chars, "snippet_chars")?,
        }),
    };
    Ok((user, read))
}

fn folder(folder: RecentMailFolder) -> proto::RecentMailFolder {
    match folder {
        RecentMailFolder::Inbox => proto::RecentMailFolder::Inbox,
        RecentMailFolder::Sent => proto::RecentMailFolder::Sent,
    }
}

impl From<RecentInboxMessagesResponse> for proto::ListRecentMessagesResponse {
    fn from(response: RecentInboxMessagesResponse) -> Self {
        Self {
            messages: response.messages.into_iter().map(Into::into).collect(),
            unreadable_mailboxes: response
                .unreadable_mailboxes
                .into_iter()
                .map(|mailbox| proto::UnreadableMailbox {
                    link_id: mailbox.link_id.to_string(),
                    reason: match mailbox.reason {
                        UnreadableMailboxReason::Unsupported => {
                            proto::UnreadableMailboxReason::Unsupported
                        }
                        UnreadableMailboxReason::ProviderError => {
                            proto::UnreadableMailboxReason::ProviderError
                        }
                    }
                    .into(),
                })
                .collect(),
        }
    }
}

impl From<RecentInboxMessage> for proto::RecentMessage {
    fn from(message: RecentInboxMessage) -> Self {
        Self {
            inbox: message.inbox,
            from: message.from.map(|from| proto::Contact {
                email: from.email,
                name: from.name,
                photo_url: from.photo_url,
            }),
            to: message.to,
            cc: message.cc,
            subject: message.subject,
            snippet: message.snippet,
            received_at: message.received_at.map(timestamp),
            labels: message.labels,
        }
    }
}

impl TryFrom<proto::ListRecentMessagesResponse> for RecentInboxMessagesResponse {
    type Error = ConversionError;

    fn try_from(response: proto::ListRecentMessagesResponse) -> Result<Self, ConversionError> {
        Ok(Self {
            messages: response
                .messages
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
            unreadable_mailboxes: response
                .unreadable_mailboxes
                .into_iter()
                .map(|mailbox| {
                    Ok(UnreadableMailbox {
                        link_id: uuid(&mailbox.link_id, "link_id")?,
                        reason: enumeration(mailbox.reason, "reason", |reason| match reason {
                            proto::UnreadableMailboxReason::Unspecified => None,
                            proto::UnreadableMailboxReason::Unsupported => {
                                Some(UnreadableMailboxReason::Unsupported)
                            }
                            proto::UnreadableMailboxReason::ProviderError => {
                                Some(UnreadableMailboxReason::ProviderError)
                            }
                        })?,
                    })
                })
                .collect::<Result<_, ConversionError>>()?,
        })
    }
}

impl TryFrom<proto::RecentMessage> for RecentInboxMessage {
    type Error = ConversionError;

    fn try_from(message: proto::RecentMessage) -> Result<Self, ConversionError> {
        Ok(Self {
            inbox: message.inbox,
            from: message.from.map(|from| ContactInfo {
                email: from.email,
                name: from.name,
                photo_url: from.photo_url,
            }),
            to: message.to,
            cc: message.cc,
            subject: message.subject,
            snippet: message.snippet,
            received_at: optional_date_time(message.received_at, "received_at")?,
            labels: message.labels,
            // Never sent: the body only fills snippets on the server.
            body: None,
        })
    }
}

// AgentMailboxes.

pub(crate) fn agent_request(agent: &MacroUserIdStr<'_>) -> proto::AgentRequest {
    proto::AgentRequest {
        agent: agent.as_ref().to_owned(),
    }
}

pub(crate) fn agent(
    request: proto::AgentRequest,
) -> Result<MacroUserIdStr<'static>, ConversionError> {
    macro_user_id(request.agent, "agent")
}

pub(crate) fn message_request(
    agent: &MacroUserIdStr<'_>,
    message_id: String,
) -> proto::MessageRequest {
    proto::MessageRequest {
        agent: agent.as_ref().to_owned(),
        message_id,
    }
}

/// The agent and the message a request names.
pub(crate) fn agent_message(
    request: proto::MessageRequest,
) -> Result<(MacroUserIdStr<'static>, String), ConversionError> {
    Ok((
        macro_user_id(request.agent, "agent")?,
        non_empty(request.message_id, "message_id")?,
    ))
}

pub(crate) fn list_messages_request(
    agent: &MacroUserIdStr<'_>,
    page: MessagePage,
) -> proto::ListMessagesRequest {
    proto::ListMessagesRequest {
        agent: agent.as_ref().to_owned(),
        cursor: page.cursor,
        limit: page.limit.map(Into::into),
    }
}

/// The agent and the page a request asks for.
pub(crate) fn agent_page(
    request: proto::ListMessagesRequest,
) -> Result<(MacroUserIdStr<'static>, MessagePage), ConversionError> {
    Ok((
        macro_user_id(request.agent, "agent")?,
        MessagePage {
            cursor: request.cursor,
            limit: request
                .limit
                .map(|limit| narrow(limit, "limit"))
                .transpose()?,
        },
    ))
}

pub(crate) fn list_indexed_request(
    agent: &MacroUserIdStr<'_>,
    after: Option<IndexCursor>,
) -> proto::ListIndexedRequest {
    proto::ListIndexedRequest {
        agent: agent.as_ref().to_owned(),
        after: after.map(Into::into),
    }
}

/// The agent and where the page starts.
pub(crate) fn agent_after(
    request: proto::ListIndexedRequest,
) -> Result<(MacroUserIdStr<'static>, Option<IndexCursor>), ConversionError> {
    Ok((
        macro_user_id(request.agent, "agent")?,
        request.after.map(TryInto::try_into).transpose()?,
    ))
}

impl From<ExistingMailbox> for proto::GetMailboxResponse {
    fn from(mailbox: ExistingMailbox) -> Self {
        Self {
            address: mailbox.address,
            notice: mailbox.notice,
            setup: Some(mailbox.setup.into()),
        }
    }
}

impl TryFrom<proto::GetMailboxResponse> for ExistingMailbox {
    type Error = ConversionError;

    fn try_from(mailbox: proto::GetMailboxResponse) -> Result<Self, ConversionError> {
        Ok(Self {
            address: mailbox.address,
            notice: mailbox.notice,
            setup: required(mailbox.setup, "setup")?.try_into()?,
        })
    }
}

impl From<MailboxSetup> for proto::MailboxSetup {
    fn from(setup: MailboxSetup) -> Self {
        use proto::mailbox_setup::State;
        let state = match setup {
            MailboxSetup::Ready { address } => State::Ready(proto::MailboxReady { address }),
            MailboxSetup::Pending => State::Pending(proto::MailboxPending {}),
            MailboxSetup::Failed {
                reason,
                attempts,
                retry_at,
            } => State::Failed(proto::MailboxFailed {
                reason: provision_failure(reason).into(),
                attempts,
                retry_at: Some(timestamp(retry_at)),
            }),
        };
        Self { state: Some(state) }
    }
}

impl TryFrom<proto::MailboxSetup> for MailboxSetup {
    type Error = ConversionError;

    fn try_from(setup: proto::MailboxSetup) -> Result<Self, ConversionError> {
        use proto::mailbox_setup::State;
        Ok(match required(setup.state, "state")? {
            State::Ready(ready) => Self::Ready {
                address: non_empty(ready.address, "address")?,
            },
            State::Pending(proto::MailboxPending {}) => Self::Pending,
            State::Failed(failed) => Self::Failed {
                reason: enumeration(failed.reason, "reason", |reason| match reason {
                    proto::ProvisionFailure::Unspecified => None,
                    proto::ProvisionFailure::MailboxLimit => Some(ProvisionFailure::MailboxLimit),
                    proto::ProvisionFailure::ProviderUnavailable => {
                        Some(ProvisionFailure::ProviderUnavailable)
                    }
                    proto::ProvisionFailure::Rejected => Some(ProvisionFailure::Rejected),
                    proto::ProvisionFailure::KeyRefused => Some(ProvisionFailure::KeyRefused),
                    proto::ProvisionFailure::TeammatesOff => Some(ProvisionFailure::TeammatesOff),
                    proto::ProvisionFailure::Internal => Some(ProvisionFailure::Internal),
                })?,
                attempts: failed.attempts,
                retry_at: date_time(failed.retry_at, "retry_at")?,
            },
        })
    }
}

fn provision_failure(failure: ProvisionFailure) -> proto::ProvisionFailure {
    match failure {
        ProvisionFailure::MailboxLimit => proto::ProvisionFailure::MailboxLimit,
        ProvisionFailure::ProviderUnavailable => proto::ProvisionFailure::ProviderUnavailable,
        ProvisionFailure::Rejected => proto::ProvisionFailure::Rejected,
        ProvisionFailure::KeyRefused => proto::ProvisionFailure::KeyRefused,
        ProvisionFailure::TeammatesOff => proto::ProvisionFailure::TeammatesOff,
        ProvisionFailure::Internal => proto::ProvisionFailure::Internal,
    }
}

fn direction(direction: MessageDirection) -> proto::MessageDirection {
    match direction {
        MessageDirection::Inbound => proto::MessageDirection::Inbound,
        MessageDirection::Outbound => proto::MessageDirection::Outbound,
    }
}

fn read_direction(value: i32) -> Result<MessageDirection, ConversionError> {
    enumeration(value, "direction", |direction| match direction {
        proto::MessageDirection::Unspecified => None,
        proto::MessageDirection::Inbound => Some(MessageDirection::Inbound),
        proto::MessageDirection::Outbound => Some(MessageDirection::Outbound),
    })
}

fn injection_risk(risk: InjectionRisk) -> proto::InjectionRisk {
    match risk {
        InjectionRisk::None => proto::InjectionRisk::None,
        InjectionRisk::Low => proto::InjectionRisk::Low,
        InjectionRisk::Medium => proto::InjectionRisk::Medium,
        InjectionRisk::High => proto::InjectionRisk::High,
    }
}

fn read_injection_risk(value: i32) -> Result<InjectionRisk, ConversionError> {
    enumeration(value, "injection_risk", |risk| match risk {
        proto::InjectionRisk::Unspecified => None,
        proto::InjectionRisk::None => Some(InjectionRisk::None),
        proto::InjectionRisk::Low => Some(InjectionRisk::Low),
        proto::InjectionRisk::Medium => Some(InjectionRisk::Medium),
        proto::InjectionRisk::High => Some(InjectionRisk::High),
    })
}

fn send_state(state: SendState) -> proto::SendState {
    match state {
        SendState::Queued => proto::SendState::Queued,
        SendState::Sending => proto::SendState::Sending,
        SendState::Sent => proto::SendState::Sent,
        SendState::Failed => proto::SendState::Failed,
    }
}

fn read_send_state(value: i32) -> Result<SendState, ConversionError> {
    enumeration(value, "send_state", |state| match state {
        proto::SendState::Unspecified => None,
        proto::SendState::Queued => Some(SendState::Queued),
        proto::SendState::Sending => Some(SendState::Sending),
        proto::SendState::Sent => Some(SendState::Sent),
        proto::SendState::Failed => Some(SendState::Failed),
    })
}

impl From<MailMessage> for proto::MailMessage {
    fn from(message: MailMessage) -> Self {
        Self {
            id: message.id,
            thread_id: message.thread_id,
            direction: direction(message.direction).into(),
            from: message.from,
            to: message.to,
            cc: message.cc,
            subject: message.subject,
            text_body: message.text_body,
            created_at: message.created_at.map(timestamp),
            injection_risk: injection_risk(message.injection_risk).into(),
        }
    }
}

impl TryFrom<proto::MailMessage> for MailMessage {
    type Error = ConversionError;

    fn try_from(message: proto::MailMessage) -> Result<Self, ConversionError> {
        Ok(Self {
            id: non_empty(message.id, "id")?,
            thread_id: message.thread_id,
            direction: read_direction(message.direction)?,
            from: message.from,
            to: message.to,
            cc: message.cc,
            subject: message.subject,
            text_body: message.text_body,
            created_at: optional_date_time(message.created_at, "created_at")?,
            injection_risk: read_injection_risk(message.injection_risk)?,
        })
    }
}

impl From<MessageList> for proto::ListMessagesResponse {
    fn from(list: MessageList) -> Self {
        Self {
            messages: list.messages.into_iter().map(Into::into).collect(),
            next_cursor: list.next_cursor,
        }
    }
}

impl TryFrom<proto::ListMessagesResponse> for MessageList {
    type Error = ConversionError;

    fn try_from(list: proto::ListMessagesResponse) -> Result<Self, ConversionError> {
        Ok(Self {
            messages: list
                .messages
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
            next_cursor: list.next_cursor,
        })
    }
}

impl From<OverseenMessage> for proto::GetMessageResponse {
    fn from(message: OverseenMessage) -> Self {
        Self {
            message: Some(message.message.into()),
            html_body: message.html_body,
            replyless_html_body: message.replyless_html_body,
        }
    }
}

impl TryFrom<proto::GetMessageResponse> for OverseenMessage {
    type Error = ConversionError;

    fn try_from(message: proto::GetMessageResponse) -> Result<Self, ConversionError> {
        Ok(Self {
            message: required(message.message, "message")?.try_into()?,
            html_body: message.html_body,
            replyless_html_body: message.replyless_html_body,
        })
    }
}

impl From<IndexCursor> for proto::IndexCursor {
    fn from(cursor: IndexCursor) -> Self {
        Self {
            at: Some(timestamp(cursor.at)),
            message_id: cursor.message_id,
        }
    }
}

impl TryFrom<proto::IndexCursor> for IndexCursor {
    type Error = ConversionError;

    fn try_from(cursor: proto::IndexCursor) -> Result<Self, ConversionError> {
        Ok(Self {
            at: date_time(cursor.at, "at")?,
            message_id: non_empty(cursor.message_id, "message_id")?,
        })
    }
}

impl From<IndexedMessage> for proto::IndexedMessage {
    fn from(message: IndexedMessage) -> Self {
        Self {
            message_id: message.message_id,
            thread_id: message.thread_id,
            direction: direction(message.direction).into(),
            from: message.from,
            to: message.to,
            cc: message.cc,
            subject: message.subject,
            preview: message.preview,
            text_body: message.text_body,
            at: Some(timestamp(message.at)),
            injection_risk: injection_risk(message.injection_risk).into(),
            send_state: message.send_state.map(|state| send_state(state).into()),
            send_at: message.send_at.map(timestamp),
        }
    }
}

impl TryFrom<proto::IndexedMessage> for IndexedMessage {
    type Error = ConversionError;

    fn try_from(message: proto::IndexedMessage) -> Result<Self, ConversionError> {
        Ok(Self {
            message_id: non_empty(message.message_id, "message_id")?,
            thread_id: message.thread_id,
            direction: read_direction(message.direction)?,
            from: message.from,
            to: message.to,
            cc: message.cc,
            subject: message.subject,
            preview: message.preview,
            text_body: message.text_body,
            at: date_time(message.at, "at")?,
            injection_risk: read_injection_risk(message.injection_risk)?,
            send_state: message.send_state.map(read_send_state).transpose()?,
            send_at: optional_date_time(message.send_at, "send_at")?,
        })
    }
}

impl From<IndexPage> for proto::ListIndexedResponse {
    fn from(page: IndexPage) -> Self {
        Self {
            messages: page.messages.into_iter().map(Into::into).collect(),
            next: page.next.map(Into::into),
        }
    }
}

impl TryFrom<proto::ListIndexedResponse> for IndexPage {
    type Error = ConversionError;

    fn try_from(page: proto::ListIndexedResponse) -> Result<Self, ConversionError> {
        Ok(Self {
            messages: page
                .messages
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<_, _>>()?,
            next: page.next.map(TryInto::try_into).transpose()?,
        })
    }
}

// MailAdmin.

impl From<MailCommand> for proto::RunMailCommandRequest {
    fn from(command: MailCommand) -> Self {
        use proto::run_mail_command_request::Command;
        let command = match command {
            MailCommand::List => Command::List(proto::ListMailboxes {}),
            MailCommand::Release { agent, confirm } => Command::Release(proto::ReleaseMailbox {
                agent: agent.as_ref().to_owned(),
                confirm: confirm.as_ref().to_owned(),
            }),
            MailCommand::DeleteOrphan { mailbox, confirm } => {
                Command::DeleteOrphan(proto::DeleteOrphanMailbox { mailbox, confirm })
            }
        };
        Self {
            command: Some(command),
        }
    }
}

impl TryFrom<proto::RunMailCommandRequest> for MailCommand {
    type Error = ConversionError;

    fn try_from(request: proto::RunMailCommandRequest) -> Result<Self, ConversionError> {
        use proto::run_mail_command_request::Command;
        Ok(match required(request.command, "command")? {
            Command::List(proto::ListMailboxes {}) => Self::List,
            Command::Release(release) => Self::Release {
                agent: macro_user_id(release.agent, "agent")?,
                confirm: macro_user_id(release.confirm, "confirm")?,
            },
            Command::DeleteOrphan(delete) => Self::DeleteOrphan {
                mailbox: non_empty(delete.mailbox, "mailbox")?,
                confirm: non_empty(delete.confirm, "confirm")?,
            },
        })
    }
}

impl From<MailOutcome> for proto::RunMailCommandResponse {
    fn from(outcome: MailOutcome) -> Self {
        use proto::run_mail_command_response::Outcome;
        let outcome = match outcome {
            MailOutcome::Mailboxes {
                environment,
                mailboxes,
            } => Outcome::Mailboxes(proto::Mailboxes {
                environment,
                mailboxes: mailboxes.into_iter().map(Into::into).collect(),
            }),
            MailOutcome::NothingToRelease => Outcome::NothingToRelease(proto::NothingToRelease {}),
            MailOutcome::Released { mailbox } => Outcome::Released(proto::Released { mailbox }),
            MailOutcome::Deleted { mailbox } => Outcome::Deleted(proto::Deleted { mailbox }),
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl TryFrom<proto::RunMailCommandResponse> for MailOutcome {
    type Error = ConversionError;

    fn try_from(response: proto::RunMailCommandResponse) -> Result<Self, ConversionError> {
        use proto::run_mail_command_response::Outcome;
        Ok(match required(response.outcome, "outcome")? {
            Outcome::Mailboxes(listed) => Self::Mailboxes {
                environment: listed.environment,
                mailboxes: listed
                    .mailboxes
                    .into_iter()
                    .map(TryInto::try_into)
                    .collect::<Result<_, _>>()?,
            },
            Outcome::NothingToRelease(proto::NothingToRelease {}) => Self::NothingToRelease,
            Outcome::Released(released) => Self::Released {
                mailbox: non_empty(released.mailbox, "mailbox")?,
            },
            Outcome::Deleted(deleted) => Self::Deleted {
                mailbox: non_empty(deleted.mailbox, "mailbox")?,
            },
        })
    }
}

impl From<MailboxView> for proto::MailboxView {
    fn from(view: MailboxView) -> Self {
        use proto::mailbox_ownership::Kind as Ownership;
        use proto::newest_mail::Kind as Newest;
        let ownership = match view.ownership {
            MailboxOwnership::ThisEnvironment { agent } => {
                Ownership::ThisEnvironment(proto::ThisEnvironment {
                    agent: agent.as_ref().to_owned(),
                })
            }
            MailboxOwnership::OtherEnvironment { environment } => {
                Ownership::OtherEnvironment(proto::OtherEnvironment { environment })
            }
            MailboxOwnership::Orphan => Ownership::Orphan(proto::OrphanMailbox {}),
            MailboxOwnership::Recording => Ownership::Recording(proto::RecordingMailbox {}),
            MailboxOwnership::Untagged => Ownership::Untagged(proto::UntaggedMailbox {}),
        };
        let newest = match view.newest_mail {
            NewestMail::None => Newest::None(proto::NoMail {}),
            NewestMail::At(at) => Newest::At(timestamp(at)),
            NewestMail::Unknown => Newest::Unknown(proto::NewestMailUnknown {}),
        };
        Self {
            id: view.id,
            ownership: Some(proto::MailboxOwnership {
                kind: Some(ownership),
            }),
            created_at: view.created_at.map(timestamp),
            message_count: view.message_count,
            newest_mail: Some(proto::NewestMail { kind: Some(newest) }),
        }
    }
}

impl TryFrom<proto::MailboxView> for MailboxView {
    type Error = ConversionError;

    fn try_from(view: proto::MailboxView) -> Result<Self, ConversionError> {
        use proto::mailbox_ownership::Kind as Ownership;
        use proto::newest_mail::Kind as Newest;
        let ownership = match required(required(view.ownership, "ownership")?.kind, "ownership")? {
            Ownership::ThisEnvironment(this) => MailboxOwnership::ThisEnvironment {
                agent: macro_user_id(this.agent, "agent")?,
            },
            Ownership::OtherEnvironment(other) => MailboxOwnership::OtherEnvironment {
                environment: other.environment,
            },
            Ownership::Orphan(proto::OrphanMailbox {}) => MailboxOwnership::Orphan,
            Ownership::Recording(proto::RecordingMailbox {}) => MailboxOwnership::Recording,
            Ownership::Untagged(proto::UntaggedMailbox {}) => MailboxOwnership::Untagged,
        };
        let newest_mail = match required(
            required(view.newest_mail, "newest_mail")?.kind,
            "newest_mail",
        )? {
            Newest::None(proto::NoMail {}) => NewestMail::None,
            Newest::At(at) => NewestMail::At(date_time(Some(at), "newest_mail")?),
            Newest::Unknown(proto::NewestMailUnknown {}) => NewestMail::Unknown,
        };
        Ok(Self {
            id: non_empty(view.id, "id")?,
            ownership,
            created_at: optional_date_time(view.created_at, "created_at")?,
            message_count: view.message_count,
            newest_mail,
        })
    }
}

// DraftReplies.

pub(crate) fn draft_ahead_request(
    owner: &MacroUserIdStr<'_>,
    thread_id: Uuid,
) -> proto::DraftAheadRequest {
    proto::DraftAheadRequest {
        owner: owner.as_ref().to_owned(),
        thread_id: thread_id.to_string(),
    }
}

/// The owner and the thread a request names.
pub(crate) fn owner_thread(
    request: proto::DraftAheadRequest,
) -> Result<(MacroUserIdStr<'static>, Uuid), ConversionError> {
    Ok((
        macro_user_id(request.owner, "owner")?,
        uuid(&request.thread_id, "thread_id")?,
    ))
}

impl From<DraftAheadOutcome> for proto::DraftAheadResponse {
    fn from(outcome: DraftAheadOutcome) -> Self {
        use proto::draft_ahead_response::Outcome;
        let outcome = match outcome {
            DraftAheadOutcome::Created { draft_id } => Outcome::Created(proto::DraftCreated {
                draft_id: draft_id.to_string(),
            }),
            DraftAheadOutcome::Existing { draft_id } => Outcome::Existing(proto::DraftExisting {
                draft_id: draft_id.map(|draft_id| draft_id.to_string()),
            }),
            DraftAheadOutcome::Skipped(reason) => Outcome::Skipped(proto::DraftSkipped {
                reason: match reason {
                    DraftSkipReason::AheadOff => proto::DraftSkipReason::AheadOff,
                    DraftSkipReason::DailyCap => proto::DraftSkipReason::DailyCap,
                    DraftSkipReason::ThreadHasDraft => proto::DraftSkipReason::ThreadHasDraft,
                }
                .into(),
            }),
        };
        Self {
            outcome: Some(outcome),
        }
    }
}

impl TryFrom<proto::DraftAheadResponse> for DraftAheadOutcome {
    type Error = ConversionError;

    fn try_from(response: proto::DraftAheadResponse) -> Result<Self, ConversionError> {
        use proto::draft_ahead_response::Outcome;
        Ok(match required(response.outcome, "outcome")? {
            Outcome::Created(created) => Self::Created {
                draft_id: uuid(&created.draft_id, "draft_id")?,
            },
            Outcome::Existing(existing) => Self::Existing {
                draft_id: existing
                    .draft_id
                    .map(|draft_id| uuid(&draft_id, "draft_id"))
                    .transpose()?,
            },
            Outcome::Skipped(skipped) => Self::Skipped(enumeration(
                skipped.reason,
                "reason",
                |reason| match reason {
                    proto::DraftSkipReason::Unspecified => None,
                    proto::DraftSkipReason::AheadOff => Some(DraftSkipReason::AheadOff),
                    proto::DraftSkipReason::DailyCap => Some(DraftSkipReason::DailyCap),
                    proto::DraftSkipReason::ThreadHasDraft => Some(DraftSkipReason::ThreadHasDraft),
                },
            )?),
        })
    }
}
