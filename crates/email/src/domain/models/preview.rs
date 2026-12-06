use chrono::{DateTime, Utc};
use entity_access::domain::models::{EntityAccessReceipt, MemberTeamRole};
use filter_ast::Expr;
use frecency::domain::models::AggregateFrecency;
use item_filters::SharedEmailFilter;
use item_filters::ast::{CrmScope, LiteralTree, email::EmailLiteral};
use macro_user_id::user_id::MacroUserIdStr;
use models_pagination::{Identify, Query, SimpleSortMethod, SortOn};
use serde_with::{DeserializeFromStr, SerializeDisplay};
use std::str::FromStr;
use strum::{Display, EnumString, IntoStaticStr};
use uuid::Uuid;

use super::attachment::Attachment;
use super::contact::Contact;
use super::label::Label;

#[derive(Debug)]
pub struct PreviewCursorQuery {
    pub view: PreviewView,
    pub link_ids: Vec<Uuid>,
    pub limit: u32,
    pub query: Query<Uuid, SimpleSortMethod, LiteralTree<EmailLiteral>>,
    /// When `Some(team_id)`, the dynamic query path expands the candidate
    /// thread set from "only `link_ids`" to "every `link_id` owned by any
    /// user on this team." Populated by the service after a successful
    /// CRM-scope validation (see `validate_crm_scope`).
    pub team_id: Option<Uuid>,
}

/// The most unread Important threads [`unread_important_filter`]'s count
/// reads: one past the highest number a badge shows (99), so "99+" is known
/// without reading further.
pub const UNREAD_IMPORTANT_COUNTED: u32 = 100;

/// The view Mail's Important tab lists, which the Mail badge counts in.
pub const UNREAD_IMPORTANT_VIEW: PreviewView =
    PreviewView::StandardLabel(PreviewViewStandardLabel::Inbox);

/// The filter of Mail's Important tab with its Unread facet on: Important
/// mail the viewer's own inboxes received, not yet read. The Mail badge counts
/// the first page of exactly this list, so the web's request for that tab
/// must keep expanding to this tree (`apps/web` `email-query.ts`,
/// `tabClause('important')` and the read facet).
pub fn unread_important_filter() -> Expr<EmailLiteral> {
    Expr::and(
        Expr::and(
            Expr::Literal(EmailLiteral::Importance(true)),
            Expr::Literal(EmailLiteral::Shared(SharedEmailFilter::Exclude)),
        ),
        Expr::Literal(EmailLiteral::Read(false)),
    )
}

/// A page of thread previews, and where the list goes on when the read
/// stopped short of a full page before reaching the end of the mail.
#[derive(Debug, Default)]
pub struct PreviewCursorPage {
    pub previews: Vec<EmailThreadPreview>,
    /// The sort value and id of the last thread the read walked, below which
    /// the next page starts. Set only on a short page that isn't the last.
    pub continue_below: Option<(DateTime<Utc>, Uuid)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumString, Display, IntoStaticStr)]
#[strum(serialize_all = "lowercase", ascii_case_insensitive)]
pub enum PreviewViewStandardLabel {
    Inbox,
    Sent,
    Drafts,
    Starred,
    All,
    Spam,
    Trash,
    Important,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, SerializeDisplay, DeserializeFromStr)]
pub enum PreviewView {
    StandardLabel(PreviewViewStandardLabel),
    UserLabel(String),
}

impl Default for PreviewView {
    fn default() -> Self {
        PreviewView::StandardLabel(PreviewViewStandardLabel::Inbox)
    }
}

impl PreviewView {
    /// The view as a span value: a standard label's name, or `user` for a user
    /// label, whose name is the user's own text and can hold an address.
    pub fn span_value(&self) -> &'static str {
        match self {
            PreviewView::StandardLabel(label) => label.into(),
            PreviewView::UserLabel(_) => "user",
        }
    }
}

impl std::fmt::Display for PreviewView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PreviewView::StandardLabel(label) => write!(f, "{}", label),
            PreviewView::UserLabel(label) => write!(f, "user:{}", label),
        }
    }
}

impl FromStr for PreviewView {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match PreviewViewStandardLabel::from_str(s) {
            Ok(label) => Ok(PreviewView::StandardLabel(label)),
            Err(_) => match s.to_lowercase().as_str() {
                s if s.starts_with("user:") => Ok(PreviewView::UserLabel(s[5..].to_string())),
                _ => Err(format!("Unknown preview view: {}", s)),
            },
        }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct EmailThreadPreview {
    pub id: Uuid,
    pub provider_id: Option<String>,
    pub owner_id: MacroUserIdStr<'static>,
    pub inbox_visible: bool,
    pub is_read: bool,
    pub is_draft: bool,
    pub is_important: bool,
    pub is_signal: bool,
    pub name: Option<String>,
    pub snippet: Option<String>,
    pub sender_email: Option<String>,
    pub sender_name: Option<String>,
    pub sender_photo_url: Option<String>,
    pub sort_ts: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub viewed_at: Option<DateTime<Utc>>,
    pub project_id: Option<String>,
    pub link_id: Uuid,
}

#[non_exhaustive]
#[derive(Debug)]
pub struct EnrichedEmailThreadPreview {
    pub thread: EmailThreadPreview,
    pub attachments: Vec<Attachment>,
    pub labels: Vec<Label>,
    pub frecency_score: Option<AggregateFrecency>,
    pub participants: Vec<Contact>,
}

impl Identify for EnrichedEmailThreadPreview {
    type Id = Uuid;

    fn id(&self) -> Self::Id {
        self.thread.id
    }
}

impl SortOn<SimpleSortMethod> for EnrichedEmailThreadPreview {
    fn sort_on(
        sort: SimpleSortMethod,
    ) -> impl FnMut(&Self) -> models_pagination::CursorVal<SimpleSortMethod> {
        move |v| {
            let val = match sort {
                SimpleSortMethod::ViewedAt => v.thread.viewed_at.unwrap_or_default(),
                SimpleSortMethod::UpdatedAt => v.thread.updated_at,
                SimpleSortMethod::CreatedAt => v.thread.created_at,
                SimpleSortMethod::ViewedUpdated => {
                    v.thread.viewed_at.unwrap_or(v.thread.updated_at)
                }
            };

            models_pagination::CursorVal {
                sort_type: sort,
                last_val: val,
            }
        }
    }
}

/// Most threads one [`GetEmailsRequest`] returns: a larger `limit` is
/// clamped to it.
pub const MAX_PREVIEW_PAGE: u32 = 500;

pub struct GetEmailsRequest {
    pub view: PreviewView,
    /// Every inbox the caller can read for this request. Multi-element when
    /// the caller has linked secondary inboxes or has been delegated access
    /// via macro_user_links.
    pub link_ids: Vec<Uuid>,
    pub macro_id: MacroUserIdStr<'static>,
    pub limit: Option<u32>,
    pub query: Query<Uuid, SimpleSortMethod, LiteralTree<EmailLiteral>>,
    /// Whether aggregate frecency should be loaded for the returned threads.
    pub include_frecency: bool,
    /// Proof that the caller belongs to a team. Forwarded by the soup
    /// router unconditionally (when the user is on a team); the email
    /// service uses it only when `crm_scope` is `Some` to authorize the
    /// CRM-scoped widening of the candidate set.
    pub team_receipt: Option<EntityAccessReceipt<MemberTeamRole>>,
    /// CRM scope tag extracted from `EntityFilterAst::email_crm_scope`.
    /// When `Some`, the email service runs the per-team CRM pre-check
    /// and (on success) widens the candidate set to every team
    /// member's mailbox.
    pub crm_scope: Option<CrmScope>,
}
