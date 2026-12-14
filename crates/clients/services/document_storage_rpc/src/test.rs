use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::{DateTime, NaiveDate, Utc};
use document_sub_type::DocumentSubType;
use hyper_util::rt::TokioIo;
use item_filters::ast::email::AttachmentKind;
use item_filters::ast::properties::{DateRange as FilterDateRange, WholeDayZone};
use item_filters::{
    AgentSessionFilters, CalendarEventFilters, CallFilters, CallStatus, ChannelFilters,
    ChannelThreadFilters, ChatFilters, CrmCompanyFilters, DocumentFilters, EmailFilters,
    EmailLabelMatch, EmailSearchView, EmailTextMatch, EmailTextPart, EntityFilters,
    ForeignEntityFilters, InitiativeFilters, NotificationFilters, ProjectFilters, PropertyFilter,
    SharedEmailFilter, TagFilterMode, TaskFilters,
};
use macro_rpc::error::RpcError;
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use notification_state::NotificationState;
use properties_types::service::property_definition::PropertyDefinition;
use properties_types::service::property_value::PropertyValue;
use properties_types::shared::{
    DataType, DateRange, DateValue, EntityReference, EntityType, PropertyOwner,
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
use soup_property::{SoupProperty, SoupSelectedOption};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tonic::transport::{Channel, Endpoint};
use uuid::Uuid;

use crate::client::DocumentStorageRpcClient;
use crate::generated as proto;
use crate::{
    ChannelNameSearchQuery, Cleanup, DssRpcError, ErrorCode, ErrorResponse, OwnedEntityKind,
    OwnedEntityPurge, Search, StarterGuide, UnifiedSearchQuery, is_search_busy,
};

const AUTH_PEER: &str = "spiffe://macro.com/dev/authentication-service";
const HARNESS_PEER: &str = "spiffe://macro.com/dev/agent-harness-service";
const EMAIL_PEER: &str = "spiffe://macro.com/dev/email-service";

const ID_1: Uuid = Uuid::from_u128(0x0195_0000_0000_7000_8000_0000_0000_0001);
const ID_2: Uuid = Uuid::from_u128(0x0195_0000_0000_7000_8000_0000_0000_0002);
const ID_3: Uuid = Uuid::from_u128(0x0195_0000_0000_7000_8000_0000_0000_0003);
const ID_4: Uuid = Uuid::from_u128(0x0195_0000_0000_7000_8000_0000_0000_0004);

fn user_id() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned()
}

fn ts(seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(seconds, 123_456_789).unwrap()
}

fn sample_highlight() -> SearchHighlight {
    SearchHighlight {
        name: Some("<macro_em>Roadmap</macro_em>".into()),
        content: vec!["snippet one".into(), "snippet two".into()],
        user_id: Some("macro|user@example.com".into()),
        sender: Some("sender@example.com".into()),
        recipients: vec!["to@example.com".into()],
        cc: vec!["cc@example.com".into()],
        bcc: vec!["bcc@example.com".into()],
    }
}

fn all_soup_properties() -> Vec<SoupProperty> {
    let make_def = |id, owner, data_type, specific| PropertyDefinition {
        id,
        owner,
        display_name: "Prop".into(),
        data_type,
        is_multi_select: true,
        specific_entity_type: specific,
        created_at: ts(1_700_000_000),
        updated_at: ts(1_700_000_100),
        is_system: false,
        is_metadata: true,
    };
    vec![
        SoupProperty {
            id: ID_1,
            definition: make_def(
                ID_2,
                PropertyOwner::User {
                    user_id: "macro|user@example.com".into(),
                },
                DataType::Boolean,
                Some(EntityType::Document),
            ),
            value: Some(PropertyValue::Bool(true)),
            selected_options: Vec::new(),
        },
        SoupProperty {
            id: ID_1,
            definition: make_def(
                ID_2,
                PropertyOwner::Team { team_id: ID_3 },
                DataType::Number,
                Some(EntityType::Task),
            ),
            value: Some(PropertyValue::Num(42.5)),
            selected_options: Vec::new(),
        },
        SoupProperty {
            id: ID_1,
            definition: make_def(
                ID_2,
                PropertyOwner::Database { database_id: ID_4 },
                DataType::String,
                Some(EntityType::DatabaseRow),
            ),
            value: Some(PropertyValue::Str("value".into())),
            selected_options: Vec::new(),
        },
        SoupProperty {
            id: ID_1,
            definition: make_def(ID_2, PropertyOwner::System, DataType::Date, None),
            value: Some(PropertyValue::Date(DateValue::with_time(ts(1_700_000_200)))),
            selected_options: Vec::new(),
        },
        SoupProperty {
            id: ID_1,
            definition: make_def(ID_2, PropertyOwner::System, DataType::DateRange, None),
            value: Some(PropertyValue::DateRange(
                DateRange::new(ts(1_700_000_200), ts(1_700_000_300)).unwrap(),
            )),
            selected_options: Vec::new(),
        },
        SoupProperty {
            id: ID_1,
            definition: make_def(ID_2, PropertyOwner::System, DataType::Tag, None),
            value: Some(PropertyValue::SelectOption(vec![ID_3, ID_4])),
            selected_options: vec![
                SoupSelectedOption {
                    id: ID_3,
                    group: Some("started".into()),
                    source_option_id: Some(ID_4),
                    display_order: 1,
                    color: Some("#E5484D".into()),
                },
                SoupSelectedOption {
                    id: ID_4,
                    group: None,
                    source_option_id: None,
                    display_order: 2,
                    color: None,
                },
            ],
        },
        SoupProperty {
            id: ID_1,
            definition: make_def(ID_2, PropertyOwner::System, DataType::Entity, None),
            value: Some(PropertyValue::EntityRef(vec![
                EntityReference::with_message_id("entity-1", EntityType::Channel, ID_4),
            ])),
            selected_options: Vec::new(),
        },
        SoupProperty {
            id: ID_1,
            definition: make_def(ID_2, PropertyOwner::System, DataType::Link, None),
            value: Some(PropertyValue::Link(vec!["https://example.com".into()])),
            selected_options: Vec::new(),
        },
        SoupProperty {
            id: ID_1,
            definition: make_def(ID_2, PropertyOwner::System, DataType::SelectString, None),
            value: None,
            selected_options: Vec::new(),
        },
    ]
}

fn rich_entity_filters() -> EntityFilters {
    EntityFilters {
        favorites_only: Some(true),
        calendar_event_filters: CalendarEventFilters {
            calendar_event_ids: vec![ID_1.to_string()],
            statuses: vec!["confirmed".into()],
            starts_before: Some(ts(1_700_000_000)),
            ends_after: Some(ts(1_699_000_000)),
            attendees: vec!["attendee@example.com".into()],
            organizers: vec!["organizer@example.com".into()],
        },
        project_filters: ProjectFilters {
            project_ids: vec![ID_2.to_string()],
            include_root: true,
            owners: vec!["macro|user@example.com".into()],
            importance: Some(true),
            notification_filters: NotificationFilters {
                states: vec![NotificationState::Unseen, NotificationState::Seen],
            },
        },
        document_filters: DocumentFilters {
            file_types: vec!["md".into(), "pdf".into()],
            document_ids: vec![ID_1.to_string()],
            project_ids: vec![ID_2.to_string()],
            owners: vec!["macro|user@example.com".into()],
            importance: Some(false),
            notification_filters: NotificationFilters {
                states: vec![NotificationState::Done],
            },
            task_filters: TaskFilters {
                include_cbm_atm_nc: Some(true),
            },
            sub_types: vec!["task".into()],
            is_email_attachment: Some(false),
        },
        chat_filters: ChatFilters {
            role: vec!["user".into(), "assistant".into()],
            chat_ids: vec![ID_3.to_string()],
            project_ids: vec![ID_2.to_string()],
            owners: vec!["macro|user@example.com".into()],
            importance: Some(true),
            notification_filters: NotificationFilters::default(),
        },
        channel_filters: ChannelFilters {
            thread_ids: vec![ID_1.to_string()],
            mentions: vec!["macro|user@example.com".into()],
            org_id: Some(7),
            team_id: Some(ID_4.to_string()),
            channel_ids: vec![ID_2.to_string()],
            sender_ids: vec!["macro|user@example.com".into()],
            channel_types: vec!["private".into()],
            importance: Some(true),
            is_participant: Some(true),
            notification_filters: NotificationFilters {
                states: vec![NotificationState::Unseen],
            },
        },
        channel_thread_filters: ChannelThreadFilters {
            thread_ids: vec![ID_1.to_string()],
            channel_ids: vec![ID_2.to_string()],
            root_sender_ids: vec!["macro|user@example.com".into()],
            participant_ids: vec!["macro|other@example.com".into()],
        },
        call_filters: CallFilters {
            call_ids: vec![ID_1.to_string()],
            channel_ids: vec![ID_2.to_string()],
            speaker_ids: vec!["macro|user@example.com".into()],
            status: Some(CallStatus::Missed),
            attended: Some(false),
        },
        email_filters: EmailFilters {
            senders: vec!["sender@example.com".into()],
            cc: vec!["cc@example.com".into()],
            bcc: vec!["bcc@example.com".into()],
            recipients: vec!["to@example.com".into()],
            email_thread_ids: vec![ID_1.to_string()],
            link_ids: vec![ID_2.to_string()],
            project_ids: vec![ID_3.to_string()],
            importance: Some(true),
            is_read: Some(false),
            notification_filters: NotificationFilters {
                states: vec![NotificationState::Seen],
            },
            done: Some(false),
            include_labels: vec!["INBOX".into()],
            exclude_labels: vec!["SPAM".into()],
            shared: SharedEmailFilter::Include,
            crm_domains: vec!["example.com".into()],
            crm_addresses: vec!["contact@example.com".into()],
            calendar_only: Some(true),
            attachments: vec![
                AttachmentKind::Pdf,
                AttachmentKind::Image,
                AttachmentKind::Document,
            ],
            view: Some(EmailSearchView::Sent),
            exclude_views: vec![EmailSearchView::Drafts, EmailSearchView::Calendar],
            text_matches: vec![EmailTextMatch {
                part: EmailTextPart::Subject,
                text: "quarterly".into(),
                exclude: true,
            }],
            label_names: vec![EmailLabelMatch {
                name: "urgent".into(),
                exclude: false,
            }],
            favorite: Some(true),
            has_attachment: Some(true),
            sent_after: Some(ts(1_700_000_000)),
            sent_before: Some(ts(1_700_100_000)),
        },
        crm_company_filters: CrmCompanyFilters {
            company_ids: vec![ID_1.to_string()],
            hidden: Some(false),
        },
        foreign_entity_filters: ForeignEntityFilters {
            ids: vec![ID_1.to_string()],
            foreign_entity_ids: vec!["42".into()],
            foreign_entity_sources: vec!["github".into()],
            includes_me: true,
            notification_filters: NotificationFilters::default(),
        },
        initiative_filters: InitiativeFilters {
            include: true,
            initiative_ids: vec![ID_1.to_string()],
            owners: vec!["macro|user@example.com".into()],
            name: Some("Launch".into()),
            due_before: Some(ts(1_700_500_000)),
            due_after: Some(ts(1_700_000_000)),
            notification_filters: NotificationFilters::default(),
        },
        agent_session_filters: AgentSessionFilters {
            include: true,
            ids: vec![ID_1.to_string()],
            owners: vec!["macro|user@example.com".into()],
        },
        property_filters: vec![PropertyFilter {
            property_definition_id: ID_1.to_string(),
            entity_type: Some("TASK".into()),
            option_ids: vec![ID_2.to_string()],
            entity_ids: vec!["macro|user@example.com".into()],
            date_range: Some(FilterDateRange {
                start: Some(ts(1_700_000_000)),
                end: Some(ts(1_700_100_000)),
                whole_days_in: Some(WholeDayZone::new("America/New_York").unwrap()),
            }),
            has_date: Some(true),
        }],
        tag_option_ids: vec![ID_3.to_string()],
        tag_filter_mode: TagFilterMode::All,
    }
}

fn all_ten_unified_items() -> Vec<UnifiedSearchResponseItem> {
    vec![
        UnifiedSearchResponseItem::Document(DocumentSearchResponseItemWithMetadata {
            metadata: Some(DocumentMetadata {
                created_at: ts(1_700_000_000),
                updated_at: ts(1_700_000_100),
                viewed_at: Some(ts(1_700_000_200)),
                project_id: Some(ID_2.to_string()),
                deleted_at: None,
            }),
            properties: Some(all_soup_properties()),
            extra: DocumentSearchResponseItem {
                id: ID_1,
                name: "Spec".into(),
                owner_id: "macro|user@example.com".into(),
                document_id: ID_1,
                document_name: "Spec".into(),
                file_type: Some("md".into()),
                sub_type: Some(DocumentSubType::Task),
                document_search_results: vec![DocumentSearchResult {
                    node_id: Some("node-1".into()),
                    highlight: sample_highlight(),
                    raw_content: Some(r#"{"text":"hello"}"#.into()),
                    score: Some(1.5),
                }],
            },
        }),
        UnifiedSearchResponseItem::Chat(ChatSearchResponseItemWithMetadata {
            metadata: Some(ChatMetadata {
                created_at: ts(1_700_000_000),
                updated_at: ts(1_700_000_100),
                viewed_at: None,
                project_id: None,
                deleted_at: Some(ts(1_700_000_500)),
            }),
            properties: Some(vec![]),
            extra: ChatSearchResponseItem {
                id: ID_2,
                name: "Chat".into(),
                owner_id: "macro|user@example.com".into(),
                chat_id: ID_2,
                user_id: "macro|user@example.com".into(),
                chat_search_results: vec![ChatMessageSearchResult {
                    chat_message_id: Some(ID_3),
                    role: Some("assistant".into()),
                    highlight: sample_highlight(),
                    score: Some(2.0),
                }],
            },
        }),
        UnifiedSearchResponseItem::Email(EmailSearchResponseItemWithMetadata {
            created_at: ts(1_700_000_000),
            updated_at: ts(1_700_000_100),
            viewed_at: Some(ts(1_700_000_150)),
            snippet: Some("Quick update".into()),
            is_read: true,
            inbox_visible: true,
            has_received_mail: false,
            is_draft: true,
            is_important: true,
            properties: None,
            extra: EmailSearchResponseItem {
                id: ID_3,
                name: Some("Subject".into()),
                owner_id: "macro|user@example.com".into(),
                subject: Some("Subject".into()),
                thread_id: ID_3,
                user_id: "macro|user@example.com".into(),
                link_id: ID_4,
                email_message_search_results: vec![EmailSearchResult {
                    message_id: Some(ID_1),
                    sender: "sender@example.com".into(),
                    pretty_sender: "Sender".into(),
                    recipients: vec!["to@example.com".into()],
                    cc: vec!["cc@example.com".into()],
                    bcc: vec!["bcc@example.com".into()],
                    labels: vec!["INBOX".into()],
                    sent_at: Some(ts(1_700_000_050)),
                    highlight: sample_highlight(),
                    score: Some(0.9),
                }],
                participants: vec![EmailSearchParticipant {
                    email: "sender@example.com".into(),
                    name: Some("Sender".into()),
                }],
            },
        }),
        UnifiedSearchResponseItem::ChannelMessage(ChannelMessageSearchResponseItem {
            id: ID_1,
            owner_id: Some("macro|user@example.com".into()),
            channel_type: "private".into(),
            channel_id: ID_1,
            channel_name: Some("engineering".into()),
            message_id: ID_2,
            thread_id: Some(ID_3),
            sender_id: "macro|user@example.com".into(),
            created_at: ts(1_700_000_000),
            updated_at: ts(1_700_000_100),
            deleted_at: None,
            highlight: sample_highlight(),
            score: Some(3.25),
        }),
        UnifiedSearchResponseItem::Channel(ChannelNameSearchResponseItem {
            metadata: Some(ChannelMetadata {
                created_at: ts(1_700_000_000),
                updated_at: ts(1_700_000_100),
                viewed_at: Some(ts(1_700_000_200)),
                interacted_at: Some(ts(1_700_000_300)),
            }),
            id: ID_2,
            owner_id: Some("macro|user@example.com".into()),
            channel_type: "direct_message".into(),
            channel_id: ID_2,
            highlight: sample_highlight(),
            score: None,
        }),
        UnifiedSearchResponseItem::Project(ProjectSearchResponseItemWithMetadata {
            metadata: Some(ProjectMetadata {
                created_at: ts(1_700_000_000),
                updated_at: ts(1_700_000_100),
                viewed_at: None,
                parent_project_id: Some(ID_4.to_string()),
                deleted_at: None,
            }),
            properties: None,
            extra: ProjectSearchResponseItem {
                id: ID_3,
                name: "Folder".into(),
                owner_id: "macro|user@example.com".into(),
                updated_at: ts(1_700_000_100),
                created_at: ts(1_700_000_000),
                project_search_results: vec![ProjectSearchResult {
                    highlight: sample_highlight(),
                    score: Some(1.0),
                }],
            },
        }),
        UnifiedSearchResponseItem::Call(CallRecordSearchResponseItemWithMetadata {
            metadata: Some(CallRecordMetadata {
                created_by: "macro|user@example.com".into(),
                started_at: ts(1_700_000_000),
                ended_at: ts(1_700_001_800),
                duration_ms: 1_800_000,
                updated_at: ts(1_700_001_800),
                channel_name: Some("standup".into()),
                status: CallStatus::Attended,
                attended: true,
            }),
            properties: None,
            extra: CallRecordSearchResponseItem {
                id: ID_4,
                name: Some("Weekly sync".into()),
                owner_id: "macro|user@example.com".into(),
                call_id: ID_4,
                channel_id: Some(ID_1),
                participant_ids: vec!["macro|user@example.com".into()],
                call_search_results: vec![CallRecordSearchResult {
                    transcript_id: Some(ID_2),
                    speaker_id: Some("macro|user@example.com".into()),
                    sequence_num: Some(4),
                    started_at: Some(ts(1_700_000_100)),
                    ended_at: Some(ts(1_700_000_120)),
                    highlight: sample_highlight(),
                    score: Some(0.5),
                }],
            },
        }),
        UnifiedSearchResponseItem::Company(CrmCompanySearchResponseItem {
            id: ID_1,
            team_id: ID_2,
            name: Some("Acme".into()),
            name_highlighted: Some("<macro_em>Acme</macro_em>".into()),
            description: Some("Widgets".into()),
            icon_url: Some("https://example.com/logo.png".into()),
            custom_logo_file_id: Some(ID_3),
            hidden: false,
            private: true,
            created_at: ts(1_700_000_000),
            updated_at: ts(1_700_000_100),
            domains: vec![CrmCompanySearchDomain {
                id: ID_4,
                company_id: ID_1,
                domain: "example.com".into(),
                created_at: ts(1_700_000_000),
            }],
        }),
        UnifiedSearchResponseItem::CalendarEvent(CalendarEventSearchResponseItemWithMetadata {
            metadata: Some(CalendarEventMetadata {
                created_at: ts(1_700_000_000),
                updated_at: ts(1_700_000_100),
                status: "confirmed".into(),
                time: CalendarEventSearchTime::Timed {
                    starts_at: ts(1_700_000_000),
                    ends_at: ts(1_700_003_600),
                    time_zone: Some("America/New_York".into()),
                },
                is_recurring: true,
                occurrence: Some(CalendarEventSearchOccurrence {
                    occurrence_key: "2026-12-10".into(),
                    time: CalendarEventSearchTime::AllDay {
                        start_date: NaiveDate::from_ymd_opt(2026, 12, 10).unwrap(),
                        end_date: NaiveDate::from_ymd_opt(2026, 12, 11).unwrap(),
                    },
                }),
                conference_url: Some("https://meet.example.com/abc".into()),
                is_read_only: false,
                organizer: Some(CalendarEventOrganizer {
                    name: Some("Organizer".into()),
                    email: Some("organizer@example.com".into()),
                }),
                calendar_name: Some("Primary".into()),
                contributes_to_availability: Some(true),
                inbox: Some("user@example.com".into()),
                role: Some(CalendarEventSearchRole::Organizer),
                description: Some("Agenda".into()),
            }),
            properties: None,
            extra: CalendarEventSearchResponseItem {
                id: ID_2,
                name: "Offsite".into(),
                owner_id: "macro|user@example.com".into(),
                updated_at: ts(1_700_000_100),
                created_at: ts(1_700_000_000),
                calendar_event_search_results: vec![CalendarEventSearchResult {
                    highlight: sample_highlight(),
                    score: Some(1.2),
                }],
            },
        }),
        UnifiedSearchResponseItem::AgentSession(AgentSessionSearchResponseItem {
            id: ID_3,
            name: "Refactor".into(),
            owner_id: "macro|user@example.com".into(),
            bot_id: ID_4,
            created_at: ts(1_700_000_000),
            updated_at: ts(1_700_000_100),
            agent_session_search_results: vec![AgentSessionSearchResult {
                goto: Some(SearchGotoAgentSession {
                    message_turn: 3,
                    author: AgentSessionAuthor::Agent,
                }),
                highlight: sample_highlight(),
                score: Some(4.0),
            }],
        }),
    ]
}

struct FakeDss {
    cleanup_calls: AtomicUsize,
    search_calls: AtomicUsize,
    starter_doc_id_seeds: std::sync::Mutex<Vec<Uuid>>,
}

impl FakeDss {
    fn new() -> Self {
        Self {
            cleanup_calls: AtomicUsize::new(0),
            search_calls: AtomicUsize::new(0),
            starter_doc_id_seeds: std::sync::Mutex::default(),
        }
    }
}

impl Cleanup for FakeDss {
    type Error = ErrorResponse;

    async fn delete_user_items(&self, user: &MacroUserIdStr<'_>) -> Result<(), Self::Error> {
        self.cleanup_calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(user.as_ref(), "macro|user@example.com");
        Ok(())
    }

    async fn purge_owned_entity(&self, request: OwnedEntityPurge) -> Result<(), Self::Error> {
        self.cleanup_calls.fetch_add(1, Ordering::SeqCst);
        if request.entity_id == ID_2 {
            return Err(ErrorResponse::new(
                ErrorCode::OwnedElsewhere,
                "entity belongs to another owner",
            ));
        }
        assert_eq!(request.kind, OwnedEntityKind::Document);
        assert_eq!(request.entity_id, ID_1);
        Ok(())
    }

    async fn delete_team_passwords(&self, team_id: Uuid) -> Result<(), Self::Error> {
        self.cleanup_calls.fetch_add(1, Ordering::SeqCst);
        if team_id == ID_2 {
            return Err(ErrorResponse::new(ErrorCode::VaultBusy, "lease held"));
        }
        if team_id == ID_3 {
            return Err(ErrorResponse::new(
                ErrorCode::VaultUnavailable,
                "openbao unavailable",
            ));
        }
        assert_eq!(team_id, ID_1);
        Ok(())
    }

    async fn initialize_starter_docs(
        &self,
        acting_user: &MacroUserIdStr<'_>,
        id_seed: Uuid,
    ) -> Result<Option<StarterGuide>, Self::Error> {
        self.cleanup_calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(acting_user.as_ref(), "macro|user@example.com");
        self.starter_doc_id_seeds.lock().unwrap().push(id_seed);
        Ok(Some(StarterGuide {
            document_id: ID_1,
            document_name: "Macro how to guide".into(),
        }))
    }
}

impl Search for FakeDss {
    type Error = ErrorResponse;

    async fn search_unified(
        &self,
        query: UnifiedSearchQuery,
    ) -> Result<UnifiedSearchResponse, Self::Error> {
        self.search_calls.fetch_add(1, Ordering::SeqCst);
        if query.request.query == "busy" {
            return Err(ErrorResponse::new(
                ErrorCode::SearchBusy,
                "search lanes busy",
            ));
        }
        if query.request.query.is_empty() {
            return Err(ErrorResponse::new(
                ErrorCode::InvalidRequest,
                "query must not be empty",
            ));
        }
        Ok(UnifiedSearchResponse {
            results: all_ten_unified_items(),
            next_cursor: Some("cursor-next".into()),
            query_filters: Some(query.request.filters.email_filters),
        })
    }

    async fn search_channel_names(
        &self,
        query: ChannelNameSearchQuery,
    ) -> Result<ChannelNameSearchResponse, Self::Error> {
        self.search_calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(query.acting_user.as_ref(), "macro|user@example.com");
        assert_eq!(query.request.query, "engineering");
        assert_eq!(query.request.match_type, MatchType::Exact);
        assert_eq!(query.page_size, 25);
        Ok(ChannelNameSearchResponse {
            results: vec![ChannelNameSearchResponseItem {
                metadata: Some(ChannelMetadata {
                    created_at: ts(1_700_000_000),
                    updated_at: ts(1_700_000_100),
                    viewed_at: None,
                    interacted_at: None,
                }),
                id: ID_1,
                owner_id: Some("macro|user@example.com".into()),
                channel_type: "private".into(),
                channel_id: ID_1,
                highlight: sample_highlight(),
                score: Some(1.0),
            }],
            next_cursor: Some("chan-cursor".into()),
        })
    }
}

async fn connect(identity: Option<&str>) -> (Channel, Arc<FakeDss>) {
    let backend = Arc::new(FakeDss::new());
    let server = crate::server::add_services(
        ServerBuilder::new(ServerSettings::default()),
        backend.clone(),
        backend.clone(),
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let peer = identity.map(|identity| PeerIdentity::new(identity.to_owned()));
    tokio::spawn(async move {
        server
            .serve_connection_from(
                server_io,
                peer,
                TaskTracker::new(),
                CancellationToken::new(),
            )
            .await;
    });

    let mut client_io = Some(client_io);
    let channel = Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    (channel, backend)
}

#[test]
fn purge_owned_entity_round_trips_and_refuses_invalid() {
    let request = OwnedEntityPurge {
        kind: OwnedEntityKind::Chat,
        entity_id: ID_1,
        owner: Owner::Team(ID_2),
    };
    let wire = proto::PurgeOwnedEntityRequest::from(request.clone());
    assert_eq!(OwnedEntityPurge::try_from(wire).unwrap(), request);

    let unspecified = proto::PurgeOwnedEntityRequest {
        kind: proto::OwnedEntityKind::Unspecified.into(),
        entity_id: ID_1.to_string(),
        owner_principal: ID_2.to_string(),
    };
    assert!(OwnedEntityPurge::try_from(unspecified).is_err());

    let bad_uuid = proto::PurgeOwnedEntityRequest {
        kind: proto::OwnedEntityKind::Project.into(),
        entity_id: "not-a-uuid".into(),
        owner_principal: ID_2.to_string(),
    };
    assert!(OwnedEntityPurge::try_from(bad_uuid).is_err());

    let bad_owner = proto::PurgeOwnedEntityRequest {
        kind: proto::OwnedEntityKind::Document.into(),
        entity_id: ID_1.to_string(),
        owner_principal: "not-an-owner".into(),
    };
    assert!(OwnedEntityPurge::try_from(bad_owner).is_err());
}

#[test]
fn starter_guide_round_trips_and_refuses_bad_uuid() {
    let guide = StarterGuide {
        document_id: ID_1,
        document_name: "Macro how to guide".into(),
    };
    let wire = proto::StarterGuide::from(guide.clone());
    assert_eq!(StarterGuide::try_from(wire).unwrap(), guide);

    let bad = proto::StarterGuide {
        document_id: "bad".into(),
        document_name: "Guide".into(),
    };
    assert!(StarterGuide::try_from(bad).is_err());
}

#[test]
fn unified_search_request_round_trips_all_16_filter_fields_and_refuses_invalid() {
    let query = UnifiedSearchQuery {
        acting_user: user_id(),
        request: UnifiedSearchRequest {
            query: "roadmap".into(),
            match_type: MatchType::Partial,
            filters: rich_entity_filters(),
            search_on: SearchOn::NameContent,
            include_crm: true,
            calendar_event_scope: CalendarEventSearchScope::SharedWithYou,
            term_matching: TermMatching::Dynamic,
            collapse: Some(true),
            time_zone: Some("America/New_York".into()),
        },
        cursor: Some("c1".into()),
        page_size: 50,
    };
    let expected_filters = query.request.filters.clone();
    let wire = proto::SearchUnifiedRequest::from(query);
    let round_tripped = UnifiedSearchQuery::try_from(wire.clone()).unwrap();
    assert_eq!(round_tripped.acting_user.as_ref(), "macro|user@example.com");
    assert_eq!(round_tripped.request.query, "roadmap");
    assert_eq!(round_tripped.request.match_type, MatchType::Partial);
    assert!(round_tripped.request.include_crm);
    assert_eq!(
        round_tripped.request.calendar_event_scope,
        CalendarEventSearchScope::SharedWithYou
    );
    assert_eq!(round_tripped.request.term_matching, TermMatching::Dynamic);
    assert_eq!(round_tripped.request.collapse, Some(true));
    assert_eq!(
        round_tripped.request.time_zone.as_deref(),
        Some("America/New_York")
    );
    assert_eq!(round_tripped.cursor.as_deref(), Some("c1"));
    assert_eq!(round_tripped.page_size, 50);
    assert_eq!(
        serde_json::to_value(&round_tripped.request.filters).unwrap(),
        serde_json::to_value(&expected_filters).unwrap(),
    );

    // Refusals: missing user, invalid user, unspecified match_type / search_on / scope / term_matching,
    // invalid whole_days_in zone, unspecified shared email filter.
    let mut missing_user = wire.clone();
    missing_user.acting_user = None;
    assert!(UnifiedSearchQuery::try_from(missing_user).is_err());

    let mut bad_user = wire.clone();
    bad_user.acting_user = Some(proto::MacroUser {
        id: "not-a-macro-user".into(),
    });
    assert!(UnifiedSearchQuery::try_from(bad_user).is_err());

    let mut bad_match_type = wire.clone();
    bad_match_type.match_type = proto::MatchType::Unspecified.into();
    assert!(UnifiedSearchQuery::try_from(bad_match_type).is_err());

    let mut bad_search_on = wire.clone();
    bad_search_on.search_on = proto::SearchOn::Unspecified.into();
    assert!(UnifiedSearchQuery::try_from(bad_search_on).is_err());

    let mut bad_scope = wire.clone();
    bad_scope.calendar_event_scope = proto::CalendarEventSearchScope::Unspecified.into();
    assert!(UnifiedSearchQuery::try_from(bad_scope).is_err());

    let mut bad_term_matching = wire.clone();
    bad_term_matching.term_matching = proto::TermMatching::Unspecified.into();
    assert!(UnifiedSearchQuery::try_from(bad_term_matching).is_err());

    let mut bad_zone = wire.clone();
    bad_zone.filters.as_mut().unwrap().property_filters[0]
        .date_range
        .as_mut()
        .unwrap()
        .whole_days_in = Some("bad zone!".into());
    assert!(UnifiedSearchQuery::try_from(bad_zone).is_err());

    let mut bad_shared = wire;
    bad_shared
        .filters
        .as_mut()
        .unwrap()
        .email_filters
        .as_mut()
        .unwrap()
        .shared = proto::SharedEmailFilter::Unspecified.into();
    assert!(UnifiedSearchQuery::try_from(bad_shared).is_err());
}

#[test]
fn unified_search_response_round_trips_all_10_variants_and_refuses_invalid() {
    let response = UnifiedSearchResponse {
        results: all_ten_unified_items(),
        next_cursor: Some("cursor-2".into()),
        query_filters: Some(rich_entity_filters().email_filters),
    };
    let expected_json = serde_json::to_value(&response).unwrap();
    let wire = proto::SearchUnifiedResponse::from(response);
    let decoded = UnifiedSearchResponse::try_from(wire).unwrap();
    assert_eq!(serde_json::to_value(&decoded).unwrap(), expected_json);

    // Refusal: empty oneof item.
    assert!(
        UnifiedSearchResponseItem::try_from(proto::UnifiedSearchResponseItem { item: None })
            .is_err()
    );
    // Refusal: invalid all-day date string.
    let bad_date = proto::CalendarEventSearchTime {
        kind: Some(proto::calendar_event_search_time::Kind::AllDay(
            proto::CalendarEventAllDayTime {
                start_date: "not-a-date".into(),
                end_date: "2026-12-11".into(),
            },
        )),
    };
    assert!(CalendarEventSearchTime::try_from(bad_date).is_err());
    // Refusal: inverted property date range.
    let bad_range = proto::PropertyValue {
        value: Some(proto::property_value::Value::DateRangeValue(
            proto::PropertyDateRangeValue {
                start: Some(macro_rpc::convert::timestamp(ts(1_700_000_500))),
                end: Some(macro_rpc::convert::timestamp(ts(1_700_000_100))),
            },
        )),
    };
    assert!(PropertyValue::try_from(bad_range).is_err());
}

#[test]
fn channel_name_search_round_trips_and_refuses_invalid() {
    let query = ChannelNameSearchQuery {
        acting_user: user_id(),
        request: ChannelNameSearchRequest {
            query: "engineering".into(),
            match_type: MatchType::Exact,
        },
        cursor: Some("cur".into()),
        page_size: 25,
    };
    let wire = proto::SearchChannelNamesRequest::from(query);
    let decoded = ChannelNameSearchQuery::try_from(wire.clone()).unwrap();
    assert_eq!(decoded.acting_user.as_ref(), "macro|user@example.com");
    assert_eq!(decoded.request.query, "engineering");
    assert_eq!(decoded.request.match_type, MatchType::Exact);
    assert_eq!(decoded.cursor.as_deref(), Some("cur"));
    assert_eq!(decoded.page_size, 25);

    let mut bad = wire;
    bad.match_type = proto::MatchType::Unspecified.into();
    assert!(ChannelNameSearchQuery::try_from(bad).is_err());
}

#[tokio::test]
async fn cleanup_rpcs_round_trip_and_map_domain_errors_for_authentication_service() {
    let (channel, backend) = connect(Some(AUTH_PEER)).await;
    let client = DocumentStorageRpcClient::over_channel(channel);

    client.delete_user_items(&user_id()).await.unwrap();

    client
        .purge_owned_entity(OwnedEntityPurge {
            kind: OwnedEntityKind::Document,
            entity_id: ID_1,
            owner: Owner::Team(ID_2),
        })
        .await
        .unwrap();

    let owned_elsewhere = client
        .purge_owned_entity(OwnedEntityPurge {
            kind: OwnedEntityKind::Document,
            entity_id: ID_2,
            owner: Owner::Team(ID_2),
        })
        .await
        .unwrap_err();
    assert!(matches!(
        owned_elsewhere,
        RpcError::Service {
            code: ErrorCode::OwnedElsewhere,
            ..
        }
    ));

    client.delete_team_passwords(ID_1).await.unwrap();

    let vault_busy = client.delete_team_passwords(ID_2).await.unwrap_err();
    assert!(matches!(
        vault_busy,
        RpcError::Service {
            code: ErrorCode::VaultBusy,
            ..
        }
    ));

    let vault_unavailable = client.delete_team_passwords(ID_3).await.unwrap_err();
    assert!(matches!(
        vault_unavailable,
        RpcError::Service {
            code: ErrorCode::VaultUnavailable,
            ..
        }
    ));

    let guide = client
        .initialize_starter_docs(&user_id(), ID_2)
        .await
        .unwrap();
    assert_eq!(
        guide,
        Some(StarterGuide {
            document_id: ID_1,
            document_name: "Macro how to guide".into(),
        })
    );
    assert_eq!(backend.cleanup_calls.load(Ordering::SeqCst), 7);
    assert_eq!(*backend.starter_doc_id_seeds.lock().unwrap(), vec![ID_2]);
}

/// A caller from before `id_seed` still gets starter documents, each call
/// under a fresh random seed; a malformed seed is refused.
#[tokio::test]
async fn starter_docs_without_an_id_seed_get_a_fresh_one() {
    let (channel, backend) = connect(Some(AUTH_PEER)).await;
    let mut raw = proto::cleanup_client::CleanupClient::new(channel);
    let request = |id_seed: Option<&str>| proto::InitializeStarterDocsRequest {
        acting_user: Some(proto::MacroUser {
            id: "macro|user@example.com".into(),
        }),
        id_seed: id_seed.map(str::to_owned),
    };

    for _ in 0..2 {
        raw.initialize_starter_docs(request(None)).await.unwrap();
    }
    let malformed = raw
        .initialize_starter_docs(request(Some("not-a-uuid")))
        .await
        .unwrap_err();

    assert_eq!(malformed.code(), tonic::Code::InvalidArgument);
    let seeds = backend.starter_doc_id_seeds.lock().unwrap().clone();
    assert_eq!(seeds.len(), 2);
    assert_ne!(seeds[0], seeds[1]);
    assert!(seeds.iter().all(|seed| seed.get_version_num() == 4));
}

#[tokio::test]
async fn search_rpcs_round_trip_all_variants_and_map_domain_errors_for_agent_harness() {
    let (channel, backend) = connect(Some(HARNESS_PEER)).await;
    let client = DocumentStorageRpcClient::over_channel(channel);

    let response = client
        .search_unified(UnifiedSearchQuery {
            acting_user: user_id(),
            request: UnifiedSearchRequest {
                query: "roadmap".into(),
                match_type: MatchType::Partial,
                filters: rich_entity_filters(),
                search_on: SearchOn::NameContent,
                include_crm: true,
                calendar_event_scope: CalendarEventSearchScope::Own,
                term_matching: TermMatching::All,
                collapse: Some(false),
                time_zone: Some("UTC".into()),
            },
            cursor: None,
            page_size: 50,
        })
        .await
        .unwrap();
    assert_eq!(response.results.len(), 10);
    assert_eq!(response.next_cursor.as_deref(), Some("cursor-next"));
    assert!(response.query_filters.is_some());

    let busy = client
        .search_unified(UnifiedSearchQuery {
            acting_user: user_id(),
            request: UnifiedSearchRequest {
                query: "busy".into(),
                match_type: MatchType::Partial,
                filters: EntityFilters::default(),
                search_on: SearchOn::Content,
                include_crm: false,
                calendar_event_scope: CalendarEventSearchScope::Own,
                term_matching: TermMatching::All,
                collapse: None,
                time_zone: None,
            },
            cursor: None,
            page_size: 10,
        })
        .await
        .unwrap_err();
    assert!(matches!(
        busy,
        RpcError::Service {
            code: ErrorCode::SearchBusy,
            ..
        }
    ));

    let invalid_req = client
        .search_unified(UnifiedSearchQuery {
            acting_user: user_id(),
            request: UnifiedSearchRequest {
                query: String::new(),
                match_type: MatchType::Partial,
                filters: EntityFilters::default(),
                search_on: SearchOn::Content,
                include_crm: false,
                calendar_event_scope: CalendarEventSearchScope::Own,
                term_matching: TermMatching::All,
                collapse: None,
                time_zone: None,
            },
            cursor: None,
            page_size: 10,
        })
        .await
        .unwrap_err();
    assert!(matches!(
        invalid_req,
        RpcError::Service {
            code: ErrorCode::InvalidRequest,
            ..
        }
    ));

    let channels = client
        .search_channel_names(ChannelNameSearchQuery {
            acting_user: user_id(),
            request: ChannelNameSearchRequest {
                query: "engineering".into(),
                match_type: MatchType::Exact,
            },
            cursor: None,
            page_size: 25,
        })
        .await
        .unwrap();
    assert_eq!(channels.results.len(), 1);
    assert_eq!(channels.results[0].channel_id, ID_1);
    assert_eq!(channels.next_cursor.as_deref(), Some("chan-cursor"));
    assert_eq!(backend.search_calls.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn unauthorized_spiffe_peers_are_denied_before_handlers_run() {
    // agent-harness-service is denied on every Cleanup RPC.
    let (harness_channel, backend) = connect(Some(HARNESS_PEER)).await;
    let harness_client = DocumentStorageRpcClient::over_channel(harness_channel);
    for err in [
        harness_client
            .delete_user_items(&user_id())
            .await
            .unwrap_err(),
        harness_client
            .purge_owned_entity(OwnedEntityPurge {
                kind: OwnedEntityKind::Document,
                entity_id: ID_1,
                owner: Owner::Team(ID_2),
            })
            .await
            .unwrap_err(),
        harness_client
            .delete_team_passwords(ID_1)
            .await
            .unwrap_err(),
        harness_client
            .initialize_starter_docs(&user_id(), ID_2)
            .await
            .unwrap_err(),
    ] {
        assert!(
            matches!(
                err,
                RpcError::Status {
                    code: tonic::Code::PermissionDenied,
                    ..
                }
            ),
            "expected bare PermissionDenied status, got {err:?}"
        );
    }
    assert_eq!(backend.cleanup_calls.load(Ordering::SeqCst), 0);

    // authentication-service is denied on every Search RPC.
    let (auth_channel, backend) = connect(Some(AUTH_PEER)).await;
    let auth_client = DocumentStorageRpcClient::over_channel(auth_channel);
    let search_err = auth_client
        .search_unified(UnifiedSearchQuery {
            acting_user: user_id(),
            request: UnifiedSearchRequest {
                query: "roadmap".into(),
                match_type: MatchType::Partial,
                filters: EntityFilters::default(),
                search_on: SearchOn::Content,
                include_crm: false,
                calendar_event_scope: CalendarEventSearchScope::Own,
                term_matching: TermMatching::All,
                collapse: None,
                time_zone: None,
            },
            cursor: None,
            page_size: 10,
        })
        .await
        .unwrap_err();
    assert!(matches!(
        search_err,
        RpcError::Status {
            code: tonic::Code::PermissionDenied,
            ..
        }
    ));
    let chan_err = auth_client
        .search_channel_names(ChannelNameSearchQuery {
            acting_user: user_id(),
            request: ChannelNameSearchRequest {
                query: "engineering".into(),
                match_type: MatchType::Exact,
            },
            cursor: None,
            page_size: 10,
        })
        .await
        .unwrap_err();
    assert!(matches!(
        chan_err,
        RpcError::Status {
            code: tonic::Code::PermissionDenied,
            ..
        }
    ));
    assert_eq!(backend.search_calls.load(Ordering::SeqCst), 0);

    // Unknown and missing peers are denied on both services.
    for peer in [Some(EMAIL_PEER), None] {
        let (channel, backend) = connect(peer).await;
        let client = DocumentStorageRpcClient::over_channel(channel);
        assert!(matches!(
            client.delete_team_passwords(ID_1).await.unwrap_err(),
            RpcError::Status {
                code: tonic::Code::PermissionDenied,
                ..
            }
        ));
        assert!(matches!(
            client
                .search_channel_names(ChannelNameSearchQuery {
                    acting_user: user_id(),
                    request: ChannelNameSearchRequest {
                        query: "engineering".into(),
                        match_type: MatchType::Exact,
                    },
                    cursor: None,
                    page_size: 10,
                })
                .await
                .unwrap_err(),
            RpcError::Status {
                code: tonic::Code::PermissionDenied,
                ..
            }
        ));
        assert_eq!(backend.cleanup_calls.load(Ordering::SeqCst), 0);
        assert_eq!(backend.search_calls.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn search_busy_is_read_from_either_transport() {
    let boxed = |error: Box<dyn std::error::Error + Send + Sync + 'static>| error;
    assert!(is_search_busy(&boxed(Box::new(ErrorResponse::new(
        ErrorCode::SearchBusy,
        "name search ran out of time",
    )))));
    assert!(is_search_busy(&boxed(Box::new(DssRpcError::Service {
        code: ErrorCode::SearchBusy,
        message: "name search ran out of time".into(),
    }))));

    assert!(!is_search_busy(&boxed(Box::new(ErrorResponse::new(
        ErrorCode::Internal,
        "internal search failed",
    )))));
    assert!(!is_search_busy(&boxed(Box::new(
        DssRpcError::DeadlineExceeded
    ))));
    assert!(!is_search_busy(&boxed(Box::new(std::io::Error::other(
        "not a search error"
    )))));
}
