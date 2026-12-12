//! Browser-compatible GraphQL Soup filter input materialization.
//!
//! This crate owns the GraphQL variables shape and conversion into the
//! authoritative `item_filters` AST without depending on Axum or a GraphQL
//! server adapter crate. The input types are public so a server-side caller
//! that sends Soup filters as variables (the streamed sync's lane catalog)
//! builds them typed: each expression family has `and`, `or`, `!` and
//! `From<literal>`, and the filter structs implement `Default`. They
//! serialize an absent option as an explicit null. GraphQL reads that null
//! as absent for these fields (none has a default value), but it is not what
//! a GraphQL client sends, so a caller whose variables must match a client's
//! (the lane catalog, whose pages echo their variables) drops the nulls.
#![deny(missing_docs)]

use std::{str::FromStr, sync::Arc};

#[cfg(feature = "server")]
use async_graphql::ID;
#[cfg(feature = "server")]
use graphql_common::GraphqlPropertyEntityType;
#[cfg(not(feature = "server"))]
type ID = String;
use chrono::{DateTime, Utc};
use document_sub_type::DocumentSubType;
use filter_ast::Expr;
use item_filters::{
    CallStatus, SharedEmailFilter,
    ast::{
        CrmScope, EmailFilterAst, EntityFilterAst,
        agent_session::{AgentSessionLiteral, AgentSessionSource, AgentSessionVisibility},
        calendar_event::CalendarEventLiteral,
        call::CallLiteral,
        channel::{ChannelLiteral, ChannelThreadLiteral, ChannelTypeFilter},
        chat::{ChatLiteral, ChatRole},
        crm_association::CrmAssociation,
        crm_company::CrmCompanyLiteral,
        crm_contact::CrmContactLiteral,
        database::DatabaseLiteral,
        database_row::DatabaseRowLiteral,
        date::DateLiteral,
        document::DocumentLiteral,
        email::{AttachmentKind, Email, EmailLiteral, SubjectQuery},
        foreign_entity::ForeignEntityLiteral,
        form::FormLiteral,
        github_pull_request::{
            GithubPullRequestLiteral, GithubPullRequestReviewStatus, GithubPullRequestState,
        },
        initiative::InitiativeLiteral,
        project::ProjectLiteral,
        properties::{
            EntityRefId, OptionGroup, PropertiesLiteral, PropertyEntityType, PropertyMatchValue,
        },
        share_source::ShareSource,
    },
};
use macro_user_id::{cowlike::CowLike, email::EmailStr, user_id::MacroUserIdStr};
use model_file_type::FileType;
use model_owner::Owner;
use notification_state::graphql::GraphqlNotificationState;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

mod reminder;
#[cfg(test)]
mod test;

pub use reminder::{GraphqlReminderBinaryExpr, GraphqlReminderExpr, GraphqlReminderLiteral};

/// Maximum accepted GraphQL filter expression depth.
pub const MAX_FILTER_DEPTH: usize = 64;
/// Maximum accepted JSON values in one GraphQL filter input.
/// JSON literal/Boolean wrappers need more nodes than the resulting expression:
/// combined Files associations expand the finite file-type registry past 2,048
/// JSON values while staying inside the cache's 2,048-expression-node budget.
pub const MAX_FILTER_NODES: usize = 4_096;
/// Maximum bytes accepted in one string value.
pub const MAX_FILTER_STRING_BYTES: usize = 16 * 1_024;
/// Maximum aggregate bytes across string values.
pub const MAX_FILTER_VALUE_BYTES: usize = 256 * 1_024;

/// Failure to validate, deserialize, or materialize a GraphQL Soup filter.
#[derive(Debug, Error)]
pub enum MaterializeError {
    /// The variables value exceeds a configured ingress bound.
    #[error("GraphQL Soup filter exceeds ingress bounds: {0}")]
    Bounds(String),
    /// The variables value does not have the generated GraphQL input shape.
    #[error("invalid GraphQL Soup filter input: {0}")]
    Shape(#[from] serde_json::Error),
    /// A typed value failed GraphQL-specific domain validation.
    #[error("invalid GraphQL Soup filter value: {0}")]
    Conversion(String),
}

/// Validate and materialize the exact generated GraphQL `filters` variables value.
pub fn materialize_graphql_filter(value: Value) -> Result<EntityFilterAst, MaterializeError> {
    validate_json_bounds(&value).map_err(MaterializeError::Bounds)?;
    serde_json::from_value::<GraphqlEntityFilterAst>(value)?
        .into_ast_unchecked()
        .map_err(|error| MaterializeError::Conversion(error.to_string()))
}

/// Enforce cheap structural bounds before recursive deserialization or compilation.
fn validate_json_bounds(value: &Value) -> Result<(), String> {
    let mut stack = vec![(value, 1usize)];
    let mut nodes = 0usize;
    let mut value_bytes = 0usize;

    while let Some((value, depth)) = stack.pop() {
        if depth > MAX_FILTER_DEPTH {
            return Err(format!("depth exceeds {MAX_FILTER_DEPTH}"));
        }
        nodes += 1;
        if nodes > MAX_FILTER_NODES {
            return Err(format!("node count exceeds {MAX_FILTER_NODES}"));
        }

        match value {
            Value::String(value) => {
                let len = value.len();
                if len > MAX_FILTER_STRING_BYTES {
                    return Err(format!("string bytes exceed {MAX_FILTER_STRING_BYTES}"));
                }
                value_bytes = value_bytes.saturating_add(len);
                if value_bytes > MAX_FILTER_VALUE_BYTES {
                    return Err(format!(
                        "aggregate string bytes exceed {MAX_FILTER_VALUE_BYTES}"
                    ));
                }
            }
            Value::Array(values) => {
                stack.extend(values.iter().map(|value| (value, depth + 1)));
            }
            Value::Object(values) => {
                stack.extend(values.values().map(|value| (value, depth + 1)));
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    Ok(())
}

/// GraphQL-shape or materialization validation failure.
#[derive(Debug, Error)]
pub struct InputError(String);

impl InputError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for InputError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

type InputResult<T> = Result<T, InputError>;

/// Conversion from a GraphQL filter input tree into a domain filter expression.
trait IntoFilterExpr<T>: Sized {
    /// Convert the input into a filter expression.
    fn into_expr(self) -> InputResult<Expr<T>>;
}

/// Convert an optional GraphQL expression into the shared tree representation.
fn optional_tree<I, T>(input: Option<I>) -> InputResult<Option<Arc<Expr<T>>>>
where
    I: IntoFilterExpr<T>,
{
    input.map(|expr| expr.into_expr().map(Arc::new)).transpose()
}

/// Parse a GraphQL id as a UUID with a field-specific error.
fn parse_id(id: ID, field: &str) -> InputResult<Uuid> {
    let value = id.to_string();
    Uuid::parse_str(&value)
        .map_err(|err| InputError::new(format!("invalid {field} UUID `{value}`: {err}")))
}

/// Parse a Macro user id with a field-specific error.
fn parse_macro_user_id(value: String, field: &str) -> InputResult<MacroUserIdStr<'static>> {
    MacroUserIdStr::parse_from_str(&value)
        .map(CowLike::into_owned)
        .map_err(|err| InputError::new(format!("invalid {field} `{value}`: {err}")))
}

/// Parse an owner principal — a user, bot, or team — with a field-specific error.
fn parse_owner(value: String, field: &str) -> InputResult<Owner> {
    Owner::from_principal_str(&value)
        .map_err(|err| InputError::new(format!("invalid {field} `{value}`: {err}")))
}

/// Define the recursive GraphQL and serde expression shape for one literal family.
macro_rules! filter_expr_input {
    ($name:ident, $binary_name:ident, $literal:ty, $target:ty, $type_name:literal) => {
        #[doc = concat!("The two operands of a recursive `", $type_name, "` binary expression.")]
        #[cfg_attr(feature = "server", derive(async_graphql::InputObject))]
        #[derive(Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct $binary_name {
            /// Left expression.
            pub left: Box<$name>,
            /// Right expression.
            pub right: Box<$name>,
        }

        #[doc = concat!("A recursive `", $type_name, "` filter expression.")]
        #[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
        #[derive(Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum $name {
            /// Both expressions must match.
            And($binary_name),
            /// Either expression may match.
            Or($binary_name),
            /// Negate an expression.
            Not(Box<$name>),
            /// Match a literal.
            Literal($literal),
        }

        impl $name {
            /// Both `left` and `right` must match.
            pub fn and(left: Self, right: Self) -> Self {
                Self::And($binary_name {
                    left: Box::new(left),
                    right: Box::new(right),
                })
            }

            /// Either `left` or `right` may match.
            pub fn or(left: Self, right: Self) -> Self {
                Self::Or($binary_name {
                    left: Box::new(left),
                    right: Box::new(right),
                })
            }
        }

        /// The negated expression.
        impl std::ops::Not for $name {
            type Output = Self;

            fn not(self) -> Self {
                Self::Not(Box::new(self))
            }
        }

        impl From<$literal> for $name {
            fn from(literal: $literal) -> Self {
                Self::Literal(literal)
            }
        }

        impl IntoFilterExpr<$target> for $name {
            fn into_expr(self) -> InputResult<Expr<$target>> {
                match self {
                    Self::And(exprs) => {
                        Ok(Expr::and(exprs.left.into_expr()?, exprs.right.into_expr()?))
                    }
                    Self::Or(exprs) => {
                        Ok(Expr::or(exprs.left.into_expr()?, exprs.right.into_expr()?))
                    }
                    Self::Not(expr) => expr.into_expr().map(Expr::is_not),
                    Self::Literal(literal) => literal.into_expr(),
                }
            }
        }
    };
}

filter_expr_input!(
    GraphqlFilterPropertiesExpr,
    GraphqlFilterPropertiesBinaryExpr,
    GraphqlFilterPropertiesLiteral,
    PropertiesLiteral,
    "PropertiesFilterExpr"
);

/// GraphQL input for matching a property value on an entity.
#[cfg_attr(feature = "server", derive(async_graphql::InputObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphqlFilterPropertiesLiteral {
    /// Property definition id to match.
    pub property_definition_id: ID,
    /// Optional entity type scope for the property match.
    pub entity_type: Option<GraphqlPropertyEntityType>,
    /// Value to compare against the property.
    pub value: GraphqlFilterPropertyMatchValue,
}

impl GraphqlFilterPropertiesLiteral {
    /// Convert this input into the domain literal.
    fn into_literal(self) -> InputResult<PropertiesLiteral> {
        Ok(PropertiesLiteral {
            property_definition_id: parse_id(self.property_definition_id, "propertyDefinitionId")?,
            entity_type: self
                .entity_type
                .map(PropertyEntityType::try_from)
                .transpose()
                .map_err(|entity_type| {
                    InputError::new(format!("unsupported entityType {entity_type:?}"))
                })?,
            value: self.value.into_ast()?,
        })
    }
}

impl IntoFilterExpr<PropertiesLiteral> for GraphqlFilterPropertiesLiteral {
    fn into_expr(self) -> InputResult<Expr<PropertiesLiteral>> {
        self.into_literal().map(Expr::val)
    }
}

/// GraphQL input value used when matching a property.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlFilterPropertyMatchValue {
    /// Select option id to match.
    SelectOption(ID),
    /// Entity reference id to match.
    EntityRef(ID),
    /// Match a DATE property in a UTC range.
    DateRange(GraphqlPropertyDateRange),
    /// Match a select value whose option is in this group, in any catalog:
    /// a Status group such as `completed` or `canceled`.
    OptionGroup(String),
}

/// Explicit UTC bounds for a DATE property.
#[cfg_attr(feature = "server", derive(async_graphql::InputObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphqlPropertyDateRange {
    /// Inclusive UTC start, or no lower bound.
    pub start: Option<String>,
    /// Exclusive UTC end, or no upper bound.
    pub end: Option<String>,
}

impl GraphqlFilterPropertyMatchValue {
    /// Convert this input into the domain representation.
    fn into_ast(self) -> InputResult<PropertyMatchValue> {
        Ok(match self {
            Self::SelectOption(id) => {
                PropertyMatchValue::SelectOption(parse_id(id, "selectOption")?)
            }
            Self::EntityRef(value) => PropertyMatchValue::EntityRef(
                EntityRefId::new(value.to_string())
                    .map_err(|err| InputError::new(format!("invalid entityRef: {err}")))?,
            ),
            Self::DateRange(range) => {
                PropertyMatchValue::DateRange(item_filters::ast::properties::DateRange {
                    start: range
                        .start
                        .as_deref()
                        .map(chrono::DateTime::parse_from_rfc3339)
                        .transpose()
                        .map_err(|err| InputError::new(format!("invalid dateRange.start: {err}")))?
                        .map(|value| value.with_timezone(&Utc)),
                    end: range
                        .end
                        .as_deref()
                        .map(chrono::DateTime::parse_from_rfc3339)
                        .transpose()
                        .map_err(|err| InputError::new(format!("invalid dateRange.end: {err}")))?
                        .map(|value| value.with_timezone(&Utc)),
                    whole_days_in: None,
                })
            }
            Self::OptionGroup(group) => PropertyMatchValue::OptionGroup(
                OptionGroup::new(group)
                    .map_err(|err| InputError::new(format!("invalid optionGroup: {err}")))?,
            ),
        })
    }
}

/// An entity type supported by property filters in browser-only materialization.
#[cfg(not(feature = "server"))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlPropertyEntityType {
    /// Calendar event entity.
    CalendarEvent,
    /// Call record entity.
    CallRecord,
    /// Channel entity.
    Channel,
    /// Chat entity.
    Chat,
    /// Company entity.
    Company,
    /// Database row entity.
    DatabaseRow,
    /// CRM contact entity.
    Contact,
    /// Document entity.
    Document,
    /// Initiative entity.
    Initiative,
    /// Project entity.
    Project,
    /// Task entity.
    Task,
    /// Thread entity.
    Thread,
    /// User entity.
    User,
}

#[cfg(not(feature = "server"))]
impl TryFrom<GraphqlPropertyEntityType> for PropertyEntityType {
    type Error = GraphqlPropertyEntityType;

    fn try_from(value: GraphqlPropertyEntityType) -> Result<Self, Self::Error> {
        Ok(match value {
            GraphqlPropertyEntityType::CalendarEvent => Self::CalendarEvent,
            GraphqlPropertyEntityType::CallRecord => Self::CallRecord,
            GraphqlPropertyEntityType::Channel => Self::Channel,
            GraphqlPropertyEntityType::Chat => Self::Chat,
            GraphqlPropertyEntityType::Company => Self::Company,
            GraphqlPropertyEntityType::DatabaseRow => Self::DatabaseRow,
            GraphqlPropertyEntityType::Document => Self::Document,
            GraphqlPropertyEntityType::Project => Self::Project,
            GraphqlPropertyEntityType::Task => Self::Task,
            GraphqlPropertyEntityType::Thread => Self::Thread,
            GraphqlPropertyEntityType::User => Self::User,
            GraphqlPropertyEntityType::Initiative => Self::Initiative,
            other @ GraphqlPropertyEntityType::Contact => {
                return Err(other);
            }
        })
    }
}

/// GraphQL input representing the email view.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlEmailView {
    /// The inbox option.
    Inbox,
    /// The drafts option.
    Drafts,
    /// The sent option.
    Sent,
    /// The all option.
    All,
    /// The starred option.
    Starred,
    /// The important option.
    Important,
    /// The other option.
    Other,
    /// Threads with a message in the spam folder. Date sorts use their newest
    /// spam message.
    Spam,
    /// Threads with a message in the trash folder. Date sorts use their newest
    /// trashed message.
    Trash,
}

/// GraphQL representation of Soup timestamp, notification, and selected-property sorts.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlSimpleSortMethod {
    /// Sort by most recently viewed.
    ViewedAt,
    /// Sort by creation timestamp.
    CreatedAt,
    /// Sort by update timestamp.
    UpdatedAt,
    /// Sort by viewed timestamp, falling back to updated timestamp.
    ViewedUpdated,
    /// Only entities the caller holds a live notification for, most recently
    /// notified first. Descending `soup` only; not supported by `groupSoup`.
    NotifiedAt,
    /// Only entities the caller has changed, most recently changed first, from
    /// the caller's own activity log. Descending `soup` only; not supported by
    /// `groupSoup`. Email and channel filters are rejected: the touched
    /// candidate query cannot apply them.
    TouchedByMe,
    /// Sort by the selected property key, missing last, then newest update and ID.
    /// Missing definitions and unsupported types use update-time ordering.
    /// Email, channels, calls, companies, and agent sessions never appear.
    Property,
    /// Sort by the item's own name, case-insensitively in ICU root collation
    /// order, unnamed last, then newest update and ID. Database rows have no
    /// name here and sort last. Omits the same sources `PROPERTY` does.
    Name,
}

/// GraphQL input mirroring `item_filters::ast::EntityFilterAst`.
#[cfg_attr(feature = "server", derive(async_graphql::InputObject))]
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GraphqlEntityFilterAst {
    /// Restrict results to the authenticated viewer's favorites when true.
    pub favorites_only: Option<bool>,
    /// Restrict every entity type to items associated with this CRM record,
    /// or to activity across visible CRM-enabled teams.
    /// Requires an expanded query sorted by a timestamp or selected property.
    pub crm_association: Option<GraphqlCrmAssociation>,
    /// The calendar event filter to apply.
    pub calendar_event_filter: Option<GraphqlCalendarEventExpr>,
    /// The document filter to apply.
    pub document_filter: Option<GraphqlDocumentExpr>,
    /// The project filter to apply.
    pub project_filter: Option<GraphqlProjectExpr>,
    /// The chat filter to apply.
    pub chat_filter: Option<GraphqlChatExpr>,
    /// The email filter to apply.
    pub email_filter: Option<GraphqlEmailFilterAst>,
    /// The channel filter to apply.
    pub channel_filter: Option<GraphqlChannelExpr>,
    /// The channel thread filter to apply.
    pub channel_thread_filter: Option<GraphqlChannelThreadExpr>,
    /// The call filter to apply.
    pub call_filter: Option<GraphqlCallExpr>,
    /// The crm company filter to apply.
    pub crm_company_filter: Option<GraphqlCrmCompanyExpr>,
    /// Opt-in CRM contact filters, applied before contacts are collapsed by
    /// normalized email address.
    pub crm_contact_filter: Option<GraphqlCrmContactExpr>,
    /// The foreign entity filter to apply.
    pub foreign_entity_filter: Option<GraphqlForeignEntityExpr>,
    /// The GitHub pull request filter to apply, on top of the foreign entity filter.
    pub github_pull_request_filter: Option<GraphqlGithubPullRequestExpr>,
    /// Ignored: Soup no longer returns reminders.
    #[cfg_attr(
        feature = "server",
        graphql(
            deprecation = "Soup no longer returns reminders (#7536). Remove after 2026-11-30."
        )
    )]
    pub reminder_filter: Option<GraphqlReminderExpr>,
    /// The agent session filter to apply.
    pub agent_session_filter: Option<GraphqlAgentSessionExpr>,
    /// The initiative filter to apply. Initiatives are opt-in.
    pub initiative_filter: Option<GraphqlInitiativeExpr>,
    /// The database row filter to apply. Rows are opt-in: name a table.
    pub database_row_filter: Option<GraphqlDatabaseRowExpr>,
    /// The database filter to apply. Databases are opt-in. Grouped requests
    /// list them only when this filter names them by id or folder.
    pub database_filter: Option<GraphqlDatabaseExpr>,
    /// The form filter to apply. Forms are opt-in. Grouped requests list
    /// them only when this filter names them by id or folder.
    pub form_filter: Option<GraphqlFormExpr>,
    /// The properties filter to apply.
    pub properties_filter: Option<GraphqlFilterPropertiesExpr>,
}

impl GraphqlEntityFilterAst {
    /// Convert this value into the ast representation.
    pub fn into_ast(self) -> InputResult<EntityFilterAst> {
        let value = serde_json::to_value(&self).map_err(|error| {
            InputError::new(format!("failed to validate GraphQL filter input: {error}"))
        })?;
        validate_json_bounds(&value).map_err(InputError::new)?;
        self.into_ast_unchecked()
    }

    /// Convert an input whose serialized representation already passed ingress bounds.
    fn into_ast_unchecked(self) -> InputResult<EntityFilterAst> {
        Ok(EntityFilterAst {
            favorites_only: self.favorites_only,
            crm_association: self
                .crm_association
                .map(GraphqlCrmAssociation::into_ast)
                .transpose()?,
            calendar_event_filter: optional_tree(self.calendar_event_filter)?,
            document_filter: optional_tree(self.document_filter)?,
            project_filter: optional_tree(self.project_filter)?,
            chat_filter: optional_tree(self.chat_filter)?,
            email_filter: self
                .email_filter
                .map(GraphqlEmailFilterAst::into_ast)
                .transpose()?
                .unwrap_or_default(),
            channel_filter: optional_tree(self.channel_filter)?,
            channel_thread_filter: optional_tree(self.channel_thread_filter)?,
            call_filter: optional_tree(self.call_filter)?,
            crm_company_filter: optional_tree(self.crm_company_filter)?,
            crm_contact_filter: optional_tree(self.crm_contact_filter)?,
            foreign_entity_filter: optional_tree(self.foreign_entity_filter)?,
            github_pull_request_filter: optional_tree(self.github_pull_request_filter)?,
            agent_session_filter: optional_tree(self.agent_session_filter)?,
            properties_filter: optional_tree(self.properties_filter)?,
            initiative_filter: optional_tree(self.initiative_filter)?,
            database_row_filter: optional_tree(self.database_row_filter)?,
            database_filter: optional_tree(self.database_filter)?,
            form_filter: optional_tree(self.form_filter)?,
        })
    }
}

filter_expr_input!(
    GraphqlCalendarEventExpr,
    GraphqlCalendarEventBinaryExpr,
    GraphqlCalendarEventLiteral,
    CalendarEventLiteral,
    "CalendarEventFilterExpr"
);
filter_expr_input!(
    GraphqlDocumentExpr,
    GraphqlDocumentBinaryExpr,
    GraphqlDocumentLiteral,
    DocumentLiteral,
    "DocumentFilterExpr"
);

/// GraphQL input representing a calendar event literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlCalendarEventLiteral {
    /// Canonical event id.
    Id(ID),
    /// Event status.
    Status(String),
    /// Master start must be before this RFC3339 instant.
    StartsBefore(String),
    /// Master end must be after this RFC3339 instant.
    EndsAfter(String),
    /// Attendee email.
    Attendee(String),
    /// Organizer email.
    Organizer(String),
    /// Exact notification state for the requester.
    NotificationState(GraphqlNotificationState),
}

impl IntoFilterExpr<CalendarEventLiteral> for GraphqlCalendarEventLiteral {
    fn into_expr(self) -> InputResult<Expr<CalendarEventLiteral>> {
        let parse_date = |value: String| {
            DateTime::parse_from_rfc3339(&value)
                .map(|date| date.with_timezone(&Utc))
                .map_err(|error| {
                    InputError::new(format!("invalid RFC3339 calendar date `{value}`: {error}"))
                })
        };
        Ok(Expr::val(match self {
            Self::Id(id) => CalendarEventLiteral::Id(parse_id(id, "id")?),
            Self::Status(status) => CalendarEventLiteral::Status(status.to_ascii_lowercase()),
            Self::StartsBefore(value) => CalendarEventLiteral::StartsBefore(parse_date(value)?),
            Self::EndsAfter(value) => CalendarEventLiteral::EndsAfter(parse_date(value)?),
            Self::Attendee(email) => CalendarEventLiteral::Attendee(email.to_ascii_lowercase()),
            Self::Organizer(email) => CalendarEventLiteral::Organizer(email.to_ascii_lowercase()),
            Self::NotificationState(state) => CalendarEventLiteral::NotificationState(state.into()),
        }))
    }
}
filter_expr_input!(
    GraphqlProjectExpr,
    GraphqlProjectBinaryExpr,
    GraphqlProjectLiteral,
    ProjectLiteral,
    "ProjectFilterExpr"
);
filter_expr_input!(
    GraphqlChatExpr,
    GraphqlChatBinaryExpr,
    GraphqlChatLiteral,
    ChatLiteral,
    "ChatFilterExpr"
);
filter_expr_input!(
    GraphqlEmailExpr,
    GraphqlEmailBinaryExpr,
    GraphqlEmailLiteral,
    EmailLiteral,
    "EmailFilterExpr"
);
filter_expr_input!(
    GraphqlChannelExpr,
    GraphqlChannelBinaryExpr,
    GraphqlChannelLiteral,
    ChannelLiteral,
    "ChannelFilterExpr"
);
filter_expr_input!(
    GraphqlChannelThreadExpr,
    GraphqlChannelThreadBinaryExpr,
    GraphqlChannelThreadLiteral,
    ChannelThreadLiteral,
    "ChannelThreadFilterExpr"
);
filter_expr_input!(
    GraphqlCallExpr,
    GraphqlCallBinaryExpr,
    GraphqlCallLiteral,
    CallLiteral,
    "CallFilterExpr"
);
filter_expr_input!(
    GraphqlCrmContactExpr,
    GraphqlCrmContactBinaryExpr,
    GraphqlCrmContactLiteral,
    CrmContactLiteral,
    "CrmContactFilterExpr"
);
filter_expr_input!(
    GraphqlCrmCompanyExpr,
    GraphqlCrmCompanyBinaryExpr,
    GraphqlCrmCompanyLiteral,
    CrmCompanyLiteral,
    "CrmCompanyFilterExpr"
);
filter_expr_input!(
    GraphqlForeignEntityExpr,
    GraphqlForeignEntityBinaryExpr,
    GraphqlForeignEntityLiteral,
    ForeignEntityLiteral,
    "ForeignEntityFilterExpr"
);
filter_expr_input!(
    GraphqlGithubPullRequestExpr,
    GraphqlGithubPullRequestBinaryExpr,
    GraphqlGithubPullRequestLiteral,
    GithubPullRequestLiteral,
    "GithubPullRequestFilterExpr"
);
filter_expr_input!(
    GraphqlAgentSessionExpr,
    GraphqlAgentSessionBinaryExpr,
    GraphqlAgentSessionLiteral,
    AgentSessionLiteral,
    "AgentSessionFilterExpr"
);
/// GraphQL input representing the email filter ast.
#[cfg_attr(feature = "server", derive(async_graphql::InputObject))]
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphqlEmailFilterAst {
    /// The tree.
    pub tree: Option<GraphqlEmailExpr>,
    /// The crm scope.
    pub crm_scope: Option<GraphqlCrmScope>,
}

impl GraphqlEmailFilterAst {
    /// Convert this value into the ast representation.
    fn into_ast(self) -> InputResult<EmailFilterAst> {
        Ok(EmailFilterAst {
            tree: optional_tree(self.tree)?,
            crm_scope: self.crm_scope.map(GraphqlCrmScope::into_ast).transpose()?,
        })
    }
}

/// GraphQL input representing the crm scope.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlCrmScope {
    /// The domains option.
    Domains(Vec<String>),
    /// The addresses option.
    Addresses(Vec<String>),
}

impl GraphqlCrmScope {
    /// Convert this value into the ast representation, validated and
    /// lowercased as the typed REST filters do.
    fn into_ast(self) -> InputResult<CrmScope> {
        let (domains, addresses) = match self {
            Self::Domains(domains) if domains.is_empty() => {
                return Err(InputError::new("CrmScope.domains cannot be empty"));
            }
            Self::Addresses(addresses) if addresses.is_empty() => {
                return Err(InputError::new("CrmScope.addresses cannot be empty"));
            }
            Self::Domains(domains) => (domains, Vec::new()),
            Self::Addresses(addresses) => (Vec::new(), addresses),
        };
        item_filters::ast::email::expand_crm_scope(domains, addresses)
            .map_err(|error| InputError::new(format!("CrmScope: {error}")))?
            .map(|(_, scope)| scope)
            .ok_or_else(|| InputError::new("CrmScope cannot be empty"))
    }
}

/// GraphQL input representing the date literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlDateLiteral {
    /// The gt option.
    Gt(String),
    /// The lt option.
    Lt(String),
    /// The gte option.
    Gte(String),
    /// The lte option.
    Lte(String),
}

impl GraphqlDateLiteral {
    /// Parse an email address from a GraphQL string value.
    fn parse(value: String) -> InputResult<DateTime<Utc>> {
        DateTime::parse_from_rfc3339(&value)
            .map(|dt| dt.with_timezone(&Utc))
            .map_err(|err| InputError::new(format!("invalid RFC3339 date `{value}`: {err}")))
    }

    /// Convert this value into the ast representation.
    fn into_ast(self) -> InputResult<DateLiteral> {
        Ok(match self {
            Self::Gt(value) => DateLiteral::GreaterThan(Self::parse(value)?),
            Self::Lt(value) => DateLiteral::LessThan(Self::parse(value)?),
            Self::Gte(value) => DateLiteral::GreaterThanOrEqual(Self::parse(value)?),
            Self::Lte(value) => DateLiteral::LessThanOrEqual(Self::parse(value)?),
        })
    }
}

/// GraphQL input representing the document literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlDocumentLiteral {
    /// The file type option.
    FileType(String),
    /// The id option.
    Id(ID),
    /// The project id option.
    ProjectId(ID),
    /// The owner principal option — a user (`macro|<email>`), a bot
    /// (`bot|<uuid>`), or a team (a bare hyphenated uuid).
    Owner(String),
    /// The importance option.
    Importance(bool),
    /// Exact notification state for the requester.
    NotificationState(GraphqlNotificationState),
    /// The include cbm atm nc option.
    IncludeCbmAtmNc(bool),
    /// The sub type option.
    SubType(GraphqlDocumentSubType),
    /// The file assoc option.
    FileAssoc(String),
    /// The is email attachment option.
    IsEmailAttachment(bool),
    /// The created at option.
    CreatedAt(GraphqlDateLiteral),
    /// The updated at option.
    UpdatedAt(GraphqlDateLiteral),
    /// An entity-property condition on the document or task.
    Property(GraphqlFilterPropertiesLiteral),
    /// Uploaded from an email attachment sent by, or to, a matching address.
    EmailAttachmentParticipant(GraphqlEmailValue),
    /// Associated with a CRM record through its Companies or Contacts
    /// property or a reference to the record; a task also through a custom
    /// entity property that names the record. Requires an expanded query
    /// sorted by a timestamp or task due date.
    CrmAssociated(GraphqlCrmAssociation),
    /// Case-insensitive substring of the document name.
    NameContains(String),
    /// Viewer-relative share provenance (direct user/mention/DM vs team/channel).
    ShareSource(GraphqlShareSource),
}

/// GraphQL input representing viewer-relative share provenance filtering.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlShareSource {
    /// Shared directly with the viewer (direct person share, `@mention`, or DM).
    Direct,
    /// Shared through a team or non-DM channel, and not also shared directly.
    TeamOrChannel,
}

impl GraphqlShareSource {
    /// Convert this GraphQL share source into the domain filter value.
    fn into_model(self) -> ShareSource {
        match self {
            Self::Direct => ShareSource::Direct,
            Self::TeamOrChannel => ShareSource::TeamOrChannel,
        }
    }
}

/// GraphQL input naming the CRM record an association filter restricts to.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlCrmAssociation {
    /// Items associated with the company or any of its contacts.
    Company(ID),
    /// Items associated with the contact.
    Contact(ID),
    /// Activity across visible CRM-enabled teams; only true is valid.
    Activity(bool),
}

impl GraphqlCrmAssociation {
    /// Convert this value into the ast representation.
    fn into_ast(self) -> InputResult<CrmAssociation> {
        Ok(match self {
            Self::Company(id) => CrmAssociation::Company(parse_id(id, "company")?),
            Self::Contact(id) => CrmAssociation::Contact(parse_id(id, "contact")?),
            Self::Activity(true) => CrmAssociation::Activity,
            Self::Activity(false) => return Err(InputError::new("activity must be true")),
        })
    }
}

impl IntoFilterExpr<DocumentLiteral> for GraphqlDocumentLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<DocumentLiteral>> {
        let literal = match self {
            Self::FileAssoc(value) => {
                let (_, file_types) = item_filters::ast::document::parse_to_file_types(&value)
                    .map_err(|err| InputError::new(err.to_string()))?;
                return file_types
                    .map(|file_type| Expr::val(DocumentLiteral::FileType(file_type)))
                    .reduce(Expr::or)
                    .ok_or_else(|| InputError::new("fileAssoc expansion cannot be empty"));
            }
            Self::FileType(value) => DocumentLiteral::FileType(
                FileType::from_str(&value)
                    .map_err(|err| InputError::new(format!("invalid fileType `{value}`: {err}")))?,
            ),
            Self::Id(id) => DocumentLiteral::Id(parse_id(id, "id")?),
            Self::ProjectId(id) => DocumentLiteral::ProjectId(parse_id(id, "projectId")?),
            Self::Owner(owner) => DocumentLiteral::Owner(parse_owner(owner, "owner")?),
            Self::Importance(importance) => DocumentLiteral::Importance(importance),
            Self::NotificationState(state) => DocumentLiteral::NotificationState(state.into()),
            Self::IncludeCbmAtmNc(include) => DocumentLiteral::IncludeCbmAtmNc(include),
            Self::SubType(sub_type) => DocumentLiteral::SubType(sub_type.into_model()),
            Self::IsEmailAttachment(value) => DocumentLiteral::IsEmailAttachment(value),
            Self::CreatedAt(date) => DocumentLiteral::CreatedAt(date.into_ast()?),
            Self::UpdatedAt(date) => DocumentLiteral::UpdatedAt(date.into_ast()?),
            Self::Property(property) => DocumentLiteral::Property(property.into_literal()?),
            Self::EmailAttachmentParticipant(value) => {
                DocumentLiteral::EmailAttachmentParticipant(value.into_ast()?)
            }
            Self::CrmAssociated(record) => DocumentLiteral::CrmAssociated(record.into_ast()?),
            Self::NameContains(name) => DocumentLiteral::NameContains(name),
            Self::ShareSource(source) => DocumentLiteral::ShareSource(source.into_model()),
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing the document sub type.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlDocumentSubType {
    /// The task option.
    Task,
    /// The snippet option.
    Snippet,
    /// The skill option.
    Skill,
    /// The initiative description option.
    InitiativeDescription,
}

impl GraphqlDocumentSubType {
    /// Convert this GraphQL subtype into the document-filter model.
    fn into_model(self) -> DocumentSubType {
        match self {
            Self::Task => DocumentSubType::Task,
            Self::Snippet => DocumentSubType::Snippet,
            Self::Skill => DocumentSubType::Skill,
            Self::InitiativeDescription => DocumentSubType::InitiativeDescription,
        }
    }
}

/// GraphQL input representing the project literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlProjectLiteral {
    /// The project id option.
    ProjectId(ID),
    /// The project id self option.
    ProjectIdSelf(ID),
    /// The owner principal option — a user (`macro|<email>`), a bot
    /// (`bot|<uuid>`), or a team (a bare hyphenated uuid).
    Owner(String),
    /// The importance option.
    Importance(bool),
    /// Exact notification state for the requester.
    NotificationState(GraphqlNotificationState),
    /// The created at option.
    CreatedAt(GraphqlDateLiteral),
    /// The updated at option.
    UpdatedAt(GraphqlDateLiteral),
    /// Viewer-relative share provenance (direct user/mention/DM vs team/channel).
    ShareSource(GraphqlShareSource),
}

impl IntoFilterExpr<ProjectLiteral> for GraphqlProjectLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<ProjectLiteral>> {
        let literal = match self {
            Self::ProjectId(id) => ProjectLiteral::ProjectId(parse_id(id, "projectId")?),
            Self::ProjectIdSelf(id) => {
                ProjectLiteral::ProjectIdSelf(parse_id(id, "projectIdSelf")?)
            }
            Self::Owner(owner) => ProjectLiteral::Owner(parse_owner(owner, "owner")?),
            Self::Importance(importance) => ProjectLiteral::Importance(importance),
            Self::NotificationState(state) => ProjectLiteral::NotificationState(state.into()),
            Self::CreatedAt(date) => ProjectLiteral::CreatedAt(date.into_ast()?),
            Self::UpdatedAt(date) => ProjectLiteral::UpdatedAt(date.into_ast()?),
            Self::ShareSource(source) => ProjectLiteral::ShareSource(source.into_model()),
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing the chat literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlChatLiteral {
    /// The project id option.
    ProjectId(ID),
    /// The role option.
    Role(GraphqlChatRole),
    /// The chat id option.
    ChatId(ID),
    /// The owner principal option — a user (`macro|<email>`), a bot
    /// (`bot|<uuid>`), or a team (a bare hyphenated uuid).
    Owner(String),
    /// The importance option.
    Importance(bool),
    /// Exact notification state for the requester.
    NotificationState(GraphqlNotificationState),
    /// The created at option.
    CreatedAt(GraphqlDateLiteral),
    /// The updated at option.
    UpdatedAt(GraphqlDateLiteral),
}

impl IntoFilterExpr<ChatLiteral> for GraphqlChatLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<ChatLiteral>> {
        let literal = match self {
            Self::ProjectId(id) => ChatLiteral::ProjectId(parse_id(id, "projectId")?),
            Self::Role(role) => ChatLiteral::Role(role.into_model()),
            Self::ChatId(id) => ChatLiteral::ChatId(parse_id(id, "chatId")?),
            Self::Owner(owner) => ChatLiteral::Owner(parse_owner(owner, "owner")?),
            Self::Importance(importance) => ChatLiteral::Importance(importance),
            Self::NotificationState(state) => ChatLiteral::NotificationState(state.into()),
            Self::CreatedAt(date) => ChatLiteral::CreatedAt(date.into_ast()?),
            Self::UpdatedAt(date) => ChatLiteral::UpdatedAt(date.into_ast()?),
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing the chat role.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlChatRole {
    /// The user option.
    User,
    /// The system option.
    System,
    /// The assistant option.
    Assistant,
}

impl GraphqlChatRole {
    /// Convert this GraphQL role into the chat-filter model.
    fn into_model(self) -> ChatRole {
        match self {
            Self::User => ChatRole::User,
            Self::System => ChatRole::System,
            Self::Assistant => ChatRole::Assistant,
        }
    }
}

/// GraphQL input representing the email literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlEmailLiteral {
    /// The sender option.
    Sender(GraphqlEmailValue),
    /// The cc option.
    Cc(GraphqlEmailValue),
    /// The bcc option.
    Bcc(GraphqlEmailValue),
    /// The recipient option.
    Recipient(GraphqlEmailValue),
    /// A message whose subject contains this text, ignoring case (1-200 characters).
    Subject(String),
    /// The thread id option.
    ThreadId(ID),
    /// The owner option.
    Owner(ID),
    /// The project id option.
    ProjectId(String),
    /// The importance option.
    Importance(bool),
    /// Exact notification state for the requester.
    NotificationState(GraphqlNotificationState),
    /// The email thread read flag, independent of notification state.
    Read(bool),
    /// Inbox visibility: false selects archived (done) mail, independently of notifications.
    InboxVisible(bool),
    /// The shared option.
    Shared(GraphqlSharedEmailFilter),
    /// The calendar only option.
    CalendarOnly(bool),
    /// Threads with at least one attachment of this kind.
    Attachment(GraphqlAttachmentKind),
    /// Threads with at least one message carrying this label of one of the
    /// viewer's inboxes.
    Label(ID),
    /// The created at option.
    CreatedAt(GraphqlDateLiteral),
    /// The updated at option.
    UpdatedAt(GraphqlDateLiteral),
    /// The per-viewer viewed at option.
    ViewedAt(GraphqlDateLiteral),
}

impl IntoFilterExpr<EmailLiteral> for GraphqlEmailLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<EmailLiteral>> {
        let literal = match self {
            Self::Sender(value) => EmailLiteral::Sender(value.into_ast()?),
            Self::Cc(value) => EmailLiteral::Cc(value.into_ast()?),
            Self::Bcc(value) => EmailLiteral::Bcc(value.into_ast()?),
            Self::Recipient(value) => EmailLiteral::Recipient(value.into_ast()?),
            Self::Subject(value) => EmailLiteral::Subject(
                SubjectQuery::try_from(value).map_err(|err| InputError::new(err.to_string()))?,
            ),
            Self::ThreadId(id) => EmailLiteral::ThreadId(parse_id(id, "threadId")?),
            Self::Owner(id) => EmailLiteral::Owner(parse_id(id, "owner")?),
            Self::ProjectId(id) => EmailLiteral::ProjectId(id),
            Self::Importance(importance) => EmailLiteral::Importance(importance),
            Self::NotificationState(state) => EmailLiteral::NotificationState(state.into()),
            Self::Read(read) => EmailLiteral::Read(read),
            Self::InboxVisible(visible) => EmailLiteral::InboxVisible(visible),
            Self::Shared(shared) => EmailLiteral::Shared(shared.into_model()),
            Self::CalendarOnly(calendar_only) => EmailLiteral::CalendarOnly(calendar_only),
            Self::Attachment(kind) => EmailLiteral::Attachment(kind.into_model()),
            Self::Label(id) => EmailLiteral::Label(parse_id(id, "label")?),
            Self::CreatedAt(date) => EmailLiteral::CreatedAt(date.into_ast()?),
            Self::UpdatedAt(date) => EmailLiteral::UpdatedAt(date.into_ast()?),
            Self::ViewedAt(date) => EmailLiteral::ViewedAt(date.into_ast()?),
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing the email value.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlEmailValue {
    /// The partial option.
    Partial(String),
    /// The complete option.
    Complete(String),
    /// The domain option.
    Domain(String),
}

impl GraphqlEmailValue {
    /// Convert this value into the ast representation.
    fn into_ast(self) -> InputResult<Email> {
        Ok(match self {
            Self::Partial(value) => Email::Partial(value),
            Self::Complete(value) => Email::Complete(
                EmailStr::parse_from_str(&value)
                    .map(CowLike::into_owned)
                    .map_err(|err| {
                        InputError::new(format!("invalid complete email `{value}`: {err}"))
                    })?,
            ),
            Self::Domain(value) => Email::Domain(value),
        })
    }
}

/// GraphQL input naming a kind of email attachment.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlAttachmentKind {
    /// PDF files.
    Pdf,
    /// PNG, JPEG, GIF, WebP or SVG images.
    Image,
    /// Word, Excel and PowerPoint files, plain text and CSV.
    Document,
}

impl GraphqlAttachmentKind {
    /// Convert this GraphQL option into the email-filter model.
    fn into_model(self) -> AttachmentKind {
        match self {
            Self::Pdf => AttachmentKind::Pdf,
            Self::Image => AttachmentKind::Image,
            Self::Document => AttachmentKind::Document,
        }
    }
}

/// GraphQL input representing the shared email filter.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlSharedEmailFilter {
    /// The exclude option.
    Exclude,
    /// The include option.
    Include,
    /// The only option.
    Only,
}

impl GraphqlSharedEmailFilter {
    /// Convert this GraphQL option into the shared-email filter model.
    fn into_model(self) -> SharedEmailFilter {
        match self {
            Self::Exclude => SharedEmailFilter::Exclude,
            Self::Include => SharedEmailFilter::Include,
            Self::Only => SharedEmailFilter::Only,
        }
    }
}

/// GraphQL input representing the channel literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlChannelLiteral {
    /// The thread id option.
    ThreadId(ID),
    /// The mention option.
    Mention(String),
    /// The organization id option.
    OrganizationId(i64),
    /// The team id option.
    TeamId(ID),
    /// The channel id option.
    ChannelId(ID),
    /// The sender option.
    Sender(String),
    /// The channel type option.
    ChannelType(GraphqlChannelTypeFilter),
    /// The importance option.
    Importance(bool),
    /// The is participant option. Filters by whether the requesting user is an
    /// active participant; its presence widens the candidate set to team channels
    /// of the user's teams they have not joined, and, when the filter admits only
    /// channels it names by id, to public channels too.
    IsParticipant(bool),
    /// Exact notification state for the requester.
    NotificationState(GraphqlNotificationState),
}

impl IntoFilterExpr<ChannelLiteral> for GraphqlChannelLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<ChannelLiteral>> {
        let literal = match self {
            Self::ThreadId(id) => ChannelLiteral::ThreadId(parse_id(id, "threadId")?),
            Self::Mention(mention) => {
                ChannelLiteral::Mention(parse_macro_user_id(mention, "mention")?)
            }
            Self::OrganizationId(id) => ChannelLiteral::OrganizationId(id),
            Self::TeamId(id) => ChannelLiteral::TeamId(parse_id(id, "teamId")?),
            Self::ChannelId(id) => ChannelLiteral::ChannelId(parse_id(id, "channelId")?),
            Self::Sender(sender) => ChannelLiteral::Sender(parse_macro_user_id(sender, "sender")?),
            Self::ChannelType(channel_type) => {
                ChannelLiteral::ChannelType(channel_type.into_model())
            }
            Self::Importance(importance) => ChannelLiteral::Importance(importance),
            Self::IsParticipant(is_participant) => ChannelLiteral::IsParticipant(is_participant),
            Self::NotificationState(state) => ChannelLiteral::NotificationState(state.into()),
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing the channel type filter.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlChannelTypeFilter {
    /// The public option.
    Public,
    /// The private option.
    Private,
    /// The direct message option.
    DirectMessage,
    /// The team option.
    Team,
}

impl GraphqlChannelTypeFilter {
    /// Convert this GraphQL option into the channel-filter model.
    fn into_model(self) -> ChannelTypeFilter {
        match self {
            Self::Public => ChannelTypeFilter::Public,
            Self::Private => ChannelTypeFilter::Private,
            Self::DirectMessage => ChannelTypeFilter::DirectMessage,
            Self::Team => ChannelTypeFilter::Team,
        }
    }
}

/// GraphQL input representing the channel thread literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlChannelThreadLiteral {
    /// The thread id option.
    ThreadId(ID),
    /// The channel id option.
    ChannelId(ID),
    /// The root sender option.
    RootSender(String),
    /// The participant option.
    Participant(String),
    /// Exact notification state for the requester.
    NotificationState(GraphqlNotificationState),
    /// Whether the thread has at least one undeleted reply.
    HasReplies(bool),
}

impl IntoFilterExpr<ChannelThreadLiteral> for GraphqlChannelThreadLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<ChannelThreadLiteral>> {
        let literal = match self {
            Self::ThreadId(id) => ChannelThreadLiteral::ThreadId(parse_id(id, "threadId")?),
            Self::ChannelId(id) => ChannelThreadLiteral::ChannelId(parse_id(id, "channelId")?),
            Self::RootSender(sender) => {
                ChannelThreadLiteral::RootSender(parse_macro_user_id(sender, "rootSender")?)
            }
            Self::Participant(participant) => {
                ChannelThreadLiteral::Participant(parse_macro_user_id(participant, "participant")?)
            }
            Self::NotificationState(state) => ChannelThreadLiteral::NotificationState(state.into()),
            Self::HasReplies(has_replies) => ChannelThreadLiteral::HasReplies(has_replies),
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing the call literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlCallLiteral {
    /// The call id option.
    CallId(ID),
    /// The channel id option.
    ChannelId(ID),
    /// The speaker option.
    Speaker(String),
    /// The status option.
    Status(GraphqlCallStatus),
    /// The attended option.
    Attended(bool),
}

impl IntoFilterExpr<CallLiteral> for GraphqlCallLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<CallLiteral>> {
        let literal = match self {
            Self::CallId(id) => CallLiteral::CallId(parse_id(id, "callId")?),
            Self::ChannelId(id) => CallLiteral::ChannelId(parse_id(id, "channelId")?),
            Self::Speaker(speaker) => {
                CallLiteral::Speaker(parse_macro_user_id(speaker, "speaker")?)
            }
            Self::Status(status) => CallLiteral::Status(status.into_model()),
            Self::Attended(attended) => CallLiteral::Attended(attended),
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing the call status.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlCallStatus {
    /// The attended option.
    Attended,
    /// The missed option.
    Missed,
    /// The unattended option.
    Unattended,
}

impl GraphqlCallStatus {
    /// Convert this GraphQL status into the call-filter model.
    fn into_model(self) -> CallStatus {
        match self {
            Self::Attended => CallStatus::Attended,
            Self::Missed => CallStatus::Missed,
            Self::Unattended => CallStatus::Unattended,
        }
    }
}

/// GraphQL input representing the agent session literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlAgentSessionLiteral {
    /// Opt this query into agent sessions at all. Agent sessions are off by
    /// default, so without this (or an `id`/`owner`) Soup omits them entirely.
    /// Must be `true`; there is no literal for excluding agent sessions, that
    /// is the default.
    Include(bool),
    /// The id option.
    Id(ID),
    /// The owner principal option — a user (`macro|<email>`), a bot
    /// (`bot|<uuid>`), or a team (a bare hyphenated uuid).
    Owner(String),
    /// Who started the session. Narrows the sessions a query asks for; it
    /// does not opt the query in.
    Source(GraphqlAgentSessionSource),
    /// Whether the session is listed. Narrows the sessions a query asks for;
    /// it does not opt the query in.
    Visibility(GraphqlAgentSessionVisibility),
}

/// Who started an agent session: filter input, and the field Soup returns.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlAgentSessionSource {
    /// A person, directly or through something they did.
    User,
    /// Another agent, which dispatched the session on its owner's behalf.
    Agent,
    /// A routine's unattended run.
    Routine,
}

impl GraphqlAgentSessionSource {
    /// Convert this GraphQL source into the filter model.
    fn into_model(self) -> AgentSessionSource {
        match self {
            Self::User => AgentSessionSource::User,
            Self::Agent => AgentSessionSource::Agent,
            Self::Routine => AgentSessionSource::Routine,
        }
    }
}

impl From<AgentSessionSource> for GraphqlAgentSessionSource {
    fn from(source: AgentSessionSource) -> Self {
        match source {
            AgentSessionSource::User => Self::User,
            AgentSessionSource::Agent => Self::Agent,
            AgentSessionSource::Routine => Self::Routine,
        }
    }
}

/// Where an agent session is shown: filter input, and the field Soup returns.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlAgentSessionVisibility {
    /// Shown wherever the owner's sessions are.
    Listed,
    /// Left out of Home and the default Agents list, but a filter can still
    /// ask for it; a routine's setting decides it for each of its runs.
    Unlisted,
    /// Out of every list and search; only a query naming the session's id
    /// returns it.
    Hidden,
}

impl GraphqlAgentSessionVisibility {
    /// Convert this GraphQL visibility into the filter model.
    fn into_model(self) -> AgentSessionVisibility {
        match self {
            Self::Listed => AgentSessionVisibility::Listed,
            Self::Unlisted => AgentSessionVisibility::Unlisted,
            Self::Hidden => AgentSessionVisibility::Hidden,
        }
    }
}

impl From<AgentSessionVisibility> for GraphqlAgentSessionVisibility {
    fn from(visibility: AgentSessionVisibility) -> Self {
        match visibility {
            AgentSessionVisibility::Listed => Self::Listed,
            AgentSessionVisibility::Unlisted => Self::Unlisted,
            AgentSessionVisibility::Hidden => Self::Hidden,
        }
    }
}

impl IntoFilterExpr<AgentSessionLiteral> for GraphqlAgentSessionLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<AgentSessionLiteral>> {
        let literal = match self {
            // `include: false` is the default, not a literal — accepting it
            // would opt the query in, the opposite of what was asked.
            Self::Include(false) => {
                return Err(InputError::new(
                    "agent session `include` must be true; omit the filter to exclude agent sessions",
                ));
            }
            Self::Include(true) => AgentSessionLiteral::Include,
            Self::Id(id) => AgentSessionLiteral::Id(parse_id(id, "id")?),
            Self::Owner(owner) => AgentSessionLiteral::Owner(parse_owner(owner, "owner")?),
            Self::Source(source) => AgentSessionLiteral::Source(source.into_model()),
            Self::Visibility(visibility) => {
                AgentSessionLiteral::Visibility(visibility.into_model())
            }
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing the crm company literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlCrmCompanyLiteral {
    /// The id option.
    Id(ID),
    /// The hidden option.
    Hidden(bool),
    /// Text the company's name or a domain contains, case-insensitively. A
    /// website address matches by its host.
    Search(String),
}

impl IntoFilterExpr<CrmCompanyLiteral> for GraphqlCrmCompanyLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<CrmCompanyLiteral>> {
        let literal = match self {
            Self::Id(id) => CrmCompanyLiteral::Id(parse_id(id, "id")?),
            Self::Hidden(hidden) => CrmCompanyLiteral::Hidden(hidden),
            Self::Search(text) => CrmCompanyLiteral::Search(text),
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing the foreign entity literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlForeignEntityLiteral {
    /// The id option.
    Id(ID),
    /// The foreign entity id option.
    ForeignEntityId(String),
    /// The foreign entity source option.
    ForeignEntitySource(String),
    /// The includes me option.
    IncludesMe(bool),
    /// Exact notification state for the requester.
    NotificationState(GraphqlNotificationState),
}

impl IntoFilterExpr<ForeignEntityLiteral> for GraphqlForeignEntityLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<ForeignEntityLiteral>> {
        let literal = match self {
            Self::Id(id) => ForeignEntityLiteral::Id(parse_id(id, "id")?),
            Self::ForeignEntityId(id) => ForeignEntityLiteral::ForeignEntityId(id),
            Self::ForeignEntitySource(source) => ForeignEntityLiteral::ForeignEntitySource(source),
            Self::IncludesMe(true) => ForeignEntityLiteral::IncludesMe,
            Self::IncludesMe(false) => {
                return Err(InputError::new(
                    "ForeignEntityLiteral.includesMe must be true",
                ));
            }
            Self::NotificationState(state) => ForeignEntityLiteral::NotificationState(state.into()),
        };
        Ok(Expr::val(literal))
    }
}

/// GraphQL input representing a GitHub pull request literal.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlGithubPullRequestLiteral {
    /// The numeric GitHub repository id option.
    RepositoryId(String),
    /// The author's numeric GitHub user id option.
    Author(String),
    /// The pull request state option.
    Status(GraphqlGithubPullRequestState),
    /// The numeric GitHub user id of someone involved in the pull request.
    Involves(String),
    /// The numeric GitHub user id of a requested reviewer.
    ReviewRequested(String),
    /// The draft option.
    Draft(bool),
    /// The numeric GitHub user id of an assignee.
    Assignee(String),
    /// The label name option.
    Label(String),
    /// The review status option.
    ReviewStatus(GraphqlGithubPullRequestReviewStatus),
    /// The numeric GitHub user id of someone who submitted a review.
    ReviewedBy(String),
    /// Text the title, `owner/repo`, number, or author login contains, case-insensitively.
    Search(String),
}

impl IntoFilterExpr<GithubPullRequestLiteral> for GraphqlGithubPullRequestLiteral {
    /// Convert this value into the expr representation.
    fn into_expr(self) -> InputResult<Expr<GithubPullRequestLiteral>> {
        let literal = match self {
            Self::RepositoryId(id) => {
                GithubPullRequestLiteral::RepositoryId(id.parse().map_err(|_| {
                    InputError::new(format!(
                        "GithubPullRequestLiteral.repositoryId must be a number, got `{id}`"
                    ))
                })?)
            }
            Self::Author(id) => GithubPullRequestLiteral::Author(id),
            Self::Status(status) => GithubPullRequestLiteral::Status(status.into_model()),
            Self::Involves(id) => GithubPullRequestLiteral::Involves(id),
            Self::ReviewRequested(id) => GithubPullRequestLiteral::ReviewRequested(id),
            Self::Draft(draft) => GithubPullRequestLiteral::Draft(draft),
            Self::Assignee(id) => GithubPullRequestLiteral::Assignee(id),
            Self::Label(name) => GithubPullRequestLiteral::Label(name),
            Self::ReviewStatus(status) => {
                GithubPullRequestLiteral::ReviewStatus(status.into_model())
            }
            Self::ReviewedBy(id) => GithubPullRequestLiteral::ReviewedBy(id),
            Self::Search(text) => GithubPullRequestLiteral::Search(text.trim().to_owned()),
        };
        Ok(Expr::val(literal))
    }
}

filter_expr_input!(
    GraphqlInitiativeExpr,
    GraphqlInitiativeBinaryExpr,
    GraphqlInitiativeLiteral,
    InitiativeLiteral,
    "InitiativeFilterExpr"
);

/// GraphQL input for selecting initiatives through Soup.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlInitiativeLiteral {
    /// Opt into initiatives; must be true. Omit the filter to exclude them.
    Include(bool),
    /// Match an initiative identifier.
    Id(ID),
    /// Match the owning principal.
    Owner(String),
    /// Match a case-insensitive substring of the name.
    NameContains(String),
    /// Match projects due before this RFC 3339 timestamp.
    DueBefore(String),
    /// Match projects due after this RFC 3339 timestamp.
    DueAfter(String),
    /// Exact notification state for the requester; also opts in.
    NotificationState(GraphqlNotificationState),
}

impl IntoFilterExpr<InitiativeLiteral> for GraphqlInitiativeLiteral {
    fn into_expr(self) -> InputResult<Expr<InitiativeLiteral>> {
        let literal = match self {
            Self::Include(false) => {
                return Err(InputError::new(
                    "initiative `include` must be true; omit the filter to exclude initiatives",
                ));
            }
            Self::Include(true) => InitiativeLiteral::Include,
            Self::Id(id) => InitiativeLiteral::Id(parse_id(id, "id")?),
            Self::Owner(owner) => InitiativeLiteral::Owner(parse_owner(owner, "owner")?),
            Self::NameContains(name) => InitiativeLiteral::NameContains(name),
            Self::DueBefore(date) => {
                InitiativeLiteral::DueBefore(GraphqlDateLiteral::parse(date)?.into())
            }
            Self::DueAfter(date) => {
                InitiativeLiteral::DueAfter(GraphqlDateLiteral::parse(date)?.into())
            }
            Self::NotificationState(state) => InitiativeLiteral::NotificationState(state.into()),
        };
        Ok(Expr::val(literal))
    }
}

filter_expr_input!(
    GraphqlDatabaseRowExpr,
    GraphqlDatabaseRowBinaryExpr,
    GraphqlDatabaseRowLiteral,
    DatabaseRowLiteral,
    "DatabaseRowFilterExpr"
);

/// GraphQL input for selecting database rows through Soup.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlDatabaseRowLiteral {
    /// Include accessible rows of every table; must be true.
    Include(bool),
    /// Match the rows of a table.
    TableId(ID),
    /// Match one row.
    Id(ID),
}

impl IntoFilterExpr<DatabaseRowLiteral> for GraphqlDatabaseRowLiteral {
    fn into_expr(self) -> InputResult<Expr<DatabaseRowLiteral>> {
        Ok(Expr::val(match self {
            Self::Include(false) => {
                return Err(InputError::new(
                    "database row `include` must be true; omit the filter to exclude rows",
                ));
            }
            Self::Include(true) => DatabaseRowLiteral::Include,
            Self::TableId(id) => DatabaseRowLiteral::TableId(parse_id(id, "tableId")?),
            Self::Id(id) => DatabaseRowLiteral::Id(parse_id(id, "id")?),
        }))
    }
}

/// GraphQL input representing a GitHub pull request state.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlGithubPullRequestState {
    /// The open option.
    Open,
    /// The closed option.
    Closed,
    /// The merged option.
    Merged,
}

impl GraphqlGithubPullRequestState {
    /// Convert this GraphQL state into the filter model.
    fn into_model(self) -> GithubPullRequestState {
        match self {
            Self::Open => GithubPullRequestState::Open,
            Self::Closed => GithubPullRequestState::Closed,
            Self::Merged => GithubPullRequestState::Merged,
        }
    }
}

/// GraphQL input representing a GitHub pull request review status.
#[cfg_attr(feature = "server", derive(async_graphql::Enum))]
#[derive(Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GraphqlGithubPullRequestReviewStatus {
    /// The no reviews option.
    None,
    /// The review required option.
    Required,
    /// The approved option.
    Approved,
    /// The changes requested option.
    ChangesRequested,
}

impl GraphqlGithubPullRequestReviewStatus {
    /// Convert this GraphQL review status into the filter model.
    fn into_model(self) -> GithubPullRequestReviewStatus {
        match self {
            Self::None => GithubPullRequestReviewStatus::None,
            Self::Required => GithubPullRequestReviewStatus::Required,
            Self::Approved => GithubPullRequestReviewStatus::Approved,
            Self::ChangesRequested => GithubPullRequestReviewStatus::ChangesRequested,
        }
    }
}

/// GraphQL contact predicates over authorized team records.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlCrmContactLiteral {
    /// Include visible contacts. Must be true.
    Include(bool),
    /// Exact team-owned contact ID.
    Id(ID),
    /// Owning company ID.
    CompanyId(ID),
    /// Owning team ID.
    TeamId(ID),
    /// Full email address, matched case-insensitively.
    Email(String),
    /// Literal name/email search text.
    Search(String),
    /// Effective hidden state, subject to the viewer's role on each team.
    Hidden(bool),
}

impl IntoFilterExpr<CrmContactLiteral> for GraphqlCrmContactLiteral {
    fn into_expr(self) -> InputResult<Expr<CrmContactLiteral>> {
        Ok(Expr::val(match self {
            Self::Include(true) => CrmContactLiteral::Include,
            Self::Include(false) => return Err(InputError::new("contact include must be true")),
            Self::Id(id) => CrmContactLiteral::Id(parse_id(id, "id")?),
            Self::CompanyId(id) => CrmContactLiteral::CompanyId(parse_id(id, "companyId")?),
            Self::TeamId(id) => CrmContactLiteral::TeamId(parse_id(id, "teamId")?),
            Self::Email(email) => CrmContactLiteral::Email(email.trim().to_lowercase()),
            Self::Search(query) => CrmContactLiteral::Search(query.trim().to_owned()),
            Self::Hidden(hidden) => CrmContactLiteral::Hidden(hidden),
        }))
    }
}

filter_expr_input!(
    GraphqlDatabaseExpr,
    GraphqlDatabaseBinaryExpr,
    GraphqlDatabaseLiteral,
    DatabaseLiteral,
    "DatabaseFilterExpr"
);

/// GraphQL input for selecting Macro databases through Soup. Trashed
/// databases, and those behind a form kept out of Drive, are left out
/// unless the filter names `trashed` or `hiddenInDrive`.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlDatabaseLiteral {
    /// Opt this query into every database the viewer can open. Must be
    /// `true`; omitting the filter excludes databases.
    Include(bool),
    /// Match one database.
    Id(ID),
    /// Match databases owned by this principal.
    Owner(String),
    /// Match databases filed in this folder.
    ProjectId(ID),
    /// Match databases in the trash (`true`) or out of it (`false`).
    Trashed(bool),
    /// Match databases behind a form kept out of Drive (`true`) or not
    /// (`false`).
    HiddenInDrive(bool),
    /// Match databases by how the viewer holds a grant on them: by name or
    /// in a direct message, or only through a team or channel. A database
    /// reached only through a form over it matches neither.
    ShareSource(GraphqlShareSource),
}

impl IntoFilterExpr<DatabaseLiteral> for GraphqlDatabaseLiteral {
    fn into_expr(self) -> InputResult<Expr<DatabaseLiteral>> {
        Ok(Expr::val(match self {
            // `include: false` is the default, not a literal: accepting it
            // would opt the query in, the opposite of what was asked.
            Self::Include(false) => {
                return Err(InputError::new(
                    "database `include` must be true; omit the filter to exclude databases",
                ));
            }
            Self::Include(true) => DatabaseLiteral::Include,
            Self::Id(id) => DatabaseLiteral::Id(parse_id(id, "id")?),
            Self::Owner(owner) => DatabaseLiteral::Owner(parse_owner(owner, "owner")?),
            Self::ProjectId(id) => DatabaseLiteral::ProjectId(parse_id(id, "projectId")?),
            Self::Trashed(trashed) => DatabaseLiteral::Trashed(trashed),
            Self::HiddenInDrive(hidden) => DatabaseLiteral::HiddenInDrive(hidden),
            Self::ShareSource(source) => DatabaseLiteral::ShareSource(source.into_model()),
        }))
    }
}

filter_expr_input!(
    GraphqlFormExpr,
    GraphqlFormBinaryExpr,
    GraphqlFormLiteral,
    FormLiteral,
    "FormFilterExpr"
);

/// GraphQL input for selecting Macro forms through Soup. Trashed forms, and
/// forms kept out of Drive, are left out unless the filter names `trashed`
/// or `hiddenInDrive`.
#[cfg_attr(feature = "server", derive(async_graphql::OneofObject))]
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GraphqlFormLiteral {
    /// Opt this query into every form the viewer can open. Must be `true`;
    /// omitting the filter excludes forms.
    Include(bool),
    /// Match one form.
    Id(ID),
    /// Match forms owned by this principal.
    Owner(String),
    /// Match forms filed in this folder.
    ProjectId(ID),
    /// Match forms in the trash (`true`) or out of it (`false`).
    Trashed(bool),
    /// Match forms kept out of Drive (`true`) or not (`false`).
    HiddenInDrive(bool),
    /// Match forms by how the viewer holds a grant on them: by name or in a
    /// direct message, or only through a team or channel.
    ShareSource(GraphqlShareSource),
}

impl IntoFilterExpr<FormLiteral> for GraphqlFormLiteral {
    fn into_expr(self) -> InputResult<Expr<FormLiteral>> {
        Ok(Expr::val(match self {
            Self::Include(false) => {
                return Err(InputError::new(
                    "form `include` must be true; omit the filter to exclude forms",
                ));
            }
            Self::Include(true) => FormLiteral::Include,
            Self::Id(id) => FormLiteral::Id(parse_id(id, "id")?),
            Self::Owner(owner) => FormLiteral::Owner(parse_owner(owner, "owner")?),
            Self::ProjectId(id) => FormLiteral::ProjectId(parse_id(id, "projectId")?),
            Self::Trashed(trashed) => FormLiteral::Trashed(trashed),
            Self::HiddenInDrive(hidden) => FormLiteral::HiddenInDrive(hidden),
            Self::ShareSource(source) => FormLiteral::ShareSource(source.into_model()),
        }))
    }
}
