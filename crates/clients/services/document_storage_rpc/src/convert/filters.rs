use item_filters::ast::email::AttachmentKind;
use item_filters::ast::properties::{DateRange as PropertyDateRange, WholeDayZone};
use item_filters::{
    AgentSessionFilters, CalendarEventFilters, CallFilters, CallStatus, ChannelFilters,
    ChannelThreadFilters, ChatFilters, CrmCompanyFilters, DocumentFilters, EmailFilters,
    EmailLabelMatch, EmailSearchView, EmailTextMatch, EmailTextPart, EntityFilters,
    ForeignEntityFilters, InitiativeFilters, NotificationFilters, ProjectFilters, PropertyFilter,
    SharedEmailFilter, TagFilterMode, TaskFilters,
};
use macro_rpc::convert::{ConversionError, enumeration, invalid, optional_date_time, timestamp};
use notification_state::NotificationState;

use crate::generated as proto;

pub(crate) fn notification_state_to_proto(state: NotificationState) -> i32 {
    match state {
        NotificationState::Unseen => proto::NotificationState::Unseen,
        NotificationState::Seen => proto::NotificationState::Seen,
        NotificationState::Done => proto::NotificationState::Done,
    }
    .into()
}

pub(crate) fn notification_state_from_proto(
    value: i32,
    field: &'static str,
) -> Result<NotificationState, ConversionError> {
    enumeration(value, field, |state| match state {
        proto::NotificationState::Unspecified => None,
        proto::NotificationState::Unseen => Some(NotificationState::Unseen),
        proto::NotificationState::Seen => Some(NotificationState::Seen),
        proto::NotificationState::Done => Some(NotificationState::Done),
    })
}

impl From<NotificationFilters> for proto::NotificationFilters {
    fn from(value: NotificationFilters) -> Self {
        Self {
            states: value
                .states
                .into_iter()
                .map(notification_state_to_proto)
                .collect(),
        }
    }
}

impl TryFrom<proto::NotificationFilters> for NotificationFilters {
    type Error = ConversionError;

    fn try_from(value: proto::NotificationFilters) -> Result<Self, Self::Error> {
        let states = value
            .states
            .into_iter()
            .map(|state| notification_state_from_proto(state, "states"))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { states })
    }
}

fn optional_notification_filters(
    value: Option<proto::NotificationFilters>,
) -> Result<NotificationFilters, ConversionError> {
    value
        .map(TryInto::try_into)
        .transpose()
        .map(Option::unwrap_or_default)
}

impl From<TaskFilters> for proto::TaskFilters {
    fn from(value: TaskFilters) -> Self {
        Self {
            include_cbm_atm_nc: value.include_cbm_atm_nc,
        }
    }
}

impl From<proto::TaskFilters> for TaskFilters {
    fn from(value: proto::TaskFilters) -> Self {
        Self {
            include_cbm_atm_nc: value.include_cbm_atm_nc,
        }
    }
}

impl From<DocumentFilters> for proto::DocumentFilters {
    fn from(value: DocumentFilters) -> Self {
        Self {
            file_types: value.file_types,
            document_ids: value.document_ids,
            project_ids: value.project_ids,
            owners: value.owners,
            importance: value.importance,
            notification_filters: Some(value.notification_filters.into()),
            task_filters: Some(value.task_filters.into()),
            sub_types: value.sub_types,
            is_email_attachment: value.is_email_attachment,
        }
    }
}

impl TryFrom<proto::DocumentFilters> for DocumentFilters {
    type Error = ConversionError;

    fn try_from(value: proto::DocumentFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            file_types: value.file_types,
            document_ids: value.document_ids,
            project_ids: value.project_ids,
            owners: value.owners,
            importance: value.importance,
            notification_filters: optional_notification_filters(value.notification_filters)?,
            task_filters: value.task_filters.map(Into::into).unwrap_or_default(),
            sub_types: value.sub_types,
            is_email_attachment: value.is_email_attachment,
        })
    }
}

impl From<ChatFilters> for proto::ChatFilters {
    fn from(value: ChatFilters) -> Self {
        Self {
            role: value.role,
            chat_ids: value.chat_ids,
            project_ids: value.project_ids,
            owners: value.owners,
            importance: value.importance,
            notification_filters: Some(value.notification_filters.into()),
        }
    }
}

impl TryFrom<proto::ChatFilters> for ChatFilters {
    type Error = ConversionError;

    fn try_from(value: proto::ChatFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            role: value.role,
            chat_ids: value.chat_ids,
            project_ids: value.project_ids,
            owners: value.owners,
            importance: value.importance,
            notification_filters: optional_notification_filters(value.notification_filters)?,
        })
    }
}

fn shared_email_filter_to_proto(value: SharedEmailFilter) -> i32 {
    match value {
        SharedEmailFilter::Exclude => proto::SharedEmailFilter::Exclude,
        SharedEmailFilter::Include => proto::SharedEmailFilter::Include,
        SharedEmailFilter::Only => proto::SharedEmailFilter::Only,
    }
    .into()
}

fn shared_email_filter_from_proto(value: i32) -> Result<SharedEmailFilter, ConversionError> {
    enumeration(value, "shared", |kind| match kind {
        proto::SharedEmailFilter::Unspecified => None,
        proto::SharedEmailFilter::Exclude => Some(SharedEmailFilter::Exclude),
        proto::SharedEmailFilter::Include => Some(SharedEmailFilter::Include),
        proto::SharedEmailFilter::Only => Some(SharedEmailFilter::Only),
    })
}

fn attachment_kind_to_proto(value: AttachmentKind) -> i32 {
    match value {
        AttachmentKind::Pdf => proto::AttachmentKind::Pdf,
        AttachmentKind::Image => proto::AttachmentKind::Image,
        AttachmentKind::Document => proto::AttachmentKind::Document,
    }
    .into()
}

fn attachment_kind_from_proto(value: i32) -> Result<AttachmentKind, ConversionError> {
    enumeration(value, "attachments", |kind| match kind {
        proto::AttachmentKind::Unspecified => None,
        proto::AttachmentKind::Pdf => Some(AttachmentKind::Pdf),
        proto::AttachmentKind::Image => Some(AttachmentKind::Image),
        proto::AttachmentKind::Document => Some(AttachmentKind::Document),
    })
}

fn email_search_view_to_proto(value: EmailSearchView) -> i32 {
    match value {
        EmailSearchView::Sent => proto::EmailSearchView::Sent,
        EmailSearchView::Drafts => proto::EmailSearchView::Drafts,
        EmailSearchView::Calendar => proto::EmailSearchView::Calendar,
    }
    .into()
}

fn optional_email_search_view_from_proto(
    value: i32,
    field: &'static str,
) -> Result<Option<EmailSearchView>, ConversionError> {
    match proto::EmailSearchView::try_from(value) {
        Ok(proto::EmailSearchView::Unspecified) => Ok(None),
        Ok(proto::EmailSearchView::Sent) => Ok(Some(EmailSearchView::Sent)),
        Ok(proto::EmailSearchView::Drafts) => Ok(Some(EmailSearchView::Drafts)),
        Ok(proto::EmailSearchView::Calendar) => Ok(Some(EmailSearchView::Calendar)),
        Err(_) => Err(invalid(field, format!("unknown value {value}"))),
    }
}

fn required_email_search_view_from_proto(
    value: i32,
    field: &'static str,
) -> Result<EmailSearchView, ConversionError> {
    enumeration(value, field, |view| match view {
        proto::EmailSearchView::Unspecified => None,
        proto::EmailSearchView::Sent => Some(EmailSearchView::Sent),
        proto::EmailSearchView::Drafts => Some(EmailSearchView::Drafts),
        proto::EmailSearchView::Calendar => Some(EmailSearchView::Calendar),
    })
}

fn email_text_part_to_proto(value: EmailTextPart) -> i32 {
    match value {
        EmailTextPart::Any => proto::EmailTextPart::Any,
        EmailTextPart::Subject => proto::EmailTextPart::Subject,
        EmailTextPart::From => proto::EmailTextPart::From,
        EmailTextPart::To => proto::EmailTextPart::To,
        EmailTextPart::Cc => proto::EmailTextPart::Cc,
        EmailTextPart::Bcc => proto::EmailTextPart::Bcc,
    }
    .into()
}

fn email_text_part_from_proto(value: i32) -> Result<EmailTextPart, ConversionError> {
    enumeration(value, "part", |part| match part {
        proto::EmailTextPart::Unspecified => None,
        proto::EmailTextPart::Any => Some(EmailTextPart::Any),
        proto::EmailTextPart::Subject => Some(EmailTextPart::Subject),
        proto::EmailTextPart::From => Some(EmailTextPart::From),
        proto::EmailTextPart::To => Some(EmailTextPart::To),
        proto::EmailTextPart::Cc => Some(EmailTextPart::Cc),
        proto::EmailTextPart::Bcc => Some(EmailTextPart::Bcc),
    })
}

impl From<EmailTextMatch> for proto::EmailTextMatch {
    fn from(value: EmailTextMatch) -> Self {
        Self {
            part: email_text_part_to_proto(value.part),
            text: value.text,
            exclude: value.exclude,
        }
    }
}

impl TryFrom<proto::EmailTextMatch> for EmailTextMatch {
    type Error = ConversionError;

    fn try_from(value: proto::EmailTextMatch) -> Result<Self, Self::Error> {
        Ok(Self {
            part: email_text_part_from_proto(value.part)?,
            text: value.text,
            exclude: value.exclude,
        })
    }
}

impl From<EmailLabelMatch> for proto::EmailLabelMatch {
    fn from(value: EmailLabelMatch) -> Self {
        Self {
            name: value.name,
            exclude: value.exclude,
        }
    }
}

impl From<proto::EmailLabelMatch> for EmailLabelMatch {
    fn from(value: proto::EmailLabelMatch) -> Self {
        Self {
            name: value.name,
            exclude: value.exclude,
        }
    }
}

impl From<EmailFilters> for proto::EmailFilters {
    fn from(value: EmailFilters) -> Self {
        Self {
            senders: value.senders,
            cc: value.cc,
            bcc: value.bcc,
            recipients: value.recipients,
            email_thread_ids: value.email_thread_ids,
            link_ids: value.link_ids,
            project_ids: value.project_ids,
            importance: value.importance,
            is_read: value.is_read,
            notification_filters: Some(value.notification_filters.into()),
            done: value.done,
            include_labels: value.include_labels,
            exclude_labels: value.exclude_labels,
            shared: shared_email_filter_to_proto(value.shared),
            crm_domains: value.crm_domains,
            crm_addresses: value.crm_addresses,
            calendar_only: value.calendar_only,
            attachments: value
                .attachments
                .into_iter()
                .map(attachment_kind_to_proto)
                .collect(),
            view: value
                .view
                .map(email_search_view_to_proto)
                .unwrap_or(proto::EmailSearchView::Unspecified.into()),
            exclude_views: value
                .exclude_views
                .into_iter()
                .map(email_search_view_to_proto)
                .collect(),
            text_matches: value.text_matches.into_iter().map(Into::into).collect(),
            label_names: value.label_names.into_iter().map(Into::into).collect(),
            favorite: value.favorite,
            has_attachment: value.has_attachment,
            sent_after: value.sent_after.map(timestamp),
            sent_before: value.sent_before.map(timestamp),
        }
    }
}

impl TryFrom<proto::EmailFilters> for EmailFilters {
    type Error = ConversionError;

    fn try_from(value: proto::EmailFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            senders: value.senders,
            cc: value.cc,
            bcc: value.bcc,
            recipients: value.recipients,
            email_thread_ids: value.email_thread_ids,
            link_ids: value.link_ids,
            project_ids: value.project_ids,
            importance: value.importance,
            is_read: value.is_read,
            notification_filters: optional_notification_filters(value.notification_filters)?,
            done: value.done,
            include_labels: value.include_labels,
            exclude_labels: value.exclude_labels,
            shared: shared_email_filter_from_proto(value.shared)?,
            crm_domains: value.crm_domains,
            crm_addresses: value.crm_addresses,
            calendar_only: value.calendar_only,
            attachments: value
                .attachments
                .into_iter()
                .map(attachment_kind_from_proto)
                .collect::<Result<Vec<_>, _>>()?,
            view: optional_email_search_view_from_proto(value.view, "view")?,
            exclude_views: value
                .exclude_views
                .into_iter()
                .map(|view| required_email_search_view_from_proto(view, "exclude_views"))
                .collect::<Result<Vec<_>, _>>()?,
            text_matches: value
                .text_matches
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            label_names: value.label_names.into_iter().map(Into::into).collect(),
            favorite: value.favorite,
            has_attachment: value.has_attachment,
            sent_after: optional_date_time(value.sent_after, "sent_after")?,
            sent_before: optional_date_time(value.sent_before, "sent_before")?,
        })
    }
}

pub(crate) fn call_status_to_proto(value: CallStatus) -> i32 {
    match value {
        CallStatus::Attended => proto::CallStatus::Attended,
        CallStatus::Missed => proto::CallStatus::Missed,
        CallStatus::Unattended => proto::CallStatus::Unattended,
    }
    .into()
}

pub(crate) fn required_call_status_from_proto(
    value: i32,
    field: &'static str,
) -> Result<CallStatus, ConversionError> {
    enumeration(value, field, |status| match status {
        proto::CallStatus::Unspecified => None,
        proto::CallStatus::Attended => Some(CallStatus::Attended),
        proto::CallStatus::Missed => Some(CallStatus::Missed),
        proto::CallStatus::Unattended => Some(CallStatus::Unattended),
    })
}

fn optional_call_status_from_proto(
    value: i32,
    field: &'static str,
) -> Result<Option<CallStatus>, ConversionError> {
    match proto::CallStatus::try_from(value) {
        Ok(proto::CallStatus::Unspecified) => Ok(None),
        Ok(proto::CallStatus::Attended) => Ok(Some(CallStatus::Attended)),
        Ok(proto::CallStatus::Missed) => Ok(Some(CallStatus::Missed)),
        Ok(proto::CallStatus::Unattended) => Ok(Some(CallStatus::Unattended)),
        Err(_) => Err(invalid(field, format!("unknown value {value}"))),
    }
}

impl From<CallFilters> for proto::CallFilters {
    fn from(value: CallFilters) -> Self {
        Self {
            call_ids: value.call_ids,
            channel_ids: value.channel_ids,
            speaker_ids: value.speaker_ids,
            status: value
                .status
                .map(call_status_to_proto)
                .unwrap_or(proto::CallStatus::Unspecified.into()),
            attended: value.attended,
        }
    }
}

impl TryFrom<proto::CallFilters> for CallFilters {
    type Error = ConversionError;

    fn try_from(value: proto::CallFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            call_ids: value.call_ids,
            channel_ids: value.channel_ids,
            speaker_ids: value.speaker_ids,
            status: optional_call_status_from_proto(value.status, "status")?,
            attended: value.attended,
        })
    }
}

impl From<CalendarEventFilters> for proto::CalendarEventFilters {
    fn from(value: CalendarEventFilters) -> Self {
        Self {
            calendar_event_ids: value.calendar_event_ids,
            statuses: value.statuses,
            starts_before: value.starts_before.map(timestamp),
            ends_after: value.ends_after.map(timestamp),
            attendees: value.attendees,
            organizers: value.organizers,
        }
    }
}

impl TryFrom<proto::CalendarEventFilters> for CalendarEventFilters {
    type Error = ConversionError;

    fn try_from(value: proto::CalendarEventFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            calendar_event_ids: value.calendar_event_ids,
            statuses: value.statuses,
            starts_before: optional_date_time(value.starts_before, "starts_before")?,
            ends_after: optional_date_time(value.ends_after, "ends_after")?,
            attendees: value.attendees,
            organizers: value.organizers,
        })
    }
}

impl From<InitiativeFilters> for proto::InitiativeFilters {
    fn from(value: InitiativeFilters) -> Self {
        Self {
            include: value.include,
            initiative_ids: value.initiative_ids,
            owners: value.owners,
            name: value.name,
            due_before: value.due_before.map(timestamp),
            due_after: value.due_after.map(timestamp),
            notification_filters: Some(value.notification_filters.into()),
        }
    }
}

impl TryFrom<proto::InitiativeFilters> for InitiativeFilters {
    type Error = ConversionError;

    fn try_from(value: proto::InitiativeFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            include: value.include,
            initiative_ids: value.initiative_ids,
            owners: value.owners,
            name: value.name,
            due_before: optional_date_time(value.due_before, "due_before")?,
            due_after: optional_date_time(value.due_after, "due_after")?,
            notification_filters: optional_notification_filters(value.notification_filters)?,
        })
    }
}

impl From<AgentSessionFilters> for proto::AgentSessionFilters {
    fn from(value: AgentSessionFilters) -> Self {
        Self {
            include: value.include,
            ids: value.ids,
            owners: value.owners,
        }
    }
}

impl From<proto::AgentSessionFilters> for AgentSessionFilters {
    fn from(value: proto::AgentSessionFilters) -> Self {
        Self {
            include: value.include,
            ids: value.ids,
            owners: value.owners,
        }
    }
}

impl From<ForeignEntityFilters> for proto::ForeignEntityFilters {
    fn from(value: ForeignEntityFilters) -> Self {
        Self {
            ids: value.ids,
            foreign_entity_ids: value.foreign_entity_ids,
            foreign_entity_sources: value.foreign_entity_sources,
            includes_me: value.includes_me,
            notification_filters: Some(value.notification_filters.into()),
        }
    }
}

impl TryFrom<proto::ForeignEntityFilters> for ForeignEntityFilters {
    type Error = ConversionError;

    fn try_from(value: proto::ForeignEntityFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            ids: value.ids,
            foreign_entity_ids: value.foreign_entity_ids,
            foreign_entity_sources: value.foreign_entity_sources,
            includes_me: value.includes_me,
            notification_filters: optional_notification_filters(value.notification_filters)?,
        })
    }
}

impl From<ChannelFilters> for proto::ChannelFilters {
    fn from(value: ChannelFilters) -> Self {
        Self {
            thread_ids: value.thread_ids,
            mentions: value.mentions,
            org_id: value.org_id,
            team_id: value.team_id,
            channel_ids: value.channel_ids,
            sender_ids: value.sender_ids,
            channel_types: value.channel_types,
            importance: value.importance,
            is_participant: value.is_participant,
            notification_filters: Some(value.notification_filters.into()),
        }
    }
}

impl TryFrom<proto::ChannelFilters> for ChannelFilters {
    type Error = ConversionError;

    fn try_from(value: proto::ChannelFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            thread_ids: value.thread_ids,
            mentions: value.mentions,
            org_id: value.org_id,
            team_id: value.team_id,
            channel_ids: value.channel_ids,
            sender_ids: value.sender_ids,
            channel_types: value.channel_types,
            importance: value.importance,
            is_participant: value.is_participant,
            notification_filters: optional_notification_filters(value.notification_filters)?,
        })
    }
}

impl From<ChannelThreadFilters> for proto::ChannelThreadFilters {
    fn from(value: ChannelThreadFilters) -> Self {
        Self {
            thread_ids: value.thread_ids,
            channel_ids: value.channel_ids,
            root_sender_ids: value.root_sender_ids,
            participant_ids: value.participant_ids,
        }
    }
}

impl From<proto::ChannelThreadFilters> for ChannelThreadFilters {
    fn from(value: proto::ChannelThreadFilters) -> Self {
        Self {
            thread_ids: value.thread_ids,
            channel_ids: value.channel_ids,
            root_sender_ids: value.root_sender_ids,
            participant_ids: value.participant_ids,
        }
    }
}

impl From<PropertyDateRange> for proto::PropertyDateFilterRange {
    fn from(value: PropertyDateRange) -> Self {
        Self {
            start: value.start.map(timestamp),
            end: value.end.map(timestamp),
            whole_days_in: value.whole_days_in.map(|zone| zone.as_str().to_owned()),
        }
    }
}

impl TryFrom<proto::PropertyDateFilterRange> for PropertyDateRange {
    type Error = ConversionError;

    fn try_from(value: proto::PropertyDateFilterRange) -> Result<Self, Self::Error> {
        let whole_days_in = value
            .whole_days_in
            .map(|zone| {
                WholeDayZone::new(zone)
                    .map_err(|_| invalid("whole_days_in", "expected an IANA time zone name"))
            })
            .transpose()?;
        Ok(Self {
            start: optional_date_time(value.start, "start")?,
            end: optional_date_time(value.end, "end")?,
            whole_days_in,
        })
    }
}

impl From<PropertyFilter> for proto::PropertyFilter {
    fn from(value: PropertyFilter) -> Self {
        Self {
            property_definition_id: value.property_definition_id,
            entity_type: value.entity_type,
            option_ids: value.option_ids,
            entity_ids: value.entity_ids,
            date_range: value.date_range.map(Into::into),
            has_date: value.has_date,
        }
    }
}

impl TryFrom<proto::PropertyFilter> for PropertyFilter {
    type Error = ConversionError;

    fn try_from(value: proto::PropertyFilter) -> Result<Self, Self::Error> {
        Ok(Self {
            property_definition_id: value.property_definition_id,
            entity_type: value.entity_type,
            option_ids: value.option_ids,
            entity_ids: value.entity_ids,
            date_range: value.date_range.map(TryInto::try_into).transpose()?,
            has_date: value.has_date,
        })
    }
}

impl From<CrmCompanyFilters> for proto::CrmCompanyFilters {
    fn from(value: CrmCompanyFilters) -> Self {
        Self {
            company_ids: value.company_ids,
            hidden: value.hidden,
        }
    }
}

impl From<proto::CrmCompanyFilters> for CrmCompanyFilters {
    fn from(value: proto::CrmCompanyFilters) -> Self {
        Self {
            company_ids: value.company_ids,
            hidden: value.hidden,
        }
    }
}

impl From<ProjectFilters> for proto::ProjectFilters {
    fn from(value: ProjectFilters) -> Self {
        Self {
            project_ids: value.project_ids,
            include_root: value.include_root,
            owners: value.owners,
            importance: value.importance,
            notification_filters: Some(value.notification_filters.into()),
        }
    }
}

impl TryFrom<proto::ProjectFilters> for ProjectFilters {
    type Error = ConversionError;

    fn try_from(value: proto::ProjectFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            project_ids: value.project_ids,
            include_root: value.include_root,
            owners: value.owners,
            importance: value.importance,
            notification_filters: optional_notification_filters(value.notification_filters)?,
        })
    }
}

fn tag_filter_mode_to_proto(value: TagFilterMode) -> i32 {
    match value {
        TagFilterMode::Any => proto::TagFilterMode::Any,
        TagFilterMode::All => proto::TagFilterMode::All,
    }
    .into()
}

fn tag_filter_mode_from_proto(value: i32) -> Result<TagFilterMode, ConversionError> {
    enumeration(value, "tag_filter_mode", |mode| match mode {
        proto::TagFilterMode::Unspecified => None,
        proto::TagFilterMode::Any => Some(TagFilterMode::Any),
        proto::TagFilterMode::All => Some(TagFilterMode::All),
    })
}

impl From<EntityFilters> for proto::EntityFilters {
    fn from(value: EntityFilters) -> Self {
        Self {
            favorites_only: value.favorites_only,
            calendar_event_filters: Some(value.calendar_event_filters.into()),
            project_filters: Some(value.project_filters.into()),
            document_filters: Some(value.document_filters.into()),
            chat_filters: Some(value.chat_filters.into()),
            channel_filters: Some(value.channel_filters.into()),
            channel_thread_filters: Some(value.channel_thread_filters.into()),
            call_filters: Some(value.call_filters.into()),
            email_filters: Some(value.email_filters.into()),
            crm_company_filters: Some(value.crm_company_filters.into()),
            foreign_entity_filters: Some(value.foreign_entity_filters.into()),
            initiative_filters: Some(value.initiative_filters.into()),
            agent_session_filters: Some(value.agent_session_filters.into()),
            property_filters: value.property_filters.into_iter().map(Into::into).collect(),
            tag_option_ids: value.tag_option_ids,
            tag_filter_mode: tag_filter_mode_to_proto(value.tag_filter_mode),
        }
    }
}

impl TryFrom<proto::EntityFilters> for EntityFilters {
    type Error = ConversionError;

    fn try_from(value: proto::EntityFilters) -> Result<Self, Self::Error> {
        Ok(Self {
            favorites_only: value.favorites_only,
            calendar_event_filters: value
                .calendar_event_filters
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or_default(),
            project_filters: value
                .project_filters
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or_default(),
            document_filters: value
                .document_filters
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or_default(),
            chat_filters: value
                .chat_filters
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or_default(),
            channel_filters: value
                .channel_filters
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or_default(),
            channel_thread_filters: value
                .channel_thread_filters
                .map(Into::into)
                .unwrap_or_default(),
            call_filters: value
                .call_filters
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or_default(),
            email_filters: value
                .email_filters
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or_default(),
            crm_company_filters: value
                .crm_company_filters
                .map(Into::into)
                .unwrap_or_default(),
            foreign_entity_filters: value
                .foreign_entity_filters
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or_default(),
            initiative_filters: value
                .initiative_filters
                .map(TryInto::try_into)
                .transpose()?
                .unwrap_or_default(),
            agent_session_filters: value
                .agent_session_filters
                .map(Into::into)
                .unwrap_or_default(),
            property_filters: value
                .property_filters
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<_>, _>>()?,
            tag_option_ids: value.tag_option_ids,
            tag_filter_mode: tag_filter_mode_from_proto(value.tag_filter_mode)?,
        })
    }
}
