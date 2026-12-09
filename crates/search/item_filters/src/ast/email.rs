use filter_ast::{ExpandFrame, Expr, FoldTree, TryExpandNode};
use macro_user_id::{cowlike::CowLike, email::EmailStr};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    EmailFilters, SharedEmailFilter, ast::ExpandErr, ast::date::DateLiteral,
    ast::properties::PropertiesLiteral,
};

/// Possible email values in the ast
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Email {
    /// A string which is not a valid fully qualified email or domain
    Partial(String),
    /// a fully valid qualified [EmailStr]
    Complete(EmailStr<'static>),
    /// a bare domain (e.g. "acme.com"), no local part
    Domain(String),
}

/// Text a message subject must contain, compared case-insensitively.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SubjectQuery(String);

/// A subject query that is blank or longer than [`SubjectQuery::MAX_CHARS`].
#[derive(Debug, thiserror::Error)]
#[error("subject filter must be 1 to {max} characters", max = SubjectQuery::MAX_CHARS)]
pub struct InvalidSubjectQuery;

impl SubjectQuery {
    /// Longest accepted query, in characters, after trimming.
    pub const MAX_CHARS: usize = 200;

    /// The trimmed query text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SubjectQuery {
    type Error = InvalidSubjectQuery;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed.chars().count() > Self::MAX_CHARS {
            return Err(InvalidSubjectQuery);
        }
        Ok(Self(trimmed.to_owned()))
    }
}

impl From<SubjectQuery> for String {
    fn from(value: SubjectQuery) -> Self {
        value.0
    }
}

/// A kind of attachment a thread's messages carry, by MIME type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub enum AttachmentKind {
    /// `application/pdf`.
    Pdf,
    /// PNG, JPEG, GIF, WebP or SVG images.
    Image,
    /// Word, Excel and PowerPoint files, plain text and CSV.
    Document,
}

impl AttachmentKind {
    /// Every kind, in declaration order.
    pub const ALL: [Self; 3] = [Self::Pdf, Self::Image, Self::Document];

    /// The MIME type prefixes an attachment of this kind starts with. The
    /// server's thread attachment flags and the local Mail index both read
    /// this list, so they agree on which threads a kind matches.
    #[must_use]
    pub const fn mime_prefixes(self) -> &'static [&'static str] {
        match self {
            Self::Pdf => &["application/pdf"],
            Self::Image => &[
                "image/png",
                "image/jpeg",
                "image/gif",
                "image/webp",
                "image/svg+xml",
            ],
            Self::Document => &[
                "application/msword",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                "application/vnd.ms-excel",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                "application/vnd.ms-powerpoint",
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                "text/plain",
                "text/csv",
            ],
        }
    }

    /// Whether an attachment with this MIME type is of this kind: the type
    /// starts with one of [`Self::mime_prefixes`], case-sensitively, as the
    /// server's `LIKE` patterns match.
    #[must_use]
    pub fn matches_mime_type(self, mime_type: &str) -> bool {
        self.mime_prefixes()
            .iter()
            .any(|prefix| mime_type.starts_with(prefix))
    }
}

/// Returns true if `s` looks like a bare domain: no `@`, at least two
/// dot-separated segments, each made of alphanumeric or `-` characters.
fn looks_like_domain(s: &str) -> bool {
    if s.is_empty() || s.contains('@') {
        return false;
    }
    let segments: Vec<&str> = s.split('.').collect();
    if segments.len() < 2 {
        return false;
    }
    segments
        .iter()
        .all(|seg| !seg.is_empty() && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

/// The literal type that can appear in the item filter ast
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EmailLiteral {
    /// The sender field of the email
    Sender(Email),
    /// The cc field of the email
    Cc(Email),
    /// The bcc field of the email
    Bcc(Email),
    /// The recipient field of the email
    Recipient(Email),
    /// A message whose subject contains this text, ignoring case.
    Subject(SubjectQuery),
    /// This value filters by email thread ID
    ThreadId(Uuid),
    /// Restrict to a specific inbox (email_links.id, which is also
    /// email_threads.link_id). Multiple `Owner` literals OR together to
    /// narrow the search to a subset of the user's inboxes.
    Owner(Uuid),
    /// This value filters by project ID
    ProjectId(String),
    /// Filters by email importance, evaluated against the denormalized
    /// `email_threads.is_signal` flag: true matches signal threads, false
    /// matches noise threads.
    Importance(bool),
    /// An entity has a non-deleted notification in this exact state.
    NotificationState(crate::NotificationState),
    /// The email thread is read (independent of notification state).
    Read(bool),
    /// Whether the thread is in the inbox. Mail done means false, independently
    /// of the lifecycle of any notifications associated with the thread.
    InboxVisible(bool),
    /// Controls whether shared email threads are included in results.
    Shared(SharedEmailFilter),
    /// When true, only include threads that have at least one message with an
    /// `.ics` calendar attachment (filename or `application/ics` mime type).
    /// When false, no constraint is applied.
    CalendarOnly(bool),
    /// Threads with at least one attachment of this kind on any message.
    Attachment(AttachmentKind),
    /// Threads with at least one message carrying this label
    /// (`email_labels.id`). Only labels of inboxes the reader owns or manages
    /// match, so the label of an inbox a thread was shared from never does.
    /// Several `Label` literals OR together.
    Label(Uuid),
    /// Filter by thread created_at timestamp
    #[serde(rename = "ca")]
    CreatedAt(DateLiteral),
    /// Filter by thread updated_at timestamp (view-dependent field)
    #[serde(rename = "ua")]
    UpdatedAt(DateLiteral),
    /// Filter by the viewer's per-thread viewed_at timestamp.
    #[serde(rename = "va")]
    ViewedAt(DateLiteral),
    /// Thread-level entity-property condition, checked against
    /// `entity_properties` keyed on the thread id. Injected by the soup
    /// service when a request carries a properties filter; never produced
    /// by client filter expansion.
    #[serde(rename = "prop")]
    Property(PropertiesLiteral),
}

impl ExpandFrame<EmailLiteral> for EmailFilters {
    type Err = ExpandErr;
    fn expand_ast(input: Self) -> Result<Option<filter_ast::Expr<EmailLiteral>>, Self::Err> {
        if let Some(filter) = input.search_only_filter() {
            return Err(ExpandErr::SearchOnlyEmailFilter(filter));
        }
        let EmailFilters {
            senders,
            cc,
            bcc,
            recipients,
            email_thread_ids,
            link_ids,
            project_ids,
            importance,
            is_read,
            notification_filters,
            done,
            include_labels: _,
            exclude_labels: _,
            shared,
            crm_domains,
            crm_addresses,
            calendar_only,
            attachments,
            view: _,
            exclude_views: _,
            text_matches: _,
            label_names: _,
            favorite: _,
            has_attachment: _,
            sent_after: _,
            sent_before: _,
        } = input;

        // Expand crm_domains / crm_addresses via the shared helper so the
        // raw AST endpoint and the typed POST stay byte-identical. We
        // discard the scope tag here — the tag is stamped onto
        // [`crate::ast::EmailFilterAst`] by the caller
        // ([`crate::ast::EntityFilterAst::new_from_filters`]).
        let crm_node = expand_crm_scope(crm_domains, crm_addresses)?.map(|(tree, _)| tree);

        fn map_email(s: String) -> Email {
            if let Ok(e) = EmailStr::parse_from_str(&s) {
                return Email::Complete(e.into_owned());
            }
            if looks_like_domain(&s) {
                return Email::Domain(s);
            }
            Email::Partial(s)
        }

        let mapped_senders: Vec<Email> = senders.into_iter().map(map_email).collect();
        let mapped_cc: Vec<Email> = cc.into_iter().map(map_email).collect();
        let mapped_bcc: Vec<Email> = bcc.into_iter().map(map_email).collect();
        let mapped_recipients: Vec<Email> = recipients.into_iter().map(map_email).collect();

        let sender_nodes = mapped_senders
            .into_iter()
            .expand(EmailLiteral::Sender, Expr::or);
        let cc_nodes = mapped_cc.into_iter().expand(EmailLiteral::Cc, Expr::or);
        let bcc_nodes = mapped_bcc.into_iter().expand(EmailLiteral::Bcc, Expr::or);
        let recipient_nodes = mapped_recipients
            .into_iter()
            .expand(EmailLiteral::Recipient, Expr::or);

        let thread_id_nodes = email_thread_ids
            .iter()
            .map(|s| Uuid::parse_str(s))
            .try_expand(|r| r.map(EmailLiteral::ThreadId), Expr::or)?;

        let owner_nodes = link_ids
            .iter()
            .map(|s| Uuid::parse_str(s))
            .try_expand(|r| r.map(EmailLiteral::Owner), Expr::or)?;

        let project_id_nodes = project_ids
            .into_iter()
            .expand(EmailLiteral::ProjectId, Expr::or);

        let importance_node = importance.map(|imp| Expr::Literal(EmailLiteral::Importance(imp)));
        let notification_state_node = notification_filters
            .into_unique_states()
            .into_iter()
            .map(|state| Expr::Literal(EmailLiteral::NotificationState(state)))
            .reduce(Expr::or);
        let shared_node = if shared.is_default() {
            None
        } else {
            Some(Expr::Literal(EmailLiteral::Shared(shared)))
        };
        let calendar_only_node = calendar_only
            .filter(|v| *v)
            .map(|v| Expr::Literal(EmailLiteral::CalendarOnly(v)));
        let mut attachment_kinds: Vec<AttachmentKind> = Vec::new();
        for kind in attachments {
            if !attachment_kinds.contains(&kind) {
                attachment_kinds.push(kind);
            }
        }
        let attachment_node = attachment_kinds
            .into_iter()
            .expand(EmailLiteral::Attachment, Expr::or);

        Ok([
            sender_nodes,
            cc_nodes,
            bcc_nodes,
            recipient_nodes,
            thread_id_nodes,
            owner_nodes,
            project_id_nodes,
            importance_node,
            is_read.map(|read| Expr::val(EmailLiteral::Read(read))),
            notification_state_node,
            done.map(|done| Expr::val(EmailLiteral::InboxVisible(!done))),
            shared_node,
            crm_node,
            calendar_only_node,
            attachment_node,
        ]
        .into_iter()
        .fold_with(Expr::and))
    }
}

/// Builds an OR-tree over all four address directions for a single [`Email`].
/// Used by `crm_domains` / `crm_addresses` expansion so a single CRM literal
/// matches a thread regardless of which header field the participant appears in.
fn any_direction(e: Email) -> Expr<EmailLiteral> {
    Expr::or(
        Expr::or(
            Expr::Literal(EmailLiteral::Sender(e.clone())),
            Expr::Literal(EmailLiteral::Cc(e.clone())),
        ),
        Expr::or(
            Expr::Literal(EmailLiteral::Bcc(e.clone())),
            Expr::Literal(EmailLiteral::Recipient(e)),
        ),
    )
}

/// Expand the typed `crm_domains` / `crm_addresses` lists into:
///   1. an AST subtree of any-direction OR literals to AND into the
///      email filter, and
///   2. the [`crate::ast::CrmScope`] tag that downstream consumers
///      ([`crate::ast::EmailFilterAst::crm_scope`]) use for
///      authorization + candidate-set widening.
///
/// Returns `Ok(None)` when both lists are empty. Returns
/// [`ExpandErr::CrmDomainsAndAddressesMutuallyExclusive`] when both are
/// non-empty. Each value is validated:
///   * domains — must pass [`looks_like_domain`].
///   * addresses — must parse as a fully-qualified [`EmailStr`].
///
/// Used by [`EmailFilters::expand_ast`] (typed POST path, scope
/// discarded — see [`crate::ast::EntityFilterAst::new_from_filters`]), the
/// raw AST endpoint's `into_entity_ast` (typed fields alongside the freeform
/// AST), the GraphQL `crmScope` input (tree discarded) and
/// [`require_crm_scope`], which the email service applies to every scoped read.
pub fn expand_crm_scope(
    crm_domains: Vec<String>,
    crm_addresses: Vec<String>,
) -> Result<Option<(Expr<EmailLiteral>, crate::ast::CrmScope)>, ExpandErr> {
    if !crm_domains.is_empty() && !crm_addresses.is_empty() {
        return Err(ExpandErr::CrmDomainsAndAddressesMutuallyExclusive);
    }

    if !crm_domains.is_empty() {
        let lowercased: Vec<String> = crm_domains.into_iter().map(|s| s.to_lowercase()).collect();
        let tree = lowercased
            .iter()
            .map(|d| -> Result<Expr<EmailLiteral>, ExpandErr> {
                if !looks_like_domain(d) {
                    return Err(ExpandErr::InvalidCrmDomain(d.clone()));
                }
                Ok(any_direction(Email::Domain(d.clone())))
            })
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .reduce(Expr::or)
            .expect("non-empty list yields some node");
        Ok(Some((tree, crate::ast::CrmScope::Domains(lowercased))))
    } else if !crm_addresses.is_empty() {
        let lowercased: Vec<String> = crm_addresses
            .into_iter()
            .map(|s| s.to_lowercase())
            .collect();
        let tree = lowercased
            .iter()
            .map(|s| -> Result<Expr<EmailLiteral>, ExpandErr> {
                let parsed = EmailStr::parse_from_str(s)
                    .map_err(|_| ExpandErr::InvalidCrmAddress(s.clone()))?
                    .into_owned();
                Ok(any_direction(Email::Complete(parsed)))
            })
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .reduce(Expr::or)
            .expect("non-empty list yields some node");
        Ok(Some((tree, crate::ast::CrmScope::Addresses(lowercased))))
    } else {
        Ok(None)
    }
}

/// `tree` restricted to the records `scope` names: the scope's any-direction
/// tree ANDed in, unless `tree` already has it as a conjunct, as the typed
/// filters build it.
///
/// A read with the scope tag must match the scope's records whatever tree
/// came with the tag: a GraphQL filter and a continuation cursor carry the tag
/// and the tree separately.
pub fn require_crm_scope(
    tree: crate::ast::LiteralTree<EmailLiteral>,
    scope: &crate::ast::CrmScope,
) -> Result<crate::ast::LiteralTree<EmailLiteral>, ExpandErr> {
    let (domains, addresses) = match scope {
        crate::ast::CrmScope::Domains(domains) => (domains.clone(), Vec::new()),
        crate::ast::CrmScope::Addresses(addresses) => (Vec::new(), addresses.clone()),
    };
    let Some((scope_tree, _)) = expand_crm_scope(domains, addresses)? else {
        return Ok(tree);
    };
    Ok(Some(std::sync::Arc::new(match tree {
        Some(tree) if has_conjunct(&tree, &scope_tree) => return Ok(Some(tree)),
        Some(tree) => Expr::and(std::sync::Arc::unwrap_or_clone(tree), scope_tree),
        None => scope_tree,
    })))
}

/// `tree` with one top-level conjunct matching `scope`'s expanded participant
/// tree removed, leaving caller predicates (including any identical caller
/// domain or address predicate).
pub fn without_crm_scope(
    tree: Option<&Expr<EmailLiteral>>,
    scope: &crate::ast::CrmScope,
) -> Result<crate::ast::LiteralTree<EmailLiteral>, ExpandErr> {
    let Some(tree) = tree else {
        return Ok(None);
    };
    let (domains, addresses) = match scope {
        crate::ast::CrmScope::Domains(domains) => (domains.clone(), Vec::new()),
        crate::ast::CrmScope::Addresses(addresses) => (Vec::new(), addresses.clone()),
    };
    let Some((scope_tree, _)) = expand_crm_scope(domains, addresses)? else {
        return Ok(Some(std::sync::Arc::new(tree.clone())));
    };
    let mut removed = false;
    Ok(strip_one_conjunct(tree, &scope_tree, &mut removed).map(std::sync::Arc::new))
}

fn strip_one_conjunct(
    tree: &Expr<EmailLiteral>,
    needle: &Expr<EmailLiteral>,
    removed: &mut bool,
) -> Option<Expr<EmailLiteral>> {
    if *removed {
        return Some(tree.clone());
    }
    if same_scope_tree(tree, needle) {
        *removed = true;
        return None;
    }
    match tree {
        Expr::And(left, right) => {
            // CRM scope expansion (`crmScopedEmail`, `axum_router`, and
            // `require_crm_scope`) appends the scope conjunct on the right, so
            // visit `right` first and preserve any left-hand caller conjuncts.
            let right_out = strip_one_conjunct(right, needle, removed);
            let left_out = strip_one_conjunct(left, needle, removed);
            match (left_out, right_out) {
                (Some(l), Some(r)) => Some(Expr::and(l, r)),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            }
        }
        _ => Some(tree.clone()),
    }
}

/// Whether `needle` is `tree` or one of the operands of its top-level ANDs.
fn has_conjunct(tree: &Expr<EmailLiteral>, needle: &Expr<EmailLiteral>) -> bool {
    same_scope_tree(tree, needle)
        || matches!(tree, Expr::And(left, right)
            if has_conjunct(left, needle) || has_conjunct(right, needle))
}

fn collect_or_leaves<'a>(expr: &'a Expr<EmailLiteral>, out: &mut Vec<&'a EmailLiteral>) -> bool {
    match expr {
        Expr::Or(left, right) => collect_or_leaves(left, out) && collect_or_leaves(right, out),
        Expr::Literal(lit) => {
            out.push(lit);
            true
        }
        Expr::And(_, _) | Expr::Not(_) => false,
    }
}

fn same_scope_literal(a: &EmailLiteral, b: &EmailLiteral) -> bool {
    use EmailLiteral::{Bcc, Cc, Recipient, Sender};
    match (a, b) {
        (Sender(a), Sender(b))
        | (Cc(a), Cc(b))
        | (Bcc(a), Bcc(b))
        | (Recipient(a), Recipient(b)) => match (a, b) {
            (Email::Domain(a), Email::Domain(b)) => a == b,
            (Email::Complete(a), Email::Complete(b)) => a.0.as_ref() == b.0.as_ref(),
            _ => false,
        },
        _ => false,
    }
}

/// Equality over the shapes [`expand_crm_scope`] builds: ORs of direction
/// literals on a domain or a complete address, invariant to OR re-association
/// when deep trees are balanced for transport.
fn same_scope_tree(a: &Expr<EmailLiteral>, b: &Expr<EmailLiteral>) -> bool {
    let (mut a_leaves, mut b_leaves) = (Vec::new(), Vec::new());
    collect_or_leaves(a, &mut a_leaves)
        && collect_or_leaves(b, &mut b_leaves)
        && a_leaves.len() == b_leaves.len()
        && a_leaves
            .into_iter()
            .zip(b_leaves)
            .all(|(x, y)| same_scope_literal(x, y))
}

/// Top-level `ThreadId` disjunctions that pin a query to an explicit id set,
/// paired with the remaining filter expression after stripping those conjuncts.
///
/// Preserves every deduplicated non-nil thread id so SQL orders all candidate
/// rows by `(effective_ts, id)` without silently dropping older or lower UUIDs
/// whose latest message may be the newest match.
pub fn extract_wanted_thread_ids(
    ast: &Expr<EmailLiteral>,
) -> Option<(Vec<Uuid>, Option<Expr<EmailLiteral>>)> {
    fn collect_disjunction(expr: &Expr<EmailLiteral>) -> Option<Vec<Uuid>> {
        let mut stack = vec![expr];
        let mut ids = Vec::new();
        while let Some(node) = stack.pop() {
            match node {
                Expr::Literal(EmailLiteral::ThreadId(id)) => {
                    if !id.is_nil() {
                        ids.push(*id);
                    }
                }
                Expr::Or(left, right) => {
                    stack.push(right);
                    stack.push(left);
                }
                _ => return None,
            }
        }
        let mut seen = std::collections::HashSet::with_capacity(ids.len());
        let deduped: Vec<Uuid> = ids.into_iter().filter(|id| seen.insert(*id)).collect();
        Some(deduped)
    }

    fn split(expr: &Expr<EmailLiteral>) -> (Option<Vec<Uuid>>, Option<Expr<EmailLiteral>>) {
        if let Some(ids) = collect_disjunction(expr) {
            return (Some(ids), None);
        }
        if let Expr::And(left, right) = expr {
            let (left_ids, left_rest) = split(left);
            let (right_ids, right_rest) = split(right);
            let ids = match (left_ids, right_ids) {
                (Some(left_ids), Some(right_ids)) => {
                    let right_set: std::collections::HashSet<Uuid> =
                        right_ids.into_iter().collect();
                    Some(
                        left_ids
                            .into_iter()
                            .filter(|id| right_set.contains(id))
                            .collect(),
                    )
                }
                (Some(ids), None) | (None, Some(ids)) => Some(ids),
                (None, None) => None,
            };
            let rest = match (left_rest, right_rest) {
                (Some(l), Some(r)) => Some(Expr::and(l, r)),
                (Some(r), None) | (None, Some(r)) => Some(r),
                (None, None) => None,
            };
            return (ids, rest);
        }
        (None, Some(expr.clone()))
    }

    let (ids, rest) = split(ast);
    ids.map(|ids| (ids, rest))
}
