use document_sub_type::DocumentSubType;
use macro_rpc::convert::{
    ConversionError, date_time, enumeration, invalid, optional_date_time, required, timestamp,
};
use search_types::agent_session::{
    AgentSessionAuthor, AgentSessionSearchResponseItem, AgentSessionSearchResult,
    SearchGotoAgentSession,
};
use search_types::calendar_event::{
    CalendarEventMetadata, CalendarEventOrganizer, CalendarEventSearchOccurrence,
    CalendarEventSearchResponseItem, CalendarEventSearchResponseItemWithMetadata,
    CalendarEventSearchResult, CalendarEventSearchRole, CalendarEventSearchScope,
    CalendarEventSearchTime,
};
use search_types::call_record::{
    CallRecordMetadata, CallRecordSearchResponseItem, CallRecordSearchResponseItemWithMetadata,
    CallRecordSearchResult,
};
use search_types::channel::{
    ChannelMessageSearchResponseItem, ChannelMetadata, ChannelNameSearchRequest,
    ChannelNameSearchResponse, ChannelNameSearchResponseItem,
};
use search_types::chat::{
    ChatMessageSearchResult, ChatMetadata, ChatSearchResponseItem,
    ChatSearchResponseItemWithMetadata,
};
use search_types::crm_company::{CrmCompanySearchDomain, CrmCompanySearchResponseItem};
use search_types::document::{
    DocumentMetadata, DocumentSearchResponseItem, DocumentSearchResponseItemWithMetadata,
    DocumentSearchResult,
};
use search_types::email::{
    EmailSearchParticipant, EmailSearchResponseItem, EmailSearchResponseItemWithMetadata,
    EmailSearchResult,
};
use search_types::project::{
    ProjectMetadata, ProjectSearchResponseItem, ProjectSearchResponseItemWithMetadata,
    ProjectSearchResult,
};
use search_types::unified::{
    UnifiedSearchRequest, UnifiedSearchResponse, UnifiedSearchResponseItem,
};
use search_types::{MatchType, SearchHighlight, SearchOn, TermMatching};

use crate::convert::filters::{call_status_to_proto, required_call_status_from_proto};
use crate::convert::properties::{properties_from_proto, properties_to_proto};
use crate::convert::{macro_user, naive_date, optional_uuid, uuid};
use crate::generated as proto;
use crate::{ChannelNameSearchQuery, UnifiedSearchQuery};

fn match_type_to_proto(value: MatchType) -> i32 {
    match value {
        MatchType::Exact => proto::MatchType::Exact,
        MatchType::Partial => proto::MatchType::Partial,
        MatchType::Regexp => proto::MatchType::Regexp,
        MatchType::Query => proto::MatchType::Query,
    }
    .into()
}

fn match_type_from_proto(value: i32) -> Result<MatchType, ConversionError> {
    enumeration(value, "match_type", |kind| match kind {
        proto::MatchType::Unspecified => None,
        proto::MatchType::Exact => Some(MatchType::Exact),
        proto::MatchType::Partial => Some(MatchType::Partial),
        proto::MatchType::Regexp => Some(MatchType::Regexp),
        proto::MatchType::Query => Some(MatchType::Query),
    })
}

fn search_on_to_proto(value: SearchOn) -> i32 {
    match value {
        SearchOn::Name => proto::SearchOn::Name,
        SearchOn::Content => proto::SearchOn::Content,
        SearchOn::NameContent => proto::SearchOn::NameContent,
    }
    .into()
}

fn search_on_from_proto(value: i32) -> Result<SearchOn, ConversionError> {
    enumeration(value, "search_on", |kind| match kind {
        proto::SearchOn::Unspecified => None,
        proto::SearchOn::Name => Some(SearchOn::Name),
        proto::SearchOn::Content => Some(SearchOn::Content),
        proto::SearchOn::NameContent => Some(SearchOn::NameContent),
    })
}

fn calendar_event_scope_to_proto(value: CalendarEventSearchScope) -> i32 {
    match value {
        CalendarEventSearchScope::Own => proto::CalendarEventSearchScope::Own,
        CalendarEventSearchScope::SharedWithYou => proto::CalendarEventSearchScope::SharedWithYou,
    }
    .into()
}

fn calendar_event_scope_from_proto(
    value: i32,
) -> Result<CalendarEventSearchScope, ConversionError> {
    enumeration(value, "calendar_event_scope", |scope| match scope {
        proto::CalendarEventSearchScope::Unspecified => None,
        proto::CalendarEventSearchScope::Own => Some(CalendarEventSearchScope::Own),
        proto::CalendarEventSearchScope::SharedWithYou => {
            Some(CalendarEventSearchScope::SharedWithYou)
        }
    })
}

fn term_matching_to_proto(value: TermMatching) -> i32 {
    match value {
        TermMatching::All => proto::TermMatching::All,
        TermMatching::Dynamic => proto::TermMatching::Dynamic,
    }
    .into()
}

fn term_matching_from_proto(value: i32) -> Result<TermMatching, ConversionError> {
    enumeration(value, "term_matching", |kind| match kind {
        proto::TermMatching::Unspecified => None,
        proto::TermMatching::All => Some(TermMatching::All),
        proto::TermMatching::Dynamic => Some(TermMatching::Dynamic),
    })
}

impl From<UnifiedSearchQuery> for proto::SearchUnifiedRequest {
    fn from(query: UnifiedSearchQuery) -> Self {
        Self {
            acting_user: Some((&query.acting_user).into()),
            query: query.request.query,
            match_type: match_type_to_proto(query.request.match_type),
            filters: Some(query.request.filters.into()),
            search_on: search_on_to_proto(query.request.search_on),
            include_crm: query.request.include_crm,
            calendar_event_scope: calendar_event_scope_to_proto(query.request.calendar_event_scope),
            term_matching: term_matching_to_proto(query.request.term_matching),
            collapse: query.request.collapse,
            time_zone: query.request.time_zone,
            cursor: query.cursor,
            page_size: query.page_size,
        }
    }
}

impl TryFrom<proto::SearchUnifiedRequest> for UnifiedSearchQuery {
    type Error = ConversionError;

    fn try_from(request: proto::SearchUnifiedRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            acting_user: macro_user(request.acting_user, "acting_user")?,
            request: UnifiedSearchRequest {
                query: request.query,
                match_type: match_type_from_proto(request.match_type)?,
                filters: request
                    .filters
                    .map(TryInto::try_into)
                    .transpose()?
                    .unwrap_or_default(),
                search_on: search_on_from_proto(request.search_on)?,
                include_crm: request.include_crm,
                calendar_event_scope: calendar_event_scope_from_proto(
                    request.calendar_event_scope,
                )?,
                term_matching: term_matching_from_proto(request.term_matching)?,
                collapse: request.collapse,
                time_zone: request.time_zone,
            },
            cursor: request.cursor,
            page_size: request.page_size,
        })
    }
}

impl From<ChannelNameSearchQuery> for proto::SearchChannelNamesRequest {
    fn from(query: ChannelNameSearchQuery) -> Self {
        Self {
            acting_user: Some((&query.acting_user).into()),
            query: query.request.query,
            match_type: match_type_to_proto(query.request.match_type),
            cursor: query.cursor,
            page_size: query.page_size,
        }
    }
}

impl TryFrom<proto::SearchChannelNamesRequest> for ChannelNameSearchQuery {
    type Error = ConversionError;

    fn try_from(request: proto::SearchChannelNamesRequest) -> Result<Self, Self::Error> {
        Ok(Self {
            acting_user: macro_user(request.acting_user, "acting_user")?,
            request: ChannelNameSearchRequest {
                query: request.query,
                match_type: match_type_from_proto(request.match_type)?,
            },
            cursor: request.cursor,
            page_size: request.page_size,
        })
    }
}

impl From<SearchHighlight> for proto::SearchHighlight {
    fn from(value: SearchHighlight) -> Self {
        Self {
            name: value.name,
            content: value.content,
            user_id: value.user_id,
            sender: value.sender,
            recipients: value.recipients,
            cc: value.cc,
            bcc: value.bcc,
        }
    }
}

impl From<proto::SearchHighlight> for SearchHighlight {
    fn from(value: proto::SearchHighlight) -> Self {
        Self {
            name: value.name,
            content: value.content,
            user_id: value.user_id,
            sender: value.sender,
            recipients: value.recipients,
            cc: value.cc,
            bcc: value.bcc,
        }
    }
}

fn highlight_from_proto(value: Option<proto::SearchHighlight>) -> SearchHighlight {
    value.map(Into::into).unwrap_or_default()
}

fn document_sub_type_to_proto(value: DocumentSubType) -> i32 {
    match value {
        DocumentSubType::Task => proto::DocumentSubType::Task,
        DocumentSubType::Snippet => proto::DocumentSubType::Snippet,
        DocumentSubType::Skill => proto::DocumentSubType::Skill,
        DocumentSubType::InitiativeDescription => proto::DocumentSubType::InitiativeDescription,
    }
    .into()
}

fn optional_document_sub_type_from_proto(
    value: i32,
) -> Result<Option<DocumentSubType>, ConversionError> {
    match proto::DocumentSubType::try_from(value) {
        Ok(proto::DocumentSubType::Unspecified) => Ok(None),
        Ok(proto::DocumentSubType::Task) => Ok(Some(DocumentSubType::Task)),
        Ok(proto::DocumentSubType::Snippet) => Ok(Some(DocumentSubType::Snippet)),
        Ok(proto::DocumentSubType::Skill) => Ok(Some(DocumentSubType::Skill)),
        Ok(proto::DocumentSubType::InitiativeDescription) => {
            Ok(Some(DocumentSubType::InitiativeDescription))
        }
        Err(_) => Err(invalid("sub_type", format!("unknown value {value}"))),
    }
}

// 1. Document
impl From<DocumentSearchResult> for proto::DocumentSearchResult {
    fn from(value: DocumentSearchResult) -> Self {
        Self {
            node_id: value.node_id,
            highlight: Some(value.highlight.into()),
            raw_content: value.raw_content,
            score: value.score,
        }
    }
}

impl From<proto::DocumentSearchResult> for DocumentSearchResult {
    fn from(value: proto::DocumentSearchResult) -> Self {
        Self {
            node_id: value.node_id,
            highlight: highlight_from_proto(value.highlight),
            raw_content: value.raw_content,
            score: value.score,
        }
    }
}

impl From<DocumentMetadata> for proto::DocumentMetadata {
    fn from(value: DocumentMetadata) -> Self {
        Self {
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            viewed_at: value.viewed_at.map(timestamp),
            project_id: value.project_id,
            deleted_at: value.deleted_at.map(timestamp),
        }
    }
}

impl TryFrom<proto::DocumentMetadata> for DocumentMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::DocumentMetadata) -> Result<Self, Self::Error> {
        Ok(Self {
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            viewed_at: optional_date_time(value.viewed_at, "viewed_at")?,
            project_id: value.project_id,
            deleted_at: optional_date_time(value.deleted_at, "deleted_at")?,
        })
    }
}

impl From<DocumentSearchResponseItemWithMetadata> for proto::DocumentSearchItem {
    fn from(value: DocumentSearchResponseItemWithMetadata) -> Self {
        Self {
            metadata: value.metadata.map(Into::into),
            properties: properties_to_proto(value.properties),
            id: value.extra.id.to_string(),
            name: value.extra.name,
            owner_id: value.extra.owner_id,
            document_id: value.extra.document_id.to_string(),
            document_name: value.extra.document_name,
            file_type: value.extra.file_type,
            sub_type: value
                .extra
                .sub_type
                .map(document_sub_type_to_proto)
                .unwrap_or(proto::DocumentSubType::Unspecified.into()),
            document_search_results: value
                .extra
                .document_search_results
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

impl TryFrom<proto::DocumentSearchItem> for DocumentSearchResponseItemWithMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::DocumentSearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            metadata: value.metadata.map(TryInto::try_into).transpose()?,
            properties: properties_from_proto(value.properties)?,
            extra: DocumentSearchResponseItem {
                id: uuid(&value.id, "id")?,
                name: value.name,
                owner_id: value.owner_id,
                document_id: uuid(&value.document_id, "document_id")?,
                document_name: value.document_name,
                file_type: value.file_type,
                sub_type: optional_document_sub_type_from_proto(value.sub_type)?,
                document_search_results: value
                    .document_search_results
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            },
        })
    }
}

// 2. Chat
impl From<ChatMessageSearchResult> for proto::ChatMessageSearchResult {
    fn from(value: ChatMessageSearchResult) -> Self {
        Self {
            chat_message_id: value.chat_message_id.map(|id| id.to_string()),
            role: value.role,
            highlight: Some(value.highlight.into()),
            score: value.score,
        }
    }
}

impl TryFrom<proto::ChatMessageSearchResult> for ChatMessageSearchResult {
    type Error = ConversionError;

    fn try_from(value: proto::ChatMessageSearchResult) -> Result<Self, Self::Error> {
        Ok(Self {
            chat_message_id: optional_uuid(value.chat_message_id, "chat_message_id")?,
            role: value.role,
            highlight: highlight_from_proto(value.highlight),
            score: value.score,
        })
    }
}

impl From<ChatMetadata> for proto::ChatMetadata {
    fn from(value: ChatMetadata) -> Self {
        Self {
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            viewed_at: value.viewed_at.map(timestamp),
            project_id: value.project_id,
            deleted_at: value.deleted_at.map(timestamp),
        }
    }
}

impl TryFrom<proto::ChatMetadata> for ChatMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::ChatMetadata) -> Result<Self, Self::Error> {
        Ok(Self {
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            viewed_at: optional_date_time(value.viewed_at, "viewed_at")?,
            project_id: value.project_id,
            deleted_at: optional_date_time(value.deleted_at, "deleted_at")?,
        })
    }
}

impl From<ChatSearchResponseItemWithMetadata> for proto::ChatSearchItem {
    fn from(value: ChatSearchResponseItemWithMetadata) -> Self {
        Self {
            metadata: value.metadata.map(Into::into),
            properties: properties_to_proto(value.properties),
            id: value.extra.id.to_string(),
            name: value.extra.name,
            owner_id: value.extra.owner_id,
            chat_id: value.extra.chat_id.to_string(),
            user_id: value.extra.user_id,
            chat_search_results: value
                .extra
                .chat_search_results
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

impl TryFrom<proto::ChatSearchItem> for ChatSearchResponseItemWithMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::ChatSearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            metadata: value.metadata.map(TryInto::try_into).transpose()?,
            properties: properties_from_proto(value.properties)?,
            extra: ChatSearchResponseItem {
                id: uuid(&value.id, "id")?,
                name: value.name,
                owner_id: value.owner_id,
                chat_id: uuid(&value.chat_id, "chat_id")?,
                user_id: value.user_id,
                chat_search_results: value
                    .chat_search_results
                    .into_iter()
                    .map(TryInto::try_into)
                    .collect::<Result<Vec<_>, _>>()?,
            },
        })
    }
}

// 3. Email
impl From<EmailSearchResult> for proto::EmailSearchResult {
    fn from(value: EmailSearchResult) -> Self {
        Self {
            message_id: value.message_id.map(|id| id.to_string()),
            sender: value.sender,
            pretty_sender: value.pretty_sender,
            recipients: value.recipients,
            cc: value.cc,
            bcc: value.bcc,
            labels: value.labels,
            sent_at: value.sent_at.map(timestamp),
            highlight: Some(value.highlight.into()),
            score: value.score,
        }
    }
}

impl TryFrom<proto::EmailSearchResult> for EmailSearchResult {
    type Error = ConversionError;

    fn try_from(value: proto::EmailSearchResult) -> Result<Self, Self::Error> {
        Ok(Self {
            message_id: optional_uuid(value.message_id, "message_id")?,
            sender: value.sender,
            pretty_sender: value.pretty_sender,
            recipients: value.recipients,
            cc: value.cc,
            bcc: value.bcc,
            labels: value.labels,
            sent_at: optional_date_time(value.sent_at, "sent_at")?,
            highlight: highlight_from_proto(value.highlight),
            score: value.score,
        })
    }
}

impl From<EmailSearchParticipant> for proto::EmailSearchParticipant {
    fn from(value: EmailSearchParticipant) -> Self {
        Self {
            email: value.email,
            name: value.name,
        }
    }
}

impl From<proto::EmailSearchParticipant> for EmailSearchParticipant {
    fn from(value: proto::EmailSearchParticipant) -> Self {
        Self {
            email: value.email,
            name: value.name,
        }
    }
}

impl From<EmailSearchResponseItemWithMetadata> for proto::EmailSearchItem {
    fn from(value: EmailSearchResponseItemWithMetadata) -> Self {
        Self {
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            viewed_at: value.viewed_at.map(timestamp),
            snippet: value.snippet,
            is_read: value.is_read,
            inbox_visible: value.inbox_visible,
            has_received_mail: value.has_received_mail,
            is_draft: value.is_draft,
            is_important: value.is_important,
            properties: properties_to_proto(value.properties),
            id: value.extra.id.to_string(),
            name: value.extra.name,
            owner_id: value.extra.owner_id,
            subject: value.extra.subject,
            thread_id: value.extra.thread_id.to_string(),
            user_id: value.extra.user_id,
            link_id: value.extra.link_id.to_string(),
            email_message_search_results: value
                .extra
                .email_message_search_results
                .into_iter()
                .map(Into::into)
                .collect(),
            participants: value
                .extra
                .participants
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

impl TryFrom<proto::EmailSearchItem> for EmailSearchResponseItemWithMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::EmailSearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            viewed_at: optional_date_time(value.viewed_at, "viewed_at")?,
            snippet: value.snippet,
            is_read: value.is_read,
            inbox_visible: value.inbox_visible,
            has_received_mail: value.has_received_mail,
            is_draft: value.is_draft,
            is_important: value.is_important,
            properties: properties_from_proto(value.properties)?,
            extra: EmailSearchResponseItem {
                id: uuid(&value.id, "id")?,
                name: value.name,
                owner_id: value.owner_id,
                subject: value.subject,
                thread_id: uuid(&value.thread_id, "thread_id")?,
                user_id: value.user_id,
                link_id: uuid(&value.link_id, "link_id")?,
                email_message_search_results: value
                    .email_message_search_results
                    .into_iter()
                    .map(TryInto::try_into)
                    .collect::<Result<Vec<_>, _>>()?,
                participants: value.participants.into_iter().map(Into::into).collect(),
            },
        })
    }
}

// 4. ChannelMessage
impl From<ChannelMessageSearchResponseItem> for proto::ChannelMessageSearchItem {
    fn from(value: ChannelMessageSearchResponseItem) -> Self {
        Self {
            id: value.id.to_string(),
            owner_id: value.owner_id,
            channel_type: value.channel_type,
            channel_id: value.channel_id.to_string(),
            channel_name: value.channel_name,
            message_id: value.message_id.to_string(),
            thread_id: value.thread_id.map(|id| id.to_string()),
            sender_id: value.sender_id,
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            deleted_at: value.deleted_at.map(timestamp),
            highlight: Some(value.highlight.into()),
            score: value.score,
        }
    }
}

impl TryFrom<proto::ChannelMessageSearchItem> for ChannelMessageSearchResponseItem {
    type Error = ConversionError;

    fn try_from(value: proto::ChannelMessageSearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            id: uuid(&value.id, "id")?,
            owner_id: value.owner_id,
            channel_type: value.channel_type,
            channel_id: uuid(&value.channel_id, "channel_id")?,
            channel_name: value.channel_name,
            message_id: uuid(&value.message_id, "message_id")?,
            thread_id: optional_uuid(value.thread_id, "thread_id")?,
            sender_id: value.sender_id,
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            deleted_at: optional_date_time(value.deleted_at, "deleted_at")?,
            highlight: highlight_from_proto(value.highlight),
            score: value.score,
        })
    }
}

// 5. Channel
impl From<ChannelMetadata> for proto::ChannelMetadata {
    fn from(value: ChannelMetadata) -> Self {
        Self {
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            viewed_at: value.viewed_at.map(timestamp),
            interacted_at: value.interacted_at.map(timestamp),
        }
    }
}

impl TryFrom<proto::ChannelMetadata> for ChannelMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::ChannelMetadata) -> Result<Self, Self::Error> {
        Ok(Self {
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            viewed_at: optional_date_time(value.viewed_at, "viewed_at")?,
            interacted_at: optional_date_time(value.interacted_at, "interacted_at")?,
        })
    }
}

impl From<ChannelNameSearchResponseItem> for proto::ChannelNameSearchItem {
    fn from(value: ChannelNameSearchResponseItem) -> Self {
        Self {
            metadata: value.metadata.map(Into::into),
            id: value.id.to_string(),
            owner_id: value.owner_id,
            channel_type: value.channel_type,
            channel_id: value.channel_id.to_string(),
            highlight: Some(value.highlight.into()),
            score: value.score,
        }
    }
}

impl TryFrom<proto::ChannelNameSearchItem> for ChannelNameSearchResponseItem {
    type Error = ConversionError;

    fn try_from(value: proto::ChannelNameSearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            metadata: value.metadata.map(TryInto::try_into).transpose()?,
            id: uuid(&value.id, "id")?,
            owner_id: value.owner_id,
            channel_type: value.channel_type,
            channel_id: uuid(&value.channel_id, "channel_id")?,
            highlight: highlight_from_proto(value.highlight),
            score: value.score,
        })
    }
}

// 6. Project
impl From<ProjectSearchResult> for proto::ProjectSearchResult {
    fn from(value: ProjectSearchResult) -> Self {
        Self {
            highlight: Some(value.highlight.into()),
            score: value.score,
        }
    }
}

impl From<proto::ProjectSearchResult> for ProjectSearchResult {
    fn from(value: proto::ProjectSearchResult) -> Self {
        Self {
            highlight: highlight_from_proto(value.highlight),
            score: value.score,
        }
    }
}

impl From<ProjectMetadata> for proto::ProjectMetadata {
    fn from(value: ProjectMetadata) -> Self {
        Self {
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            viewed_at: value.viewed_at.map(timestamp),
            parent_project_id: value.parent_project_id,
            deleted_at: value.deleted_at.map(timestamp),
        }
    }
}

impl TryFrom<proto::ProjectMetadata> for ProjectMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::ProjectMetadata) -> Result<Self, Self::Error> {
        Ok(Self {
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            viewed_at: optional_date_time(value.viewed_at, "viewed_at")?,
            parent_project_id: value.parent_project_id,
            deleted_at: optional_date_time(value.deleted_at, "deleted_at")?,
        })
    }
}

impl From<ProjectSearchResponseItemWithMetadata> for proto::ProjectSearchItem {
    fn from(value: ProjectSearchResponseItemWithMetadata) -> Self {
        Self {
            metadata: value.metadata.map(Into::into),
            properties: properties_to_proto(value.properties),
            id: value.extra.id.to_string(),
            name: value.extra.name,
            owner_id: value.extra.owner_id,
            updated_at: Some(timestamp(value.extra.updated_at)),
            created_at: Some(timestamp(value.extra.created_at)),
            project_search_results: value
                .extra
                .project_search_results
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

impl TryFrom<proto::ProjectSearchItem> for ProjectSearchResponseItemWithMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::ProjectSearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            metadata: value.metadata.map(TryInto::try_into).transpose()?,
            properties: properties_from_proto(value.properties)?,
            extra: ProjectSearchResponseItem {
                id: uuid(&value.id, "id")?,
                name: value.name,
                owner_id: value.owner_id,
                updated_at: date_time(value.updated_at, "updated_at")?,
                created_at: date_time(value.created_at, "created_at")?,
                project_search_results: value
                    .project_search_results
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            },
        })
    }
}

// 7. Call
impl From<CallRecordSearchResult> for proto::CallRecordSearchResult {
    fn from(value: CallRecordSearchResult) -> Self {
        Self {
            transcript_id: value.transcript_id.map(|id| id.to_string()),
            speaker_id: value.speaker_id,
            sequence_num: value.sequence_num,
            started_at: value.started_at.map(timestamp),
            ended_at: value.ended_at.map(timestamp),
            highlight: Some(value.highlight.into()),
            score: value.score,
        }
    }
}

impl TryFrom<proto::CallRecordSearchResult> for CallRecordSearchResult {
    type Error = ConversionError;

    fn try_from(value: proto::CallRecordSearchResult) -> Result<Self, Self::Error> {
        Ok(Self {
            transcript_id: optional_uuid(value.transcript_id, "transcript_id")?,
            speaker_id: value.speaker_id,
            sequence_num: value.sequence_num,
            started_at: optional_date_time(value.started_at, "started_at")?,
            ended_at: optional_date_time(value.ended_at, "ended_at")?,
            highlight: highlight_from_proto(value.highlight),
            score: value.score,
        })
    }
}

impl From<CallRecordMetadata> for proto::CallRecordMetadata {
    fn from(value: CallRecordMetadata) -> Self {
        Self {
            created_by: value.created_by,
            started_at: Some(timestamp(value.started_at)),
            ended_at: Some(timestamp(value.ended_at)),
            duration_ms: value.duration_ms,
            updated_at: Some(timestamp(value.updated_at)),
            channel_name: value.channel_name,
            status: call_status_to_proto(value.status),
            attended: value.attended,
        }
    }
}

impl TryFrom<proto::CallRecordMetadata> for CallRecordMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::CallRecordMetadata) -> Result<Self, Self::Error> {
        Ok(Self {
            created_by: value.created_by,
            started_at: date_time(value.started_at, "started_at")?,
            ended_at: date_time(value.ended_at, "ended_at")?,
            duration_ms: value.duration_ms,
            updated_at: date_time(value.updated_at, "updated_at")?,
            channel_name: value.channel_name,
            status: required_call_status_from_proto(value.status, "status")?,
            attended: value.attended,
        })
    }
}

impl From<CallRecordSearchResponseItemWithMetadata> for proto::CallRecordSearchItem {
    fn from(value: CallRecordSearchResponseItemWithMetadata) -> Self {
        Self {
            metadata: value.metadata.map(Into::into),
            properties: properties_to_proto(value.properties),
            id: value.extra.id.to_string(),
            name: value.extra.name,
            owner_id: value.extra.owner_id,
            call_id: value.extra.call_id.to_string(),
            channel_id: value.extra.channel_id.map(|id| id.to_string()),
            participant_ids: value.extra.participant_ids,
            call_search_results: value
                .extra
                .call_search_results
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

impl TryFrom<proto::CallRecordSearchItem> for CallRecordSearchResponseItemWithMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::CallRecordSearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            metadata: value.metadata.map(TryInto::try_into).transpose()?,
            properties: properties_from_proto(value.properties)?,
            extra: CallRecordSearchResponseItem {
                id: uuid(&value.id, "id")?,
                name: value.name,
                owner_id: value.owner_id,
                call_id: uuid(&value.call_id, "call_id")?,
                channel_id: optional_uuid(value.channel_id, "channel_id")?,
                participant_ids: value.participant_ids,
                call_search_results: value
                    .call_search_results
                    .into_iter()
                    .map(TryInto::try_into)
                    .collect::<Result<Vec<_>, _>>()?,
            },
        })
    }
}

// 8. Company (CRM)
impl From<CrmCompanySearchDomain> for proto::CrmCompanySearchDomain {
    fn from(value: CrmCompanySearchDomain) -> Self {
        Self {
            id: value.id.to_string(),
            company_id: value.company_id.to_string(),
            domain: value.domain,
            created_at: Some(timestamp(value.created_at)),
        }
    }
}

impl TryFrom<proto::CrmCompanySearchDomain> for CrmCompanySearchDomain {
    type Error = ConversionError;

    fn try_from(value: proto::CrmCompanySearchDomain) -> Result<Self, Self::Error> {
        Ok(Self {
            id: uuid(&value.id, "id")?,
            company_id: uuid(&value.company_id, "company_id")?,
            domain: value.domain,
            created_at: date_time(value.created_at, "created_at")?,
        })
    }
}

impl From<CrmCompanySearchResponseItem> for proto::CrmCompanySearchItem {
    fn from(value: CrmCompanySearchResponseItem) -> Self {
        Self {
            id: value.id.to_string(),
            team_id: value.team_id.to_string(),
            name: value.name,
            name_highlighted: value.name_highlighted,
            description: value.description,
            icon_url: value.icon_url,
            custom_logo_file_id: value.custom_logo_file_id.map(|id| id.to_string()),
            hidden: value.hidden,
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            domains: value.domains.into_iter().map(Into::into).collect(),
            private: value.private,
        }
    }
}

impl TryFrom<proto::CrmCompanySearchItem> for CrmCompanySearchResponseItem {
    type Error = ConversionError;

    fn try_from(value: proto::CrmCompanySearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            id: uuid(&value.id, "id")?,
            team_id: uuid(&value.team_id, "team_id")?,
            name: value.name,
            name_highlighted: value.name_highlighted,
            description: value.description,
            icon_url: value.icon_url,
            custom_logo_file_id: optional_uuid(value.custom_logo_file_id, "custom_logo_file_id")?,
            hidden: value.hidden,
            private: value.private,
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            domains: value
                .domains
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

// 9. CalendarEvent
impl From<CalendarEventSearchTime> for proto::CalendarEventSearchTime {
    fn from(value: CalendarEventSearchTime) -> Self {
        let kind = match value {
            CalendarEventSearchTime::Timed {
                starts_at,
                ends_at,
                time_zone,
            } => proto::calendar_event_search_time::Kind::Timed(proto::CalendarEventTimedTime {
                starts_at: Some(timestamp(starts_at)),
                ends_at: Some(timestamp(ends_at)),
                time_zone,
            }),
            CalendarEventSearchTime::AllDay {
                start_date,
                end_date,
            } => proto::calendar_event_search_time::Kind::AllDay(proto::CalendarEventAllDayTime {
                start_date: start_date.format("%Y-%m-%d").to_string(),
                end_date: end_date.format("%Y-%m-%d").to_string(),
            }),
        };
        Self { kind: Some(kind) }
    }
}

impl TryFrom<proto::CalendarEventSearchTime> for CalendarEventSearchTime {
    type Error = ConversionError;

    fn try_from(value: proto::CalendarEventSearchTime) -> Result<Self, Self::Error> {
        match required(value.kind, "kind")? {
            proto::calendar_event_search_time::Kind::Timed(timed) => Ok(Self::Timed {
                starts_at: date_time(timed.starts_at, "starts_at")?,
                ends_at: date_time(timed.ends_at, "ends_at")?,
                time_zone: timed.time_zone,
            }),
            proto::calendar_event_search_time::Kind::AllDay(all_day) => Ok(Self::AllDay {
                start_date: naive_date(&all_day.start_date, "start_date")?,
                end_date: naive_date(&all_day.end_date, "end_date")?,
            }),
        }
    }
}

impl From<CalendarEventSearchOccurrence> for proto::CalendarEventSearchOccurrence {
    fn from(value: CalendarEventSearchOccurrence) -> Self {
        Self {
            occurrence_key: value.occurrence_key,
            time: Some(value.time.into()),
        }
    }
}

impl TryFrom<proto::CalendarEventSearchOccurrence> for CalendarEventSearchOccurrence {
    type Error = ConversionError;

    fn try_from(value: proto::CalendarEventSearchOccurrence) -> Result<Self, Self::Error> {
        Ok(Self {
            occurrence_key: value.occurrence_key,
            time: required(value.time, "time")?.try_into()?,
        })
    }
}

impl From<CalendarEventOrganizer> for proto::CalendarEventOrganizer {
    fn from(value: CalendarEventOrganizer) -> Self {
        Self {
            name: value.name,
            email: value.email,
        }
    }
}

impl From<proto::CalendarEventOrganizer> for CalendarEventOrganizer {
    fn from(value: proto::CalendarEventOrganizer) -> Self {
        Self {
            name: value.name,
            email: value.email,
        }
    }
}

fn calendar_event_role_to_proto(value: CalendarEventSearchRole) -> i32 {
    match value {
        CalendarEventSearchRole::Organizer => proto::CalendarEventSearchRole::Organizer,
        CalendarEventSearchRole::Guest => proto::CalendarEventSearchRole::Guest,
    }
    .into()
}

fn optional_calendar_event_role_from_proto(
    value: i32,
) -> Result<Option<CalendarEventSearchRole>, ConversionError> {
    match proto::CalendarEventSearchRole::try_from(value) {
        Ok(proto::CalendarEventSearchRole::Unspecified) => Ok(None),
        Ok(proto::CalendarEventSearchRole::Organizer) => {
            Ok(Some(CalendarEventSearchRole::Organizer))
        }
        Ok(proto::CalendarEventSearchRole::Guest) => Ok(Some(CalendarEventSearchRole::Guest)),
        Err(_) => Err(invalid("role", format!("unknown value {value}"))),
    }
}

impl From<CalendarEventSearchResult> for proto::CalendarEventSearchResult {
    fn from(value: CalendarEventSearchResult) -> Self {
        Self {
            highlight: Some(value.highlight.into()),
            score: value.score,
        }
    }
}

impl From<proto::CalendarEventSearchResult> for CalendarEventSearchResult {
    fn from(value: proto::CalendarEventSearchResult) -> Self {
        Self {
            highlight: highlight_from_proto(value.highlight),
            score: value.score,
        }
    }
}

impl From<CalendarEventMetadata> for proto::CalendarEventMetadata {
    fn from(value: CalendarEventMetadata) -> Self {
        Self {
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            status: value.status,
            time: Some(value.time.into()),
            is_recurring: value.is_recurring,
            occurrence: value.occurrence.map(Into::into),
            conference_url: value.conference_url,
            is_read_only: value.is_read_only,
            organizer: value.organizer.map(Into::into),
            calendar_name: value.calendar_name,
            contributes_to_availability: value.contributes_to_availability,
            inbox: value.inbox,
            role: value
                .role
                .map(calendar_event_role_to_proto)
                .unwrap_or(proto::CalendarEventSearchRole::Unspecified.into()),
            description: value.description,
        }
    }
}

impl TryFrom<proto::CalendarEventMetadata> for CalendarEventMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::CalendarEventMetadata) -> Result<Self, Self::Error> {
        Ok(Self {
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            status: value.status,
            time: required(value.time, "time")?.try_into()?,
            is_recurring: value.is_recurring,
            occurrence: value.occurrence.map(TryInto::try_into).transpose()?,
            conference_url: value.conference_url,
            is_read_only: value.is_read_only,
            organizer: value.organizer.map(Into::into),
            calendar_name: value.calendar_name,
            contributes_to_availability: value.contributes_to_availability,
            inbox: value.inbox,
            role: optional_calendar_event_role_from_proto(value.role)?,
            description: value.description,
        })
    }
}

impl From<CalendarEventSearchResponseItemWithMetadata> for proto::CalendarEventSearchItem {
    fn from(value: CalendarEventSearchResponseItemWithMetadata) -> Self {
        Self {
            metadata: value.metadata.map(Into::into),
            properties: properties_to_proto(value.properties),
            id: value.extra.id.to_string(),
            name: value.extra.name,
            owner_id: value.extra.owner_id,
            updated_at: Some(timestamp(value.extra.updated_at)),
            created_at: Some(timestamp(value.extra.created_at)),
            calendar_event_search_results: value
                .extra
                .calendar_event_search_results
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

impl TryFrom<proto::CalendarEventSearchItem> for CalendarEventSearchResponseItemWithMetadata {
    type Error = ConversionError;

    fn try_from(value: proto::CalendarEventSearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            metadata: value.metadata.map(TryInto::try_into).transpose()?,
            properties: properties_from_proto(value.properties)?,
            extra: CalendarEventSearchResponseItem {
                id: uuid(&value.id, "id")?,
                name: value.name,
                owner_id: value.owner_id,
                updated_at: date_time(value.updated_at, "updated_at")?,
                created_at: date_time(value.created_at, "created_at")?,
                calendar_event_search_results: value
                    .calendar_event_search_results
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            },
        })
    }
}

// 10. AgentSession
fn agent_session_author_to_proto(value: AgentSessionAuthor) -> i32 {
    match value {
        AgentSessionAuthor::User => proto::AgentSessionAuthor::User,
        AgentSessionAuthor::Agent => proto::AgentSessionAuthor::Agent,
    }
    .into()
}

fn agent_session_author_from_proto(value: i32) -> Result<AgentSessionAuthor, ConversionError> {
    enumeration(value, "author", |author| match author {
        proto::AgentSessionAuthor::Unspecified => None,
        proto::AgentSessionAuthor::User => Some(AgentSessionAuthor::User),
        proto::AgentSessionAuthor::Agent => Some(AgentSessionAuthor::Agent),
    })
}

impl From<SearchGotoAgentSession> for proto::SearchGotoAgentSession {
    fn from(value: SearchGotoAgentSession) -> Self {
        Self {
            message_turn: value.message_turn,
            author: agent_session_author_to_proto(value.author),
        }
    }
}

impl TryFrom<proto::SearchGotoAgentSession> for SearchGotoAgentSession {
    type Error = ConversionError;

    fn try_from(value: proto::SearchGotoAgentSession) -> Result<Self, Self::Error> {
        Ok(Self {
            message_turn: value.message_turn,
            author: agent_session_author_from_proto(value.author)?,
        })
    }
}

impl From<AgentSessionSearchResult> for proto::AgentSessionSearchResult {
    fn from(value: AgentSessionSearchResult) -> Self {
        Self {
            goto: value.goto.map(Into::into),
            highlight: Some(value.highlight.into()),
            score: value.score,
        }
    }
}

impl TryFrom<proto::AgentSessionSearchResult> for AgentSessionSearchResult {
    type Error = ConversionError;

    fn try_from(value: proto::AgentSessionSearchResult) -> Result<Self, Self::Error> {
        Ok(Self {
            goto: value.goto.map(TryInto::try_into).transpose()?,
            highlight: highlight_from_proto(value.highlight),
            score: value.score,
        })
    }
}

impl From<AgentSessionSearchResponseItem> for proto::AgentSessionSearchItem {
    fn from(value: AgentSessionSearchResponseItem) -> Self {
        Self {
            id: value.id.to_string(),
            name: value.name,
            owner_id: value.owner_id,
            bot_id: value.bot_id.to_string(),
            created_at: Some(timestamp(value.created_at)),
            updated_at: Some(timestamp(value.updated_at)),
            agent_session_search_results: value
                .agent_session_search_results
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

impl TryFrom<proto::AgentSessionSearchItem> for AgentSessionSearchResponseItem {
    type Error = ConversionError;

    fn try_from(value: proto::AgentSessionSearchItem) -> Result<Self, Self::Error> {
        Ok(Self {
            id: uuid(&value.id, "id")?,
            name: value.name,
            owner_id: value.owner_id,
            bot_id: uuid(&value.bot_id, "bot_id")?,
            created_at: date_time(value.created_at, "created_at")?,
            updated_at: date_time(value.updated_at, "updated_at")?,
            agent_session_search_results: value
                .agent_session_search_results
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
}

impl From<UnifiedSearchResponseItem> for proto::UnifiedSearchResponseItem {
    fn from(value: UnifiedSearchResponseItem) -> Self {
        let item = match value {
            UnifiedSearchResponseItem::Document(v) => {
                proto::unified_search_response_item::Item::Document(v.into())
            }
            UnifiedSearchResponseItem::Chat(v) => {
                proto::unified_search_response_item::Item::Chat(v.into())
            }
            UnifiedSearchResponseItem::Email(v) => {
                proto::unified_search_response_item::Item::Email(v.into())
            }
            UnifiedSearchResponseItem::ChannelMessage(v) => {
                proto::unified_search_response_item::Item::ChannelMessage(v.into())
            }
            UnifiedSearchResponseItem::Channel(v) => {
                proto::unified_search_response_item::Item::Channel(v.into())
            }
            UnifiedSearchResponseItem::Project(v) => {
                proto::unified_search_response_item::Item::Project(v.into())
            }
            UnifiedSearchResponseItem::Call(v) => {
                proto::unified_search_response_item::Item::Call(v.into())
            }
            UnifiedSearchResponseItem::Company(v) => {
                proto::unified_search_response_item::Item::Company(v.into())
            }
            UnifiedSearchResponseItem::CalendarEvent(v) => {
                proto::unified_search_response_item::Item::CalendarEvent(v.into())
            }
            UnifiedSearchResponseItem::AgentSession(v) => {
                proto::unified_search_response_item::Item::AgentSession(v.into())
            }
        };
        Self { item: Some(item) }
    }
}

impl TryFrom<proto::UnifiedSearchResponseItem> for UnifiedSearchResponseItem {
    type Error = ConversionError;

    fn try_from(value: proto::UnifiedSearchResponseItem) -> Result<Self, Self::Error> {
        match required(value.item, "item")? {
            proto::unified_search_response_item::Item::Document(v) => {
                Ok(Self::Document(v.try_into()?))
            }
            proto::unified_search_response_item::Item::Chat(v) => Ok(Self::Chat(v.try_into()?)),
            proto::unified_search_response_item::Item::Email(v) => Ok(Self::Email(v.try_into()?)),
            proto::unified_search_response_item::Item::ChannelMessage(v) => {
                Ok(Self::ChannelMessage(v.try_into()?))
            }
            proto::unified_search_response_item::Item::Channel(v) => {
                Ok(Self::Channel(v.try_into()?))
            }
            proto::unified_search_response_item::Item::Project(v) => {
                Ok(Self::Project(v.try_into()?))
            }
            proto::unified_search_response_item::Item::Call(v) => Ok(Self::Call(v.try_into()?)),
            proto::unified_search_response_item::Item::Company(v) => {
                Ok(Self::Company(v.try_into()?))
            }
            proto::unified_search_response_item::Item::CalendarEvent(v) => {
                Ok(Self::CalendarEvent(v.try_into()?))
            }
            proto::unified_search_response_item::Item::AgentSession(v) => {
                Ok(Self::AgentSession(v.try_into()?))
            }
        }
    }
}

impl From<UnifiedSearchResponse> for proto::SearchUnifiedResponse {
    fn from(value: UnifiedSearchResponse) -> Self {
        Self {
            results: value.results.into_iter().map(Into::into).collect(),
            next_cursor: value.next_cursor,
            query_filters: value.query_filters.map(Into::into),
        }
    }
}

impl TryFrom<proto::SearchUnifiedResponse> for UnifiedSearchResponse {
    type Error = ConversionError;

    fn try_from(value: proto::SearchUnifiedResponse) -> Result<Self, Self::Error> {
        Ok(Self {
            results: value
                .results
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            next_cursor: value.next_cursor,
            query_filters: value.query_filters.map(TryInto::try_into).transpose()?,
        })
    }
}

impl From<ChannelNameSearchResponse> for proto::SearchChannelNamesResponse {
    fn from(value: ChannelNameSearchResponse) -> Self {
        Self {
            results: value.results.into_iter().map(Into::into).collect(),
            next_cursor: value.next_cursor,
        }
    }
}

impl TryFrom<proto::SearchChannelNamesResponse> for ChannelNameSearchResponse {
    type Error = ConversionError;

    fn try_from(value: proto::SearchChannelNamesResponse) -> Result<Self, Self::Error> {
        Ok(Self {
            results: value
                .results
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            next_cursor: value.next_cursor,
        })
    }
}
