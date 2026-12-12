mod address_groups;
mod address_queries;
use super::SqlFragment;
use super::resolve::ResolvedFilters;
pub(super) use address_queries::{
    AddressSuperset, ContactScope, build_address_superset, build_contact_scope,
    build_matching_threads_ctes,
};
use address_queries::{
    BranchFacts, contacts_recipient_branch, contacts_sender_branch, link_scope_fragment,
    matching_contacts_cte_body, push_contact_group,
};
use email_core::models::{PreviewView, PreviewViewStandardLabel};
use filter_ast::Expr;
use item_filters::ast::date::DateLiteral;
use item_filters::ast::email::{AttachmentKind, Email, EmailLiteral, SubjectQuery};
use item_filters::ast::properties::{PropertiesLiteral, PropertyEntityType, PropertyMatchValue};
use recursion::CollapsibleExt;
use uuid::Uuid;

fn date_predicate(col: &str, lit: &DateLiteral) -> SqlFragment {
    let sql = match lit {
        DateLiteral::GreaterThan(dt) => {
            format!("{col} > '{}'::timestamptz", dt.to_rfc3339())
        }
        DateLiteral::LessThan(dt) => {
            format!("{col} < '{}'::timestamptz", dt.to_rfc3339())
        }
        DateLiteral::GreaterThanOrEqual(dt) => {
            format!("{col} >= '{}'::timestamptz", dt.to_rfc3339())
        }
        DateLiteral::LessThanOrEqual(dt) => {
            format!("{col} <= '{}'::timestamptz", dt.to_rfc3339())
        }
    };
    SqlFragment::raw(sql)
}

/// True when the candidate stage must apply the email tree itself. Subject is
/// message-level but has no address-index pushdown, so outside the ordered
/// subject subscan the candidate EXISTS mirrors it; otherwise the candidate
/// LIMIT counts threads the lateral drops.
pub(super) fn has_thread_literals(ast: &Expr<EmailLiteral>) -> bool {
    ast.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) | filter_ast::ExprFrame::Or(a, b) => a || b,
        filter_ast::ExprFrame::Not(a) => a,
        filter_ast::ExprFrame::Literal(
            EmailLiteral::Subject(_)
            | EmailLiteral::ThreadId(_)
            | EmailLiteral::Owner(_)
            | EmailLiteral::ProjectId(_)
            | EmailLiteral::CalendarOnly(_)
            | EmailLiteral::Attachment(_)
            | EmailLiteral::Label(_)
            | EmailLiteral::Importance(_)
            | EmailLiteral::Read(_)
            | EmailLiteral::InboxVisible(_)
            | EmailLiteral::NotificationState(_)
            | EmailLiteral::CreatedAt(_)
            | EmailLiteral::UpdatedAt(_)
            | EmailLiteral::ViewedAt(_)
            | EmailLiteral::Property(_),
        ) => true,
        filter_ast::ExprFrame::Literal(EmailLiteral::Shared(_)) => false,
        filter_ast::ExprFrame::Literal(_) => false,
    })
}

pub(super) fn has_message_literals(ast: &Expr<EmailLiteral>) -> bool {
    ast.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) | filter_ast::ExprFrame::Or(a, b) => a || b,
        filter_ast::ExprFrame::Not(a) => a,
        filter_ast::ExprFrame::Literal(
            EmailLiteral::ThreadId(_)
            | EmailLiteral::Owner(_)
            | EmailLiteral::ProjectId(_)
            | EmailLiteral::Shared(_)
            | EmailLiteral::CalendarOnly(_)
            | EmailLiteral::Attachment(_)
            | EmailLiteral::Label(_)
            | EmailLiteral::Importance(_)
            | EmailLiteral::Read(_)
            | EmailLiteral::InboxVisible(_)
            | EmailLiteral::NotificationState(_)
            | EmailLiteral::CreatedAt(_)
            | EmailLiteral::UpdatedAt(_)
            | EmailLiteral::ViewedAt(_)
            | EmailLiteral::Property(_),
        ) => false,
        filter_ast::ExprFrame::Literal(_) => true,
    })
}

#[derive(Clone, Copy)]
enum AddressKind {
    Sender,
    Cc,
    Bcc,
    Recipient,
}

impl AddressKind {
    fn recipient_type_sql(self) -> Option<&'static str> {
        match self {
            AddressKind::Sender => None,
            AddressKind::Cc => Some("CC"),
            AddressKind::Bcc => Some("BCC"),
            AddressKind::Recipient => Some("TO"),
        }
    }
}

/// Builds a per-message predicate for one address literal, picking the fast
/// path (`m.from_contact_id = $id` / `mr.contact_id = $id`) when the email
/// resolved to a contact id, the LOWER/ILIKE fallback when it's Partial, and
/// `FALSE` when a Complete email has no contact in this link (so any branch
/// referencing it can never match).
fn build_address_predicate_on_m(
    kind: AddressKind,
    email: &Email,
    resolved: &ResolvedFilters,
) -> SqlFragment {
    match (resolved.contact_ids_for(email), email) {
        (Some(contact_ids), _) => match kind {
            AddressKind::Sender => {
                let mut f = SqlFragment::raw("m.from_contact_id = ANY(");
                f.extend(SqlFragment::bind_uuid_array(contact_ids.to_vec()));
                f.push_raw(")");
                f
            }
            _ => {
                let recipient_type = kind.recipient_type_sql().expect("non-sender kind");
                let mut f = SqlFragment::raw(format!(
                    r#"EXISTS (
                    SELECT 1 FROM email_message_recipients mr
                    WHERE mr.message_id = m.id
                    AND mr.recipient_type = '{recipient_type}'
                    AND mr.contact_id = ANY("#,
                ));
                f.extend(SqlFragment::bind_uuid_array(contact_ids.to_vec()));
                f.push_raw(")\n                )");
                f
            }
        },
        (None, Email::Complete(_)) => SqlFragment::raw("FALSE"),
        // Partial: substring match against the full address text. Used for
        // fuzzy "type a fragment" lookups (e.g. searching "jo" → "john@..."
        // and "joe@..."). Rides the trigram index on email_address.
        (None, Email::Partial(s)) => {
            let pattern = format!("%{}%", escape_like_pattern(s));
            build_address_text_match(
                kind,
                "c.email_address ILIKE ",
                pattern,
                resolved.text_match_links(),
                resolved.fenced_text_matches(),
            )
        }
        // Domain: exact match on the domain portion of the address. Backed
        // by the expression index on `LOWER(SPLIT_PART(email_address, '@', 2))`
        // so the lookup is an index seek rather than a trigram substring
        // scan, and there are no false positives like `macro.community`
        // matching the domain `macro.com`.
        (None, Email::Domain(s)) => {
            let domain = s.to_ascii_lowercase();
            build_address_text_match(
                kind,
                "LOWER(SPLIT_PART(c.email_address, '@', 2)) = ",
                domain,
                resolved.text_match_links(),
                resolved.fenced_text_matches(),
            )
        }
    }
}

/// Shared shape for "join `email_contacts`, apply a single bound predicate
/// against `c.*`". `predicate_prefix` is the SQL up to the bind site
/// (e.g. `"c.email_address ILIKE "`), and `bind_value` is the string that
/// gets bound at that position. `link_scope` keeps the match to those
/// inboxes' contacts.
///
/// A recipient match reads the message's recipients by `message_id` alone
/// behind `OFFSET 0` and tests the role outside that fence. With the role
/// as an index condition, Postgres 18 skip-scans
/// `idx_email_message_recipients_contact_id_message_id` once per contact
/// value, hundreds of descents a message, instead of the primary key.
fn build_address_text_match(
    kind: AddressKind,
    predicate_prefix: &str,
    bind_value: String,
    link_scope: Option<&[Uuid]>,
    fenced: bool,
) -> SqlFragment {
    if fenced {
        let mut f = match kind.recipient_type_sql() {
            None => SqlFragment::raw(format!(
                "EXISTS (SELECT 1 FROM (SELECT email_address, link_id FROM email_contacts WHERE id = m.from_contact_id OFFSET 0) c WHERE {predicate_prefix}"
            )),
            Some(recipient_type) => SqlFragment::raw(format!(
                "EXISTS (SELECT 1 FROM (SELECT contact_id, recipient_type FROM email_message_recipients WHERE message_id = m.id OFFSET 0) matched CROSS JOIN LATERAL (SELECT email_address, link_id FROM email_contacts WHERE id = matched.contact_id OFFSET 0) c WHERE matched.recipient_type = '{recipient_type}' AND {predicate_prefix}"
            )),
        };
        f.extend(SqlFragment::bind_string(bind_value));
        f.extend(link_scope_fragment("c", link_scope));
        f.push_raw(")");
        return f;
    }
    match kind {
        AddressKind::Sender => {
            let mut f = SqlFragment::raw(format!(
                r#"EXISTS (
                    SELECT 1 FROM email_contacts c
                    WHERE c.id = m.from_contact_id
                    AND {predicate_prefix}"#
            ));
            f.extend(SqlFragment::bind_string(bind_value));
            f.extend(link_scope_fragment("c", link_scope));
            f.push_raw("\n                )");
            f
        }
        _ => {
            let recipient_type = kind.recipient_type_sql().expect("non-sender kind");
            let mut f = SqlFragment::raw(format!(
                r#"EXISTS (
                    SELECT 1 FROM (
                        SELECT contact_id, recipient_type FROM email_message_recipients
                        WHERE message_id = m.id OFFSET 0
                    ) mr
                    JOIN email_contacts c ON mr.contact_id = c.id
                    WHERE mr.recipient_type = '{recipient_type}'
                    AND {predicate_prefix}"#,
            ));
            f.extend(SqlFragment::bind_string(bind_value));
            f.extend(link_scope_fragment("c", link_scope));
            f.push_raw("\n                )");
            f
        }
    }
}

fn build_message_literal_predicate(
    literal: &EmailLiteral,
    resolved: &ResolvedFilters,
) -> SqlFragment {
    match literal {
        EmailLiteral::Sender(email) => {
            build_address_predicate_on_m(AddressKind::Sender, email, resolved)
        }
        EmailLiteral::Recipient(email) => {
            build_address_predicate_on_m(AddressKind::Recipient, email, resolved)
        }
        EmailLiteral::Cc(email) => build_address_predicate_on_m(AddressKind::Cc, email, resolved),
        EmailLiteral::Bcc(email) => build_address_predicate_on_m(AddressKind::Bcc, email, resolved),
        EmailLiteral::Subject(query) => {
            // The NULL guard keeps NOT Subject(x) matching messages without a
            // subject; matching the bare column keeps its planner statistics.
            let mut f = SqlFragment::raw("(m.subject IS NOT NULL AND m.subject ILIKE ");
            f.extend(subject_pattern(query));
            f.push_raw(")");
            f
        }
        _ => unreachable!("expected a message-level email literal"),
    }
}

fn subject_pattern(query: &SubjectQuery) -> SqlFragment {
    SqlFragment::bind_string(format!("%{}%", escape_like_pattern(query.as_str())))
}

/// `sm.subject ILIKE …` for a Subject literal or an OR of them; `None` for
/// any other subtree.
fn subject_or_tree_on_sm(expr: &Expr<EmailLiteral>) -> Option<SqlFragment> {
    match expr {
        Expr::Or(a, b) => Some(SqlFragment::or(
            subject_or_tree_on_sm(a)?,
            subject_or_tree_on_sm(b)?,
        )),
        Expr::Literal(EmailLiteral::Subject(query)) => {
            let mut f = SqlFragment::raw("sm.subject ILIKE ");
            f.extend(subject_pattern(query));
            Some(f)
        }
        _ => None,
    }
}

/// The subtrees of the top-level AND-chain.
fn top_level_conjuncts(expr: &Expr<EmailLiteral>) -> Vec<&Expr<EmailLiteral>> {
    fn walk<'a>(e: &'a Expr<EmailLiteral>, out: &mut Vec<&'a Expr<EmailLiteral>>) {
        match e {
            Expr::And(a, b) => {
                walk(a, out);
                walk(b, out);
            }
            other => out.push(other),
        }
    }
    let mut out = Vec::new();
    walk(expr, &mut out);
    out
}

/// Index-backed subject match for the ordered candidate scan: a thread must
/// have a message matching every top-level subject term. Unlike the full
/// match it skips mailbox facts, so it stays cheap per candidate. `None`
/// when the tree has no top-level subject term.
pub(super) fn build_subject_prefilter(ast: &Expr<EmailLiteral>) -> Option<SqlFragment> {
    let predicate = top_level_conjuncts(ast)
        .into_iter()
        .filter_map(subject_or_tree_on_sm)
        .reduce(SqlFragment::and)?;
    let mut f = SqlFragment::raw(
        " AND EXISTS (SELECT 1 FROM email_messages sm WHERE sm.thread_id = t.id AND sm.link_id = t.link_id AND ",
    );
    f.extend(predicate);
    f.push_raw(")");
    Some(f)
}

/// Top-level conjuncts with no message-level literal, rendered on `t`; the
/// ordered candidate scan applies them before the full match.
pub(super) fn build_thread_conjunct_filter(
    ast: &Expr<EmailLiteral>,
    sort_ts_field: &str,
) -> SqlFragment {
    thread_conjuncts_sql(ast, sort_ts_field, |_| true)
        .map(SqlFragment::with_and_prefix)
        .unwrap_or_else(SqlFragment::empty)
}

/// [`build_thread_conjunct_filter`] without the label tree
/// [`build_label_superset`] reads: the owned read's inbox windows walk a
/// set number of threads, so the label match runs on each walked thread
/// ([`build_label_tree_predicate`]) instead of stretching the window.
pub(super) fn build_thread_conjunct_filter_without_labels(
    ast: &Expr<EmailLiteral>,
    sort_ts_field: &str,
) -> SqlFragment {
    thread_conjuncts_sql(ast, sort_ts_field, |term| !is_label_tree(term))
        .map(SqlFragment::with_and_prefix)
        .unwrap_or_else(SqlFragment::empty)
}

/// The label tree of [`build_label_superset`] as a predicate on `t`.
pub(super) fn build_label_tree_predicate(
    ast: &Expr<EmailLiteral>,
    sort_ts_field: &str,
) -> SqlFragment {
    thread_conjuncts_sql(ast, sort_ts_field, is_label_tree)
        .unwrap_or_else(|| SqlFragment::raw("TRUE"))
}

fn thread_conjuncts_sql(
    ast: &Expr<EmailLiteral>,
    sort_ts_field: &str,
    keep: impl Fn(&Expr<EmailLiteral>) -> bool,
) -> Option<SqlFragment> {
    top_level_conjuncts(ast)
        .into_iter()
        .filter(|term| !has_message_literals(term) && keep(term))
        .map(|term| {
            term.collapse_frames(|frame| match frame {
                filter_ast::ExprFrame::And(a, b) => SqlFragment::and(a, b),
                filter_ast::ExprFrame::Or(a, b) => SqlFragment::or(a, b),
                filter_ast::ExprFrame::Not(a) => SqlFragment::not(a),
                filter_ast::ExprFrame::Literal(literal) => {
                    build_thread_literal_predicate(&literal, sort_ts_field, "t", "uh")
                }
            })
        })
        .reduce(SqlFragment::and)
}

fn build_thread_literal_predicate(
    literal: &EmailLiteral,
    sort_ts_field: &str,
    thread_alias: &str,
    history_alias: &str,
) -> SqlFragment {
    match literal {
        EmailLiteral::ThreadId(id) => {
            let mut f = SqlFragment::raw(format!("{thread_alias}.id = "));
            f.extend(SqlFragment::bind_uuid(*id));
            f
        }
        EmailLiteral::Owner(id) => {
            let mut f = SqlFragment::raw(format!("{thread_alias}.link_id = "));
            f.extend(SqlFragment::bind_uuid(*id));
            f
        }
        EmailLiteral::ProjectId(id) => {
            let mut f = SqlFragment::raw(format!("{thread_alias}.project_id = "));
            f.extend(SqlFragment::bind_string(id.clone()));
            f
        }
        // Denormalized flag maintained at attachment ingest — deriving this
        // from email_attachments at query time is prohibitively slow.
        EmailLiteral::CalendarOnly(true) => {
            SqlFragment::raw(format!("{thread_alias}.has_calendar_attachment"))
        }
        EmailLiteral::CalendarOnly(false) => SqlFragment::raw("TRUE"),
        // Denormalized flags maintained with has_calendar_attachment.
        EmailLiteral::Attachment(kind) => SqlFragment::raw(format!(
            "{thread_alias}.{}",
            match kind {
                AttachmentKind::Pdf => "has_pdf_attachment",
                AttachmentKind::Image => "has_image_attachment",
                AttachmentKind::Document => "has_document_attachment",
            }
        )),
        // A message of the thread carries the label, read through the effective
        // view so a label changed in Macro counts before the provider confirms
        // it. A label lives in one inbox, so requiring the thread's inbox to be
        // the viewer's own or managed one keeps the inbox a thread was shared
        // from from matching.
        EmailLiteral::Label(id) => {
            let mut f = SqlFragment::raw(format!(
                "(EXISTS (SELECT 1 FROM email_labels l JOIN email_messages lm ON lm.thread_id = {thread_alias}.id AND lm.link_id = l.link_id WHERE l.id = "
            ));
            f.extend(SqlFragment::bind_uuid(*id));
            f.push_raw(format!(
                " AND {LABEL_NOT_BEING_DELETED} AND {MESSAGE_CARRIES_LABEL}) AND {thread_alias}.link_id = "
            ));
            f.extend(viewer_links());
            f.push_raw(")");
            f
        }
        // Denormalized importance flag maintained by update_thread_metadata
        // (sync_thread_signal_flag) and the email_filters resync fan-out.
        EmailLiteral::Importance(true) => SqlFragment::raw(format!("{thread_alias}.is_signal")),
        EmailLiteral::Importance(false) => {
            SqlFragment::raw(format!("(NOT {thread_alias}.is_signal)"))
        }
        EmailLiteral::CreatedAt(lit) => date_predicate(&format!("{thread_alias}.created_at"), lit),
        EmailLiteral::UpdatedAt(lit) => date_predicate(sort_ts_field, lit),
        EmailLiteral::ViewedAt(lit) => date_predicate(&format!("{history_alias}.updated_at"), lit),
        EmailLiteral::Property(lit) => build_thread_property_predicate(lit, thread_alias),
        EmailLiteral::Read(true) => SqlFragment::raw(format!("{thread_alias}.is_read = TRUE")),
        EmailLiteral::Read(false) => SqlFragment::raw(format!("{thread_alias}.is_read = FALSE")),
        EmailLiteral::InboxVisible(visible) => SqlFragment::raw(format!(
            "{thread_alias}.inbox_visible = {}",
            if *visible { "TRUE" } else { "FALSE" }
        )),
        // These literals are handled outside the thread/message predicate.
        EmailLiteral::NotificationState(state) => {
            let mut f = SqlFragment::raw(format!(
                "EXISTS (SELECT 1 FROM notification n JOIN user_notification un ON un.notification_id = n.id WHERE n.event_item_type = 'email_thread' AND n.event_item_id = {thread_alias}.id::text AND un.deleted_at IS NULL AND un.user_id = "
            ));
            f.extend(SqlFragment::bind_viewer());
            f.push_raw(" AND un.state = ");
            f.extend(SqlFragment::bind_string(state.as_str()));
            f.push_raw("::notification_state)");
            f
        }
        EmailLiteral::Shared(_) => SqlFragment::raw("TRUE"),
        EmailLiteral::Sender(_)
        | EmailLiteral::Cc(_)
        | EmailLiteral::Bcc(_)
        | EmailLiteral::Recipient(_)
        | EmailLiteral::Subject(_) => unreachable!("expected a thread-level email literal"),
    }
}

/// Builds the full filter for one candidate `(thread, message)` pair. Keeping
/// the original boolean tree inside one correlated message probe preserves
/// single-message semantics through mixed-level OR and NOT expressions.
fn build_candidate_pair_predicate(
    ast: &Expr<EmailLiteral>,
    sort_ts_field: &str,
    resolved: &ResolvedFilters,
) -> SqlFragment {
    if let Some(literals) = flatten_or_tree_of_address_literals(ast) {
        return address_groups::message_predicate(literals, resolved);
    }
    ast.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => SqlFragment::and(a, b),
        filter_ast::ExprFrame::Or(a, b) => SqlFragment::or(a, b),
        filter_ast::ExprFrame::Not(a) => SqlFragment::not(a),
        filter_ast::ExprFrame::Literal(literal) => match literal {
            EmailLiteral::Sender(_)
            | EmailLiteral::Cc(_)
            | EmailLiteral::Bcc(_)
            | EmailLiteral::Recipient(_)
            | EmailLiteral::Subject(_) => build_message_literal_predicate(&literal, resolved),
            _ => build_thread_literal_predicate(&literal, sort_ts_field, "t", "uh"),
        },
    })
}

/// Lowers a thread-level literal inside the per-message LATERAL as a scalar
/// correlated predicate. A scalar subquery intentionally preserves SQL NULL
/// semantics under NOT (notably for threads without a ViewedAt history row).
fn build_correlated_thread_predicate(literal: &EmailLiteral, sort_ts_field: &str) -> SqlFragment {
    if matches!(literal, EmailLiteral::Shared(_)) {
        return SqlFragment::raw("TRUE");
    }

    let thread_alias = "email_filter_thread";
    let history_alias = "email_filter_history";
    let correlated_sort_ts_field = sort_ts_field.replace("t.", &format!("{thread_alias}."));
    let predicate = build_thread_literal_predicate(
        literal,
        &correlated_sort_ts_field,
        thread_alias,
        history_alias,
    );

    let mut f = SqlFragment::raw("(SELECT ");
    f.extend(predicate);
    f.push_raw(format!(" FROM email_threads {thread_alias}"));
    if matches!(literal, EmailLiteral::ViewedAt(_)) {
        f.push_raw(format!(
            " LEFT JOIN email_user_history {history_alias} \
             ON {history_alias}.thread_id = {thread_alias}.id \
             AND {history_alias}.link_id = {thread_alias}.link_id"
        ));
    }
    f.push_raw(format!(" WHERE {thread_alias}.id = m.thread_id)"));
    f
}

pub(super) fn build_message_email_filter(
    ast: &Expr<EmailLiteral>,
    resolved: &ResolvedFilters,
    sort_ts_field: &str,
) -> SqlFragment {
    if let Some(literals) = flatten_or_tree_of_address_literals(ast) {
        return address_groups::message_predicate(literals, resolved).with_and_prefix();
    }
    let fragment = ast.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => SqlFragment::and(a, b),
        filter_ast::ExprFrame::Or(a, b) => SqlFragment::or(a, b),
        filter_ast::ExprFrame::Not(a) => SqlFragment::not(a),
        filter_ast::ExprFrame::Literal(literal) => match literal {
            EmailLiteral::Sender(_)
            | EmailLiteral::Cc(_)
            | EmailLiteral::Bcc(_)
            | EmailLiteral::Recipient(_)
            | EmailLiteral::Subject(_) => build_message_literal_predicate(&literal, resolved),
            _ => build_correlated_thread_predicate(&literal, sort_ts_field),
        },
    });

    fragment.with_and_prefix()
}

/// True if the AST contains any address-typed literal (Sender/Cc/Bcc/Recipient).
pub(super) fn has_address_literals(ast: &Expr<EmailLiteral>) -> bool {
    ast.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) | filter_ast::ExprFrame::Or(a, b) => a || b,
        filter_ast::ExprFrame::Not(a) => a,
        filter_ast::ExprFrame::Literal(
            EmailLiteral::Sender(_)
            | EmailLiteral::Cc(_)
            | EmailLiteral::Bcc(_)
            | EmailLiteral::Recipient(_),
        ) => true,
        filter_ast::ExprFrame::Literal(_) => false,
    })
}

/// True if the subtree contains only address literals (Sender/Cc/Bcc/Recipient)
/// composed via And/Or/Not. Used to decide whether a top-level conjunct can be
/// safely pushed into the candidate-thread pre-filter without risking false
/// negatives (e.g., `Sender(X) OR CalendarOnly(true)` cannot be reduced to just
/// `Sender(X)` at the candidate stage).
fn is_pure_address_subtree(expr: &Expr<EmailLiteral>) -> bool {
    expr.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) | filter_ast::ExprFrame::Or(a, b) => a && b,
        filter_ast::ExprFrame::Not(a) => a,
        filter_ast::ExprFrame::Literal(
            EmailLiteral::Sender(_)
            | EmailLiteral::Cc(_)
            | EmailLiteral::Bcc(_)
            | EmailLiteral::Recipient(_),
        ) => true,
        filter_ast::ExprFrame::Literal(_) => false,
    })
}

/// Walks the top-level AND-chain and returns subtrees that are pure-address.
/// Non-pure subtrees (e.g. `Or(Sender, Importance)`) are skipped because pushing
/// them into the candidate-thread filter would change semantics.
fn extract_address_only_conjuncts(expr: &Expr<EmailLiteral>) -> Vec<&Expr<EmailLiteral>> {
    fn walk<'a>(e: &'a Expr<EmailLiteral>, out: &mut Vec<&'a Expr<EmailLiteral>>) {
        match e {
            Expr::And(a, b) => {
                walk(a, out);
                walk(b, out);
            }
            other => {
                if is_pure_address_subtree(other) {
                    out.push(other);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(expr, &mut out);
    out
}

/// Builds the per-message address predicate over the same `m` aliases the
/// LATERAL uses, with resolved contact ids substituted in. Caller guarantees
/// the input is a pure-address subtree.
fn build_address_message_predicate(
    expr: &Expr<EmailLiteral>,
    resolved: &ResolvedFilters,
) -> SqlFragment {
    if let Some(literals) = flatten_or_tree_of_address_literals(expr) {
        return address_groups::message_predicate(literals, resolved);
    }
    expr.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => SqlFragment::and(a, b),
        filter_ast::ExprFrame::Or(a, b) => SqlFragment::or(a, b),
        filter_ast::ExprFrame::Not(a) => SqlFragment::not(a),

        filter_ast::ExprFrame::Literal(EmailLiteral::Sender(email)) => {
            build_address_predicate_on_m(AddressKind::Sender, &email, resolved)
        }
        filter_ast::ExprFrame::Literal(EmailLiteral::Recipient(email)) => {
            build_address_predicate_on_m(AddressKind::Recipient, &email, resolved)
        }
        filter_ast::ExprFrame::Literal(EmailLiteral::Cc(email)) => {
            build_address_predicate_on_m(AddressKind::Cc, &email, resolved)
        }
        filter_ast::ExprFrame::Literal(EmailLiteral::Bcc(email)) => {
            build_address_predicate_on_m(AddressKind::Bcc, &email, resolved)
        }

        filter_ast::ExprFrame::Literal(_) => SqlFragment::raw("TRUE"),
    })
}

/// Exclude absent messages, and trash outside its explicit folder.
fn build_trash_check(resolved: &ResolvedFilters) -> SqlFragment {
    build_mailbox_facts_check(resolved, None)
}

/// The trash check, also requiring `view_fact` from the same
/// `email_message_mailbox_facts` row. Each probe of that view rebuilds the
/// message's facts from its labels and pending state, so a view's own fact
/// shares the trash check's probe instead of adding a second one.
fn build_mailbox_facts_check(resolved: &ResolvedFilters, view_fact: Option<&str>) -> SqlFragment {
    let mut predicate = String::from("mf.is_present");
    if !resolved.include_trash {
        predicate.push_str(" AND NOT mf.in_trash");
    }
    if let Some(fact) = view_fact {
        predicate.push_str(" AND ");
        predicate.push_str(fact);
    }
    SqlFragment::raw(format!(
        "EXISTS (SELECT 1 FROM email_message_mailbox_facts mf WHERE mf.id = m.id AND {predicate})"
    ))
}

/// True when the AST contains at least one pure-address top-level
/// AND-conjunct, i.e. the candidate WHERE will reference `matching_threads`.
/// Callers use this to decide whether to emit the CTE definition.
pub(super) fn wants_address_pushdown(ast: &Expr<EmailLiteral>) -> bool {
    !extract_address_only_conjuncts(ast).is_empty()
}

/// Emits the `AND t.id IN (SELECT thread_id FROM matching_threads)` fragment
/// pushed into the candidate-thread WHERE. The CTE itself is built by
/// `build_matching_threads_ctes` and pasted into the top-level `WITH …`
/// chain. Returns empty when there are no pure-address conjuncts to push.
pub(super) fn build_thread_address_filter(ast: &Expr<EmailLiteral>) -> SqlFragment {
    if !wants_address_pushdown(ast) {
        return SqlFragment::empty();
    }
    SqlFragment::raw(" AND t.id IN (SELECT thread_id FROM matching_threads)")
}

/// True when the candidate WHERE must mirror the CROSS JOIN LATERAL's
/// message match via a correlated EXISTS rather than the address-only
/// `matching_threads` CTE. That's the case when the lateral applies a
/// per-message filter the address CTE doesn't model — a non-empty
/// view-level message filter (Starred / Drafts / Important / …). Without
/// this, the candidate `LIMIT` counts threads that the lateral later
/// drops, so the page under-fills while still emitting a cursor.
pub(super) fn wants_message_exists_pushdown(view: &PreviewView) -> bool {
    view_mailbox_fact(view).is_some() || !build_view_message_filter(view).is_empty()
}

/// Builds the candidate-stage mirror of the lateral message match:
/// `AND EXISTS (SELECT 1 FROM email_messages m WHERE m.thread_id = t.id AND <lateral predicate>)`.
/// A thread enters the candidate set iff it has a message the lateral will
/// surface — making the `LIMIT` count real results.
pub(super) fn build_thread_message_exists_filter(
    ast: &Expr<EmailLiteral>,
    view: &PreviewView,
    resolved: &ResolvedFilters,
) -> SqlFragment {
    let mut f = SqlFragment::raw(
        " AND EXISTS (SELECT 1 FROM email_messages m WHERE m.thread_id = t.id AND ",
    );
    f.extend(build_preview_message_predicate(ast, view, resolved));
    f.push_raw(")");
    f
}

/// The predicate on `m` a thread's preview message must satisfy: present,
/// outside trash unless the view is Trash, the view's mailbox fact and
/// message filter, and the message-level email filter.
pub(super) fn build_preview_message_predicate(
    ast: &Expr<EmailLiteral>,
    view: &PreviewView,
    resolved: &ResolvedFilters,
) -> SqlFragment {
    let mut f = build_mailbox_facts_check(resolved, view_mailbox_fact(view));
    f.extend(build_view_message_filter(view));
    if has_message_literals(ast) {
        f.extend(build_message_email_filter(
            ast,
            resolved,
            get_sort_timestamp_field(view),
        ));
    }
    f
}

/// If `expr` is a flat OR-tree (no AND, no NOT) of single positive
/// address literals, returns the list of `(kind, email)` leaves. Otherwise
/// `None` — caller must use the combined-predicate path. UNION-of-branches
/// is only correct for OR-trees: each branch contributes thread_ids
/// independently and the union of branches matches the OR semantics.
fn flatten_or_tree_of_address_literals(
    expr: &Expr<EmailLiteral>,
) -> Option<Vec<(AddressKind, &Email)>> {
    fn walk<'a>(e: &'a Expr<EmailLiteral>, out: &mut Vec<(AddressKind, &'a Email)>) -> bool {
        match e {
            Expr::Or(a, b) => walk(a, out) && walk(b, out),
            Expr::Literal(EmailLiteral::Sender(email)) => {
                out.push((AddressKind::Sender, email));
                true
            }
            Expr::Literal(EmailLiteral::Cc(email)) => {
                out.push((AddressKind::Cc, email));
                true
            }
            Expr::Literal(EmailLiteral::Bcc(email)) => {
                out.push((AddressKind::Bcc, email));
                true
            }
            Expr::Literal(EmailLiteral::Recipient(email)) => {
                out.push((AddressKind::Recipient, email));
                true
            }
            _ => false,
        }
    }
    let mut out = Vec::new();
    if walk(expr, &mut out) {
        Some(out)
    } else {
        None
    }
}

/// Which roles (sender / TO / CC / BCC) one address predicate was requested
/// in across the OR-tree. Merging roles lets the CTE emit a single recipient
/// branch per address instead of one per role.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct AddressKinds {
    sender: bool,
    to: bool,
    cc: bool,
    bcc: bool,
}

impl AddressKinds {
    fn add(&mut self, kind: AddressKind) {
        match kind {
            AddressKind::Sender => self.sender = true,
            AddressKind::Recipient => self.to = true,
            AddressKind::Cc => self.cc = true,
            AddressKind::Bcc => self.bcc = true,
        }
    }

    fn any_recipient(&self) -> bool {
        self.to || self.cc || self.bcc
    }

    /// ` AND mr.recipient_type …` for the requested recipient roles. Empty
    /// when all three are present — TO/CC/BCC is the whole enum, so the
    /// filter would be a no-op. Only meaningful when `any_recipient()`.
    fn recipient_type_sql(&self) -> String {
        let mut types = Vec::new();
        if self.to {
            types.push("'TO'");
        }
        if self.cc {
            types.push("'CC'");
        }
        if self.bcc {
            types.push("'BCC'");
        }
        match types.len() {
            3 => String::new(),
            1 => format!(" AND mr.recipient_type = {}", types[0]),
            _ => format!(" AND mr.recipient_type IN ({})", types.join(", ")),
        }
    }
}

/// True when the tree's only top-level term with a message literal is its
/// address conjunct, so the preview pick drops a streamed thread only when
/// none of its messages the view shows involve the addresses.
pub(super) fn only_address_message_terms(ast: &Expr<EmailLiteral>) -> bool {
    top_level_conjuncts(ast)
        .into_iter()
        .filter(|term| has_message_literals(term))
        .count()
        == 1
}

/// The inboxes named by top-level `Owner` conjuncts: a thread outside any
/// of them can't match the tree.
pub(super) fn top_level_owners(ast: &Expr<EmailLiteral>) -> Vec<Uuid> {
    top_level_conjuncts(ast)
        .into_iter()
        .filter_map(|term| match term {
            Expr::Literal(EmailLiteral::Owner(link_id)) => Some(*link_id),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
impl address_queries::MatchingThreadsCtes {
    /// Debug SQL over the hoisted CTEs plus the `matching_threads` body, in
    /// emission order. Bind numbering restarts per fragment.
    pub(super) fn to_debug_sql(&self) -> String {
        let mut out = String::new();
        for (name, body) in &self.contact_ctes {
            out.push_str(name);
            out.push_str(" AS MATERIALIZED (");
            out.push_str(&body.to_debug_sql());
            out.push_str(")\n");
        }
        out.push_str(&self.body.to_debug_sql());
        out
    }

    pub(super) fn has_bind_string(&self, expected: &str) -> bool {
        self.contact_ctes
            .iter()
            .any(|(_, b)| b.has_bind_string(expected))
            || self.body.has_bind_string(expected)
    }

    pub(super) fn has_bind_uuid(&self, expected: &Uuid) -> bool {
        self.contact_ctes
            .iter()
            .any(|(_, b)| b.has_bind_uuid(expected))
            || self.body.has_bind_uuid(expected)
    }

    pub(super) fn has_no_raw_containing(&self, needle: &str) -> bool {
        self.contact_ctes
            .iter()
            .all(|(_, b)| b.has_no_raw_containing(needle))
            && self.body.has_no_raw_containing(needle)
    }
}

/// Builds thread-level SQL WHERE conditions. When the tree contains message
/// literals, the complete expression is evaluated inside one correlated
/// message predicate instead of replacing those literals with `TRUE`.
pub(super) fn build_thread_email_filter(
    ast: &Expr<EmailLiteral>,
    sort_ts_field: &str,
    resolved: &ResolvedFilters,
) -> SqlFragment {
    let fragment = if has_message_literals(ast) {
        let mut f = SqlFragment::raw(
            "EXISTS (SELECT 1 FROM email_messages m WHERE m.thread_id = t.id AND ",
        );
        f.extend(build_trash_check(resolved));
        f.push_raw(" AND ");
        f.extend(build_candidate_pair_predicate(ast, sort_ts_field, resolved));
        f.push_raw(")");
        f
    } else {
        ast.collapse_frames(|frame| match frame {
            filter_ast::ExprFrame::And(a, b) => SqlFragment::and(a, b),
            filter_ast::ExprFrame::Or(a, b) => SqlFragment::or(a, b),
            filter_ast::ExprFrame::Not(a) => SqlFragment::not(a),
            filter_ast::ExprFrame::Literal(literal) => {
                build_thread_literal_predicate(&literal, sort_ts_field, "t", "uh")
            }
        })
    };

    fragment.with_and_prefix()
}

/// Entity-property predicate for a candidate thread: EXISTS against
/// `entity_properties` keyed on the thread id. A literal typed to a
/// non-thread entity can never match a thread, so it renders FALSE.
fn build_thread_property_predicate(lit: &PropertiesLiteral, thread_alias: &str) -> SqlFragment {
    if lit
        .entity_type
        .is_some_and(|et| et != PropertyEntityType::Thread)
    {
        return SqlFragment::raw("FALSE");
    }
    let mut f = SqlFragment::raw(format!(
        r#"EXISTS (
                SELECT 1 FROM entity_properties ep_prop
                WHERE ep_prop.entity_id = {thread_alias}.id::text
                AND ep_prop.entity_type = 'THREAD'
                AND ep_prop.property_definition_id = "#,
    ));
    f.extend(SqlFragment::bind_uuid(lit.property_definition_id));
    match &lit.value {
        PropertyMatchValue::DateRange(_) | PropertyMatchValue::OptionGroup(_) => {
            return SqlFragment::raw("FALSE");
        }
        PropertyMatchValue::SelectOption(option_id) => {
            f.push_raw(" AND ep_prop.values->'value' ? ");
            f.extend(SqlFragment::bind_string(option_id.to_string()));
        }
        PropertyMatchValue::EntityRef(entity_id) => {
            f.push_raw(" AND ep_prop.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', ");
            f.extend(SqlFragment::bind_string(entity_id.to_string()));
            f.push_raw("::text))");
        }
    }
    f.push_raw(
        r#"
            )"#,
    );
    f
}

/// Escapes special characters in LIKE patterns to prevent SQL injection
pub(super) fn escape_like_pattern(s: &str) -> String {
    s.replace('\\', r"\\")
        .replace('%', r"\%")
        .replace('_', r"\_")
}

/// Builds thread-level WHERE conditions based on the view type
pub(super) fn build_view_thread_filter(view: &PreviewView) -> SqlFragment {
    match view {
        PreviewView::StandardLabel(PreviewViewStandardLabel::Inbox) => SqlFragment::raw(
            " AND t.inbox_visible = TRUE AND (t.latest_inbound_message_ts IS NOT NULL OR t.reminder_returned_at IS NOT NULL)",
        ),
        PreviewView::StandardLabel(PreviewViewStandardLabel::Sent) => {
            SqlFragment::raw(" AND t.latest_outbound_message_ts IS NOT NULL")
        }
        PreviewView::StandardLabel(PreviewViewStandardLabel::Drafts)
        | PreviewView::StandardLabel(PreviewViewStandardLabel::Starred)
        | PreviewView::StandardLabel(PreviewViewStandardLabel::All)
        | PreviewView::StandardLabel(PreviewViewStandardLabel::Spam)
        | PreviewView::StandardLabel(PreviewViewStandardLabel::Trash)
        | PreviewView::StandardLabel(PreviewViewStandardLabel::Important)
        | PreviewView::UserLabel(_) => SqlFragment::empty(),
        PreviewView::StandardLabel(PreviewViewStandardLabel::Other) => {
            SqlFragment::raw(" AND t.inbox_visible = TRUE")
        }
    }
}

/// The `email_message_mailbox_facts` condition that defines a view's
/// messages, checked in the same probe as presence and trash.
fn view_mailbox_fact(view: &PreviewView) -> Option<&'static str> {
    match view {
        PreviewView::StandardLabel(PreviewViewStandardLabel::All) => Some("NOT mf.in_junk"),
        PreviewView::StandardLabel(PreviewViewStandardLabel::Spam) => Some("mf.in_junk"),
        PreviewView::StandardLabel(PreviewViewStandardLabel::Trash) => Some("mf.in_trash"),
        PreviewView::StandardLabel(PreviewViewStandardLabel::Other) => Some("mf.provider_is_other"),
        _ => None,
    }
}

/// Builds the message-level WHERE conditions a view adds beyond its
/// mailbox fact (see [`view_mailbox_fact`]).
pub(super) fn build_view_message_filter(view: &PreviewView) -> SqlFragment {
    match view {
        PreviewView::StandardLabel(
            PreviewViewStandardLabel::Inbox
            | PreviewViewStandardLabel::All
            | PreviewViewStandardLabel::Spam
            | PreviewViewStandardLabel::Trash
            | PreviewViewStandardLabel::Other,
        ) => SqlFragment::empty(),
        PreviewView::StandardLabel(PreviewViewStandardLabel::Sent) => {
            SqlFragment::raw(" AND m.is_sent = TRUE")
        }
        PreviewView::StandardLabel(PreviewViewStandardLabel::Drafts) => {
            SqlFragment::raw(" AND m.is_draft = TRUE")
        }
        PreviewView::StandardLabel(PreviewViewStandardLabel::Starred) => {
            SqlFragment::raw(" AND m.is_starred = TRUE AND m.is_draft = FALSE")
        }
        PreviewView::StandardLabel(PreviewViewStandardLabel::Important) => SqlFragment::raw(
            r#" AND (
                    m.is_draft = TRUE
                    OR EXISTS (
                        SELECT 1 FROM email_message_mailbox_facts mf
                        WHERE mf.id = m.id AND mf.provider_is_important
                    )
                )"#,
        ),
        PreviewView::UserLabel(label_name) => {
            let mut f = SqlFragment::raw(
                r#" AND EXISTS (
                    SELECT 1 FROM email_effective_message_labels ml
                    JOIN email_labels l ON ml.label_id = l.id
                    WHERE ml.message_id = m.id
                    AND l.name = "#,
            );
            f.extend(SqlFragment::bind_string(label_name.clone()));
            f.push_raw(
                r#"
                    AND l.link_id = t.link_id
                )"#,
            );
            f
        }
    }
}

/// Returns the appropriate timestamp field to use for sorting based on the view
pub(super) fn get_sort_timestamp_field(view: &PreviewView) -> &'static str {
    match view {
        PreviewView::StandardLabel(
            PreviewViewStandardLabel::Spam | PreviewViewStandardLabel::Trash,
        ) => "folder.latest_folder_message_ts",
        PreviewView::StandardLabel(PreviewViewStandardLabel::Sent) => {
            "t.latest_outbound_message_ts"
        }
        PreviewView::StandardLabel(PreviewViewStandardLabel::Inbox) => {
            "GREATEST(t.latest_inbound_message_ts, t.reminder_returned_at)"
        }
        // Matches idx_email_threads_non_spam_link_ts_id, so a per-link
        // equality scan can stop at LIMIT.
        _ => "COALESCE(t.latest_non_spam_message_ts, t.updated_at)",
    }
}

/// The superset the owned read streams for a label filter: the threads of
/// `links` with a message carrying one of the labels of the filter's single
/// top-level OR-tree of positive `Label` terms, listed through
/// `idx_email_message_labels_by_label`. `None` for a tree with a message-level
/// term, whose preview pick could drop most of a window, or without exactly
/// one such label tree.
pub(super) fn build_label_superset(
    ast: &Expr<EmailLiteral>,
    links: &[Uuid],
) -> Option<AddressSuperset> {
    if has_message_literals(ast) {
        return None;
    }
    let trees = top_level_conjuncts(ast)
        .into_iter()
        .filter_map(|term| {
            let mut labels = Vec::new();
            labels_of(term, &mut labels).then_some(labels)
        })
        .collect::<Vec<_>>();
    let [labels] = trees.as_slice() else {
        return None;
    };
    let mut labels = labels.clone();
    labels.sort_unstable();
    labels.dedup();
    // Two branches a label, its provider rows and the labels just put on in
    // Macro, each read by the label: the effective-labels view can't take a
    // label predicate, since its pending side computes the label per row.
    // One predicate on the message's inbox: two `ANY`s on the same column
    // leave the planner guessing an inbox of a few thousand messages, so it
    // probes the label once per message of a big one.
    let scoped = |mut f: SqlFragment, message: &str| {
        f.push_raw(format!(
            " AND {LABEL_NOT_BEING_DELETED} AND {message}.link_id = "
        ));
        f.extend(viewer_links_within(links));
        f
    };
    let branches = labels
        .into_iter()
        .flat_map(|label| {
            let mut provider = SqlFragment::raw(
                "SELECT lm.thread_id FROM email_labels l JOIN email_message_labels ml ON ml.label_id = l.id JOIN email_messages lm ON lm.id = ml.message_id WHERE l.id = ",
            );
            provider.extend(SqlFragment::bind_uuid(label));
            provider.push_raw(format!(" AND {PENDING_LABEL_NOT_TAKEN_OFF}"));
            // Pending changes are few and have no index by attribute: read
            // them first, then each one's message by its key. Both fences keep
            // the planner from hashing every message of the inbox to join them.
            let mut pending = SqlFragment::raw(
                "SELECT m.thread_id FROM (SELECT p.message_id FROM email_pending_mailbox_state p WHERE p.desired = 'true'::jsonb AND p.attribute = 'tag:' || (SELECT pl.provider_label_id FROM email_labels pl WHERE pl.id = ",
            );
            pending.extend(SqlFragment::bind_uuid(label));
            pending.push_raw(
                ") OFFSET 0) put_on CROSS JOIN LATERAL (SELECT lm.thread_id, lm.link_id FROM email_messages lm WHERE lm.id = put_on.message_id OFFSET 0) m JOIN email_labels l ON l.link_id = m.link_id AND l.id = ",
            );
            pending.extend(SqlFragment::bind_uuid(label));
            pending.push_raw(" WHERE TRUE");
            [scoped(provider, "lm"), scoped(pending, "m")]
        })
        .collect::<Vec<_>>();
    Some(AddressSuperset {
        contact_ctes: Vec::new(),
        indexed_branches: branches.clone(),
        branches,
    })
}

/// Whether `expr` is an OR-tree of positive `Label` terms, collecting them.
fn labels_of(expr: &Expr<EmailLiteral>, out: &mut Vec<Uuid>) -> bool {
    match expr {
        Expr::Or(a, b) => labels_of(a, out) && labels_of(b, out),
        Expr::Literal(EmailLiteral::Label(id)) => {
            out.push(*id);
            true
        }
        _ => false,
    }
}

fn is_label_tree(expr: &Expr<EmailLiteral>) -> bool {
    labels_of(expr, &mut Vec::new())
}

/// `l` is not a label whose deletion is waiting for the provider, as
/// `email_effective_message_labels` requires.
const LABEL_NOT_BEING_DELETED: &str = "NOT EXISTS (SELECT 1 FROM email_mailbox_settings_work w WHERE w.link_id = l.link_id AND w.kind = 'delete_label' AND w.resource_key = l.provider_label_id AND w.completed_revision < w.revision)";

/// `lm` has no pending change taking label `l` off.
const PENDING_LABEL_NOT_TAKEN_OFF: &str = "NOT EXISTS (SELECT 1 FROM email_pending_mailbox_state p WHERE p.message_id = lm.id AND p.attribute = 'tag:' || l.provider_label_id AND p.desired <> 'true'::jsonb)";

/// Message `lm` carries label `l` as `email_effective_message_labels` says: a
/// provider row or a pending change putting it on, and no pending change
/// taking it off.
const MESSAGE_CARRIES_LABEL: &str = "(EXISTS (SELECT 1 FROM email_message_labels ml WHERE ml.message_id = lm.id AND ml.label_id = l.id) OR EXISTS (SELECT 1 FROM email_pending_mailbox_state p WHERE p.message_id = lm.id AND p.attribute = 'tag:' || l.provider_label_id)) AND NOT EXISTS (SELECT 1 FROM email_pending_mailbox_state p WHERE p.message_id = lm.id AND p.attribute = 'tag:' || l.provider_label_id AND p.desired <> 'true'::jsonb)";

/// `ANY` of `links` the viewer owns or manages, read once.
fn viewer_links_within(links: &[Uuid]) -> SqlFragment {
    let mut f = SqlFragment::raw(
        "ANY(ARRAY(SELECT x FROM (SELECT el.id FROM email_links el WHERE el.macro_id = ",
    );
    f.extend(SqlFragment::bind_viewer());
    f.push_raw(
        " UNION ALL SELECT mul.link_id FROM macro_user_links mul WHERE mul.primary_macro_id = ",
    );
    f.extend(SqlFragment::bind_viewer());
    f.push_raw(") AS own(x) WHERE x = ANY(");
    f.extend(SqlFragment::bind_uuid_array(links.to_vec()));
    f.push_raw(")))");
    f
}

/// `ANY` of the inboxes the viewer owns or manages, read once: as an `IN`
/// subquery the planner hashes every message of the inbox to match it.
fn viewer_links() -> SqlFragment {
    let mut f = SqlFragment::raw("ANY(ARRAY(SELECT el.id FROM email_links el WHERE el.macro_id = ");
    f.extend(SqlFragment::bind_viewer());
    f.push_raw(
        " UNION ALL SELECT mul.link_id FROM macro_user_links mul WHERE mul.primary_macro_id = ",
    );
    f.extend(SqlFragment::bind_viewer());
    f.push_raw("))");
    f
}
