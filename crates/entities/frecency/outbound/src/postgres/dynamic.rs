//! This module provides dynamic query building for frecency queries with filters

use entity_kind::EntityType;
use filter_ast::Expr;
use frecency_core::models::{AggregateFrecency, AggregateId, FrecencyData, TimestampWeight};
use item_filters::ast::{
    EntityFilterAst,
    chat::ChatLiteral,
    date::DateLiteral,
    document::DocumentLiteral,
    email::Email,
    project::ProjectLiteral,
    properties::{PropertiesLiteral, PropertyMatchValue},
    share_source::ShareSource,
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use recursion::CollapsibleExt;
use sqlx::{PgPool, Postgres, QueryBuilder, postgres::PgRow, prelude::FromRow};
use std::collections::VecDeque;

use super::FrecencyStorageErr;

static DOCUMENT_CLAUSE: &str = r#"
    SELECT
        fa.entity_id,
        'document' as entity_type,
        fa.user_id,
        fa.event_count,
        fa.frecency_score,
        fa.first_event,
        fa.recent_events
    FROM frecency_aggregates fa
    WHERE fa.user_id = $1 AND fa.entity_type = 'document'
"#;

static CHAT_CLAUSE: &str = r#"
    SELECT
        entity_id,
        'chat' as entity_type,
        user_id,
        event_count,
        frecency_score,
        first_event,
        recent_events
    FROM frecency_aggregates
    WHERE user_id = $1 AND entity_type = 'chat'
"#;

static PROJECT_CLAUSE: &str = r#"
    SELECT
        entity_id,
        'project' as entity_type,
        user_id,
        event_count,
        frecency_score,
        first_event,
        recent_events
    FROM frecency_aggregates
    WHERE user_id = $1 AND entity_type = 'project'
"#;

static SUFFIX: &str = r#"
    SELECT * FROM Combined
    WHERE ($2::float8 IS NULL OR frecency_score < $2)
    ORDER BY frecency_score DESC
    LIMIT $3
"#;

const ASSIGNEES_PROPERTY_ID: &str = "00000001-0000-0000-0000-000000000001";
const STATUS_PROPERTY_ID: &str = "00000001-0000-0000-0000-000000000002";

fn build_notification_exists_clause(
    entity_id_sql: &str,
    entity_type: &str,
    predicate_sql: &str,
) -> String {
    format!(
        r#"EXISTS (
            SELECT 1
            FROM notification n
            JOIN user_notification un ON un.notification_id = n.id
            WHERE un.user_id = $1
              AND un.deleted_at IS NULL
              AND n.event_item_type = '{entity_type}'
              AND n.event_item_id = {entity_id_sql}
              AND {predicate_sql}
        )"#
    )
}

fn build_notification_state_clause(
    entity_id_sql: &str,
    entity_type: &str,
    state: item_filters::NotificationState,
) -> String {
    use item_filters::NotificationState::*;
    build_notification_exists_clause(
        entity_id_sql,
        entity_type,
        match state {
            Unseen => "un.state = 'unseen'",
            Seen => "un.state = 'seen'",
            Done => "un.state = 'done'",
        },
    )
}

fn build_task_include_cbm_atm_nc_clause(entity_id_sql: &str) -> String {
    format!(
        r#"entity_id IN (
            SELECT d.id::text
            FROM "Document" d
            LEFT JOIN document_sub_type dt ON dt.document_id = d.id
            LEFT JOIN entity_properties ep_assignees
                ON dt.sub_type = 'task'
                AND ep_assignees.entity_id = d.id
                AND ep_assignees.entity_type = 'TASK'
                AND ep_assignees.property_definition_id = '{ASSIGNEES_PROPERTY_ID}'
            LEFT JOIN entity_properties ep_status
                ON dt.sub_type = 'task'
                AND ep_status.entity_id = d.id
                AND ep_status.entity_type = 'TASK'
                AND ep_status.property_definition_id = '{STATUS_PROPERTY_ID}'
            WHERE d.id::text = {entity_id_sql}
              AND d."deletedAt" IS NULL
              AND dt.sub_type = 'task'
              AND d.owner = $1
              AND ep_assignees.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', $1))
              AND ep_status.status_option_group IS DISTINCT FROM 'completed'
        )"#
    )
}

fn build_document_filter(ast: Option<&Expr<DocumentLiteral>>) -> String {
    let Some(expr) = ast else {
        return String::new();
    };
    let formatting = expr.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => format!("({a} AND {b})"),
        filter_ast::ExprFrame::Or(a, b) => format!("({a} OR {b})"),
        filter_ast::ExprFrame::Not(a) => format!("(NOT {a})"),
        filter_ast::ExprFrame::Literal(DocumentLiteral::FileType(f)) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "fileType" = '{f}' AND "deletedAt" IS NULL)"#)
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::Id(i)) => format!("entity_id = '{i}'"),
        filter_ast::ExprFrame::Literal(DocumentLiteral::ProjectId(p)) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "projectId" = '{p}' AND "deletedAt" IS NULL)"#)
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::Owner(o)) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE owner = '{o}' AND "deletedAt" IS NULL)"#)
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::Importance(true)) => {
            // "Important" documents: non-tasks OR tasks where user is an assignee
            r#"(
                dt.sub_type IS NULL
                OR dt.sub_type != 'task'
                OR ep_assignees.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', $1))
            )"#
                .to_string()
        }
        // filter_ast::ExprFrame::Literal(DocumentLiteral::Importance(false)) => String::new()
        filter_ast::ExprFrame::Literal(DocumentLiteral::Importance(false)) => {
            // "Unimportant" documents: tasks where user is NOT an assignee
            r#"(
                dt.sub_type = 'task'
                -- special null handling for jsonb column
                AND (ep_assignees.values = 'null'
                OR NOT ep_assignees.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', $1)))
            )"#
                .to_string()
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::NotificationState(state)) => {
            build_notification_state_clause("fa.entity_id", "document", state)
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::IncludeCbmAtmNc(true)) => {
            build_task_include_cbm_atm_nc_clause("fa.entity_id")
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::IncludeCbmAtmNc(false)) => String::new(),
        filter_ast::ExprFrame::Literal(DocumentLiteral::SubType(st)) => {
            format!("dt.sub_type = '{st}'")
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::IsEmailAttachment(true)) => {
            r#"EXISTS(SELECT 1 FROM document_email WHERE document_id = fa.entity_id)"#
                .to_string()
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::IsEmailAttachment(false)) => {
            r#"NOT EXISTS(SELECT 1 FROM document_email WHERE document_id = fa.entity_id)"#
                .to_string()
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::CreatedAt(DateLiteral::GreaterThan(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "createdAt" > '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::CreatedAt(DateLiteral::LessThan(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "createdAt" < '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::CreatedAt(DateLiteral::GreaterThanOrEqual(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "createdAt" >= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::CreatedAt(DateLiteral::LessThanOrEqual(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "createdAt" <= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::UpdatedAt(DateLiteral::GreaterThan(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "updatedAt" > '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::UpdatedAt(DateLiteral::LessThan(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "updatedAt" < '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::UpdatedAt(DateLiteral::GreaterThanOrEqual(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "updatedAt" >= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::UpdatedAt(DateLiteral::LessThanOrEqual(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Document" WHERE "updatedAt" <= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::Property(literal)) => {
            property_literal_predicate(&literal)
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::EmailAttachmentParticipant(email)) => {
            email_attachment_participant_predicate(&email)
        }
        filter_ast::ExprFrame::Literal(DocumentLiteral::NameContains(name)) => format!(
            r#"entity_id IN (SELECT id FROM "Document" WHERE STRPOS(LOWER(name), {}) > 0 AND "deletedAt" IS NULL)"#,
            sql_string_literal(&name.to_lowercase())
        ),
        // Soup resolves CRM associations before querying and rejects them on
        // frecency sorts, so an unresolved one matches nothing.
        filter_ast::ExprFrame::Literal(DocumentLiteral::CrmAssociated(_)) => "FALSE".to_string(),
        filter_ast::ExprFrame::Literal(DocumentLiteral::ShareSource(source)) => {
            share_source_predicate("fa.entity_id", "document", source)
        }
    });
    if formatting.is_empty() {
        String::new()
    } else {
        format!(" AND {}", formatting)
    }
}

/// A single-quoted SQL string literal with embedded quotes doubled.
fn sql_string_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Viewer-relative share provenance check on `entity_access` for frecency rows.
fn share_source_predicate(entity_id_sql: &str, entity_type: &str, source: ShareSource) -> String {
    let direct_exists = format!(
        r#"EXISTS (
            SELECT 1 FROM entity_access ea_ss
            WHERE ea_ss.entity_id::text = {entity_id_sql}
              AND ea_ss.entity_type = '{entity_type}'
              AND (
                  ea_ss.source_id = $1
                  OR EXISTS (
                      SELECT 1
                      FROM comms_channel_participants cp
                      JOIN comms_channels ch ON ch.id = cp.channel_id
                      WHERE cp.user_id = $1
                        AND cp.left_at IS NULL
                        AND ch.channel_type = 'direct_message'
                        AND cp.channel_id::text = ea_ss.source_id
                  )
              )
            OFFSET 0
        )"#
    );
    match source {
        ShareSource::Direct => direct_exists,
        ShareSource::TeamOrChannel => format!(
            r#"(EXISTS (
                SELECT 1 FROM entity_access ea_ss
                WHERE ea_ss.entity_id::text = {entity_id_sql}
                  AND ea_ss.entity_type = '{entity_type}'
                  AND (
                      EXISTS (
                          SELECT 1 FROM team_user tu
                          WHERE tu.user_id = $1
                            AND tu.team_id::text = ea_ss.source_id
                      )
                      OR EXISTS (
                          SELECT 1
                          FROM comms_channel_participants cp
                          JOIN comms_channels ch ON ch.id = cp.channel_id
                          WHERE cp.user_id = $1
                            AND cp.left_at IS NULL
                            AND ch.channel_type <> 'direct_message'
                            AND cp.channel_id::text = ea_ss.source_id
                      )
                  )
                OFFSET 0
            ) AND NOT {direct_exists})"#
        ),
    }
}

/// An EXISTS check that the aggregated document has a property value
/// matching `literal`.
fn property_literal_predicate(literal: &PropertiesLiteral) -> String {
    let PropertiesLiteral {
        property_definition_id,
        entity_type,
        value,
    } = literal;
    let value_predicate = match value {
        PropertyMatchValue::DateRange(_) => return "FALSE".to_owned(),
        // A built-in Status option also matches its catalog copies, and a
        // copy the built-in its catalog's tasks still hold (Soup's
        // `status_option_matches`, which says why it reads options by key).
        PropertyMatchValue::SelectOption(option_id)
            if property_definition_id.to_string() == STATUS_PROPERTY_ID =>
        {
            format!(
                "(ep_prop.values->'value' ? '{option_id}' \
                 OR ep_prop.status_source_option_id = '{option_id}' \
                 OR (ep_prop.status_source_option_id IS NULL \
                     AND ep_prop.values->'value' ?| ARRAY( \
                         SELECT gate.source_option_id::text FROM ( \
                             SELECT named.source_option_id FROM property_options named \
                             WHERE named.id = '{option_id}' OFFSET 0) gate \
                         WHERE gate.source_option_id IS NOT NULL) \
                     AND EXISTS ( \
                         SELECT 1 FROM ( \
                             SELECT own.source_option_id, own.owner_user_id, own.owner_team_id \
                             FROM property_options own \
                             WHERE own.id = '{option_id}' \
                             OFFSET 0) copy \
                         JOIN task_catalog_bindings binding ON binding.document_id = ep_prop.entity_id \
                         WHERE ep_prop.values->'value' ? copy.source_option_id::text \
                             AND COALESCE(copy.owner_user_id, '') = CASE WHEN binding.scope_kind = 'personal' \
                                 THEN COALESCE(binding.user_id, '') ELSE '' END \
                             AND COALESCE(copy.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid) \
                                 = CASE WHEN binding.scope_kind = 'team' \
                                 THEN COALESCE(binding.team_id, '00000000-0000-0000-0000-000000000000'::uuid) \
                                 ELSE '00000000-0000-0000-0000-000000000000'::uuid END)))"
            )
        }
        PropertyMatchValue::SelectOption(option_id) => {
            format!("ep_prop.values->'value' ? '{option_id}'")
        }
        PropertyMatchValue::EntityRef(entity_id) => format!(
            "ep_prop.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', '{entity_id}'))"
        ),
        // Only Status options have a group, stored with each Status value.
        PropertyMatchValue::OptionGroup(group)
            if property_definition_id.to_string() == STATUS_PROPERTY_ID =>
        {
            format!("ep_prop.status_option_group = '{group}'")
        }
        PropertyMatchValue::OptionGroup(_) => return "FALSE".to_owned(),
    };
    let entity_type_clause = match entity_type {
        Some(et) => format!("AND ep_prop.entity_type = '{et}'"),
        None => String::new(),
    };
    // Fenced so the probe stays per candidate: the Status predicate's OR on
    // an unindexed column could otherwise plan as a semi-join over every
    // Status row (see Soup's `per_candidate_property_exists`).
    format!(
        r#"EXISTS (
            SELECT 1 FROM (
                SELECT ep_prop.entity_id, ep_prop.values, ep_prop.status_source_option_id,
                    ep_prop.status_option_group
                FROM entity_properties ep_prop
                WHERE ep_prop.entity_id = fa.entity_id
                {entity_type_clause}
                AND ep_prop.property_definition_id = '{property_definition_id}'
                OFFSET 0
            ) ep_prop
            WHERE {value_predicate}
        )"#
    )
}

/// Matches documents uploaded from an email attachment whose message was sent
/// by, or addressed to, an address matching `email`, through an attachment the
/// message does not show inline (an inline signature image is not a file the
/// people exchanged). An attachment whose fact is not computed yet counts as
/// not inline.
fn email_attachment_participant_predicate(email: &Email) -> String {
    let address_predicate = match email {
        Email::Complete(address) => format!(
            "LOWER(c.email_address) = {}",
            sql_string_literal(&address.0.as_ref().to_lowercase())
        ),
        Email::Domain(domain) => format!(
            "LOWER(SPLIT_PART(c.email_address, '@', 2)) = {}",
            sql_string_literal(&domain.to_lowercase())
        ),
        Email::Partial(fragment) => format!(
            "STRPOS(LOWER(c.email_address), {}) > 0",
            sql_string_literal(&fragment.to_lowercase())
        ),
    };
    format!(
        r#"EXISTS (
            SELECT 1
            FROM document_email de
            JOIN email_attachments ea ON ea.id = de.email_attachment_id
                AND ea.shown_inline IS NOT TRUE
            JOIN email_messages m ON m.id = ea.message_id
            JOIN LATERAL (
                SELECT m.from_contact_id AS contact_id
                UNION ALL
                SELECT r.contact_id FROM email_message_recipients r WHERE r.message_id = m.id
            ) participant ON TRUE
            JOIN email_contacts c ON c.id = participant.contact_id
            WHERE de.document_id = fa.entity_id
            AND {address_predicate}
        )"#
    )
}

fn build_chat_filter(ast: Option<&Expr<ChatLiteral>>) -> String {
    let Some(expr) = ast else {
        return String::new();
    };
    let formatting =
        expr.collapse_frames(|frame: filter_ast::ExprFrame<String, _>| match frame {
            filter_ast::ExprFrame::And(a, b) => match (a.is_empty(), b.is_empty()) {
                (true, true) => String::new(),
                (true, false) => b,
                (false, true) => a,
                (false, false) => format!("({a} AND {b})"),
            },
            filter_ast::ExprFrame::Or(a, b) => match (a.is_empty(), b.is_empty()) {
                (true, true) => String::new(),
                (true, false) => b,
                (false, true) => a,
                (false, false) => format!("({a} OR {b})"),
            },
            filter_ast::ExprFrame::Not(a) => {
                if a.is_empty() {
                    String::new()
                } else {
                    format!("(NOT {a})")
                }
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::ProjectId(p)) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "projectId" = '{p}' AND "deletedAt" IS NULL)"#)
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::Role(_r)) => {
                // Chat role filtering doesn't apply to frecency aggregates
                String::new()
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::ChatId(i)) => format!("entity_id = '{i}'"),
            filter_ast::ExprFrame::Literal(ChatLiteral::Owner(o)) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "userId" = '{o}' AND "deletedAt" IS NULL)"#)
            }
            // all chats are important, so if importance is false, exclude them
            filter_ast::ExprFrame::Literal(ChatLiteral::Importance(true)) => String::new(),
            filter_ast::ExprFrame::Literal(ChatLiteral::Importance(false)) => "1=0".to_string(),
            filter_ast::ExprFrame::Literal(ChatLiteral::NotificationState(state)) => {
                build_notification_state_clause("entity_id", "chat", state)
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::CreatedAt(DateLiteral::GreaterThan(dt))) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "createdAt" > '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::CreatedAt(DateLiteral::LessThan(dt))) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "createdAt" < '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::CreatedAt(DateLiteral::GreaterThanOrEqual(dt))) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "createdAt" >= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::CreatedAt(DateLiteral::LessThanOrEqual(dt))) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "createdAt" <= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::UpdatedAt(DateLiteral::GreaterThan(dt))) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "updatedAt" > '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::UpdatedAt(DateLiteral::LessThan(dt))) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "updatedAt" < '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::UpdatedAt(DateLiteral::GreaterThanOrEqual(dt))) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "updatedAt" >= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
            }
            filter_ast::ExprFrame::Literal(ChatLiteral::UpdatedAt(DateLiteral::LessThanOrEqual(dt))) => {
                format!(r#"entity_id IN (SELECT id FROM "Chat" WHERE "updatedAt" <= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
            }
        });
    if formatting.is_empty() {
        String::new()
    } else {
        format!(" AND {}", formatting)
    }
}

fn build_project_filter(ast: Option<&Expr<ProjectLiteral>>) -> String {
    let Some(expr) = ast else {
        return String::new();
    };
    let formatting = expr.collapse_frames(|frame| match frame {
        filter_ast::ExprFrame::And(a, b) => format!("({a} AND {b})"),
        filter_ast::ExprFrame::Or(a, b) => format!("({a} OR {b})"),
        filter_ast::ExprFrame::Not(a) => format!("(NOT {a})"),
        filter_ast::ExprFrame::Literal(ProjectLiteral::ProjectId(p)) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "parentId" = '{p}' AND "deletedAt" IS NULL)"#)
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::ProjectIdSelf(p)) => {
            format!("entity_id = '{p}'")
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::Owner(o)) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "userId" = '{o}' AND "deletedAt" IS NULL)"#)
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::Importance(true)) => String::new(),
        // all projects are important, so if importance is false, exclude them
        filter_ast::ExprFrame::Literal(ProjectLiteral::Importance(false)) => "1=0".to_string(),
        filter_ast::ExprFrame::Literal(ProjectLiteral::NotificationState(state)) => {
            build_notification_state_clause("entity_id", "project", state)
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::CreatedAt(DateLiteral::GreaterThan(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "createdAt" > '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::CreatedAt(DateLiteral::LessThan(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "createdAt" < '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::CreatedAt(DateLiteral::GreaterThanOrEqual(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "createdAt" >= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::CreatedAt(DateLiteral::LessThanOrEqual(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "createdAt" <= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::UpdatedAt(DateLiteral::GreaterThan(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "updatedAt" > '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::UpdatedAt(DateLiteral::LessThan(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "updatedAt" < '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::UpdatedAt(DateLiteral::GreaterThanOrEqual(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "updatedAt" >= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::UpdatedAt(DateLiteral::LessThanOrEqual(dt))) => {
            format!(r#"entity_id IN (SELECT id FROM "Project" WHERE "updatedAt" <= '{}'::timestamptz AND "deletedAt" IS NULL)"#, dt.to_rfc3339())
        }
        filter_ast::ExprFrame::Literal(ProjectLiteral::ShareSource(source)) => {
            // Qualified: the predicate's subquery has its own `entity_id`.
            share_source_predicate("frecency_aggregates.entity_id", "project", source)
        }
    });
    if formatting.is_empty() {
        String::new()
    } else {
        format!(" AND {}", formatting)
    }
}

fn build_query(filter_ast: &EntityFilterAst) -> QueryBuilder<'_, Postgres> {
    let mut builder = sqlx::QueryBuilder::new("WITH Combined AS (");

    // Document clause
    builder.push(DOCUMENT_CLAUSE);
    builder.push(build_document_filter(filter_ast.document_filter.as_deref()));

    builder.push(" UNION ALL ");

    // Chat clause
    builder.push(CHAT_CLAUSE);
    builder.push(build_chat_filter(filter_ast.chat_filter.as_deref()));

    builder.push(" UNION ALL ");

    // Project clause
    builder.push(PROJECT_CLAUSE);
    builder.push(build_project_filter(filter_ast.project_filter.as_deref()));

    builder.push(") ");
    builder.push(SUFFIX);

    builder
}

#[derive(FromRow)]
struct AggregateRow {
    entity_id: String,
    #[sqlx(try_from = "String")]
    entity_type: EntityType,
    user_id: String,
    #[sqlx(try_from = "i32")]
    event_count: usize,
    frecency_score: f64,
    first_event: chrono::DateTime<chrono::Utc>,
    recent_events: sqlx::types::Json<VecDeque<TimestampWeight>>,
}

impl AggregateRow {
    fn into_aggregate_frecency(self) -> Result<AggregateFrecency, sqlx::Error> {
        let AggregateRow {
            entity_id,
            entity_type,
            user_id,
            event_count,
            frecency_score,
            first_event,
            recent_events,
        } = self;

        let user_id = MacroUserIdStr::parse_from_str(&user_id)
            .map(|id| id.into_owned())
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;

        Ok(AggregateFrecency::from_stored(
            AggregateId {
                entity: entity_type.with_entity_string(entity_id.to_string()),
                user_id,
            },
            FrecencyData::from_stored(event_count, frecency_score, first_event, recent_events.0),
        ))
    }
}

#[tracing::instrument(err, skip(db, filter))]
pub async fn dynamic_get_top_entities(
    db: &PgPool,
    user_id: MacroUserIdStr<'_>,
    from_score: Option<f64>,
    limit: u32,
    filter: EntityFilterAst,
) -> Result<Vec<AggregateFrecency>, FrecencyStorageErr> {
    let rows = build_query(&filter)
        .build()
        .bind(user_id.as_ref())
        .bind(from_score)
        .bind(limit as i64)
        .try_map(|row: PgRow| AggregateRow::from_row(&row)?.into_aggregate_frecency())
        .fetch_all(db)
        .await?;

    Ok(rows)
}
