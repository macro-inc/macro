//! Parameterized SQL for the engine's validated, single-table view plan.

use std::collections::BTreeSet;

use database_sql_engine::{
    catalog::{Column, ColumnKind, Table, TableSource},
    resolve::{
        ComparisonOperator, Direction, Filter, OrderKey, SelectQuery, Value, row_position_key,
    },
};
use databases_types::RowId;
use sqlx::{Postgres, QueryBuilder};
use uuid::Uuid;

use databases_core::models::EntityPropertySourceKind;
use databases_core::view_rows::{ViewEntityProperty, ViewRowsContext, ViewRowsError};

type Sql = QueryBuilder<'static, Postgres>;

const UUID_REGEX: &str =
    "^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$";

pub(super) struct EntityPropertyJoinPlan {
    pub(super) active_joins: usize,
    pub(super) needs_viewer_sources: bool,
}

fn needed_column_ids(table: &Table, query: &SelectQuery) -> Result<BTreeSet<Uuid>, ViewRowsError> {
    let position = row_position_key(table.id);
    let mut needed = BTreeSet::new();
    if let Some(filter) = &query.where_ {
        filter_columns(filter, &mut needed);
    }
    for order in &query.order_by {
        let OrderKey::Column(column) = order.key else {
            return Err(ViewRowsError::InvalidQuery);
        };
        if column != position {
            needed.insert(column);
        }
    }
    Ok(needed)
}

pub(super) fn entity_property_join_plan(
    table: &Table,
    query: &SelectQuery,
    context: &ViewRowsContext,
) -> Result<EntityPropertyJoinPlan, ViewRowsError> {
    let needed = needed_column_ids(table, query)?;
    let mut active_joins = 0;
    let mut needs_viewer_sources = false;
    if context.viewer_user_id.is_some() {
        for id in needed {
            if let Some(ep) = context
                .entity_properties
                .iter()
                .find(|ep| ep.column_definition_id == id)
                && ep.target_property_id.is_some()
            {
                active_joins += 1;
                if super::needs_entity_access_sources(ep.source_entity_type) {
                    needs_viewer_sources = true;
                }
            }
        }
    }
    Ok(EntityPropertyJoinPlan {
        active_joins,
        needs_viewer_sources,
    })
}

fn filter_columns(filter: &Filter, columns: &mut BTreeSet<Uuid>) {
    match filter {
        Filter::And(parts) | Filter::Or(parts) => {
            for part in parts {
                filter_columns(part, columns);
            }
        }
        Filter::Comparison { column, .. }
        | Filter::In { column, .. }
        | Filter::Has { column, .. }
        | Filter::IsNull { column, .. }
        | Filter::Like { column, .. } => {
            columns.insert(*column);
        }
    }
}

struct ColumnSlot<'a> {
    column: &'a Column,
    entity_property: Option<&'a ViewEntityProperty>,
}

struct Columns<'a>(Vec<ColumnSlot<'a>>);

impl Columns<'_> {
    fn index(&self, id: Uuid) -> Result<usize, ViewRowsError> {
        self.0
            .iter()
            .position(|slot| slot.column.id == id)
            .ok_or(ViewRowsError::InvalidQuery)
    }

    fn kind(&self, id: Uuid) -> Result<&ColumnKind, ViewRowsError> {
        Ok(&self.0[self.index(id)?].column.kind)
    }

    fn is_entity_property(&self, index: usize) -> bool {
        self.0[index].entity_property.is_some()
    }

    fn reference(&self, sql: &mut Sql, id: Uuid, scalar: bool) -> Result<(), ViewRowsError> {
        let index = self.index(id)?;
        let array = matches!(
            self.0[index].column.kind,
            ColumnKind::Select { .. } | ColumnKind::Entity { .. }
        );
        if scalar && array {
            sql.push(format!(
                "(CASE WHEN cardinality(v{index}) = 1 THEN v{index}[1] END)"
            ));
        } else {
            sql.push(format!("v{index}"));
        }
        Ok(())
    }
}

/// Only IDs and compiler-generated aliases become SQL identifiers. Every
/// caller-supplied value, option ID and cursor is a bind parameter.
pub(super) fn page(
    table: &Table,
    query: &SelectQuery,
    after: Option<RowId>,
    limit: u16,
    context: &ViewRowsContext,
    viewer_source_ids: &[String],
) -> Result<Sql, ViewRowsError> {
    if table.source != TableSource::Database
        || query.relations.len() != 1
        || query.relations[0].table != table.id
        || !query.joins.is_empty()
        || query.group_by.is_some()
        || query.distinct
        || !(1..=501).contains(&limit)
    {
        return Err(ViewRowsError::InvalidQuery);
    }
    let position = row_position_key(table.id);
    let needed = needed_column_ids(table, query)?;
    let columns = Columns(
        needed
            .into_iter()
            .map(|id| {
                let column = table
                    .columns
                    .iter()
                    // A formula's values are stored in its definition like any cell.
                    .find(|column| column.id == id)
                    .ok_or(ViewRowsError::InvalidQuery)?;
                let entity_property = context
                    .entity_properties
                    .iter()
                    .find(|ep| ep.column_definition_id == id);
                Ok(ColumnSlot {
                    column,
                    entity_property,
                })
            })
            .collect::<Result<_, _>>()?,
    );
    let viewer_user = context.viewer_user_id.as_deref();
    let mut sql = Sql::new("WITH cells AS NOT MATERIALIZED (SELECT r.id, r.position");
    for (index, slot) in columns.0.iter().enumerate() {
        sql.push(", ");
        match slot.entity_property {
            Some(ep) if ep.target_property_id.is_none() || viewer_user.is_none() => {
                typed_null(&mut sql, &slot.column.kind);
                sql.push(format!(" AS v{index}, NULL::jsonb AS raw{index}"));
            }
            Some(_) => {
                cell(&mut sql, index, &slot.column.kind);
                sql.push(format!(" AS v{index}, NULL::jsonb AS raw{index}"));
            }
            None => {
                cell(&mut sql, index, &slot.column.kind);
                sql.push(format!(" AS v{index}, p{index}.values AS raw{index}"));
            }
        }
    }
    sql.push(" FROM database_rows r");
    for (index, slot) in columns.0.iter().enumerate() {
        match slot.entity_property {
            Some(ep) => {
                if let (Some(target_property_id), Some(viewer_user_id)) =
                    (ep.target_property_id, viewer_user)
                {
                    push_entity_property_joins(
                        &mut sql,
                        index,
                        ep,
                        target_property_id,
                        viewer_user_id.as_ref(),
                        viewer_source_ids,
                    );
                }
            }
            None => {
                // Keep both keys indexable: filters may start from properties, whereas
                // an unfiltered ordered page starts from database_rows.
                sql.push(format!(
                    " LEFT JOIN entity_properties p{index} ON p{index}.entity_id = r.id::text AND r.id = CASE WHEN p{index}.entity_type = 'DATABASE_ROW' THEN p{index}.entity_id::uuid END AND p{index}.entity_type = 'DATABASE_ROW' AND p{index}.property_definition_id = "
                ))
                .push_bind(slot.column.id);
            }
        }
    }
    sql.push(" WHERE r.table_id = ")
        .push_bind(table.id.into_uuid());
    sql.push("), candidates AS NOT MATERIALIZED (SELECT cells.*");
    for (index, order) in query.order_by.iter().enumerate() {
        sql.push(", ");
        let OrderKey::Column(column) = order.key else {
            return Err(ViewRowsError::InvalidQuery);
        };
        if column == position {
            sql.push("position");
        } else {
            sort_value(&mut sql, &columns, column)?;
        }
        sql.push(format!(" AS k{index}"));
    }
    sql.push(" FROM cells");
    if let Some(filter) = &query.where_ {
        sql.push(" WHERE ");
        predicate(&mut sql, &columns, filter)?;
    }
    sql.push(") SELECT c.id FROM candidates c");
    if let Some(after) = after {
        sql.push(" CROSS JOIN (SELECT * FROM candidates WHERE id = ")
            .push_bind(after.into_uuid())
            .push(") pivot WHERE ");
        if query.order_by.len() == 1
            && query.order_by[0].key == OrderKey::Column(position)
            && query.order_by[0].direction == Direction::Ascending
        {
            sql.push("(c.k0, c.id) > (pivot.k0, pivot.id)");
        } else {
            seek(&mut sql, query);
        }
    }
    sql.push(" ORDER BY ");
    for (index, order) in query.order_by.iter().enumerate() {
        sql.push(format!(
            "c.k{index} {} NULLS LAST, ",
            direction(order.direction)
        ));
    }
    sql.push("c.id ASC LIMIT ").push_bind(i64::from(limit));
    Ok(sql)
}

fn direction(direction: Direction) -> &'static str {
    match direction {
        Direction::Ascending => "ASC",
        Direction::Descending => "DESC",
    }
}

/// Lexicographic continuation with empty values last in either direction.
fn seek(sql: &mut Sql, query: &SelectQuery) {
    sql.push("(");
    for at in 0..=query.order_by.len() {
        if at > 0 {
            sql.push(" OR ");
        }
        sql.push("(");
        for prefix in 0..at {
            sql.push(format!(
                "c.k{prefix} IS NOT DISTINCT FROM pivot.k{prefix} AND "
            ));
        }
        if let Some(order) = query.order_by.get(at) {
            let operator = match order.direction {
                Direction::Ascending => ">",
                Direction::Descending => "<",
            };
            sql.push(format!(
                "(c.k{at} {operator} pivot.k{at} OR (c.k{at} IS NULL AND pivot.k{at} IS NOT NULL))"
            ));
        } else {
            sql.push("c.id > pivot.id");
        }
        sql.push(")");
    }
    sql.push(")");
}

fn cell(sql: &mut Sql, index: usize, kind: &ColumnKind) {
    let property = format!("p{index}.values");
    let (tag, value) = match kind {
        ColumnKind::Text => ("String", format!("({property}->>'value') COLLATE \"C\"")),
        ColumnKind::Number => (
            "Number",
            format!("({property}->>'value')::double precision"),
        ),
        ColumnKind::Boolean => ("Boolean", format!("({property}->>'value')::boolean")),
        ColumnKind::Date => ("Date", date_value(&format!("({property}->>'value')"))),
        // `[start, end]`: arrays compare element by element, so a sort by
        // start then end and the keyset seek need nothing more.
        ColumnKind::DateRange => (
            "DateRange",
            format!(
                "ARRAY[{}, {}]",
                date_value(&format!("({property}->'value'->>'start')")),
                date_value(&format!("({property}->'value'->>'end')"))
            ),
        ),
        ColumnKind::Link => (
            "Link",
            format!(
                "COALESCE((SELECT string_agg(value, ' ' ORDER BY ordinal) FROM jsonb_array_elements_text({property}->'value') WITH ORDINALITY AS links(value, ordinal)), '') COLLATE \"C\""
            ),
        ),
        ColumnKind::Select { .. } => (
            "SelectOption",
            format!(
                "NULLIF(ARRAY(SELECT value FROM jsonb_array_elements_text({property}->'value') WITH ORDINALITY AS options(value, ordinal) ORDER BY ordinal), '{{}}'::text[]) COLLATE \"C\""
            ),
        ),
        ColumnKind::Entity { .. } => (
            "EntityReference",
            format!(
                "NULLIF(ARRAY(SELECT value->>'entity_id' FROM jsonb_array_elements({property}->'value') WITH ORDINALITY AS refs(value, ordinal) ORDER BY ordinal), '{{}}'::text[]) COLLATE \"C\""
            ),
        ),
    };
    sql.push(format!(
        "CASE WHEN {property}->>'type' = '{tag}' THEN {value} END"
    ));
}

// Properties serialize DateTime<Utc> as RFC3339 UTC. Keep the fractional
// seconds separate: PostgreSQL timestamps round to microseconds, but the
// view engine compares every stored nanosecond.
fn date_value(text: &str) -> String {
    format!(
        "(extract(epoch FROM (split_part(rtrim({text}, 'Z'), '.', 1) || 'Z')::timestamptz) + COALESCE(('0.' || substring({text} FROM '[.]([0-9]+)'))::numeric, 0))"
    )
}

fn typed_null(sql: &mut Sql, kind: &ColumnKind) {
    sql.push(match kind {
        ColumnKind::Text | ColumnKind::Link => "NULL::text COLLATE \"C\"",
        ColumnKind::Number => "NULL::double precision",
        ColumnKind::Boolean => "NULL::boolean",
        ColumnKind::Date => "NULL::numeric",
        ColumnKind::DateRange => "NULL::numeric[]",
        ColumnKind::Select { .. } | ColumnKind::Entity { .. } => "NULL::text[] COLLATE \"C\"",
    });
}

fn source_entity_type_label(kind: EntityPropertySourceKind) -> &'static str {
    match kind {
        EntityPropertySourceKind::Document => "DOCUMENT",
        EntityPropertySourceKind::Task => "TASK",
        EntityPropertySourceKind::Initiative => "INITIATIVE",
        EntityPropertySourceKind::Company => "COMPANY",
        EntityPropertySourceKind::Contact => "CONTACT",
    }
}

/// Emit the viewer-access-gated 2-hop `LEFT JOIN`s for one entity-property column.
fn push_entity_property_joins(
    sql: &mut Sql,
    index: usize,
    ep: &ViewEntityProperty,
    target_property_id: Uuid,
    viewer_user_id: &str,
    viewer_source_ids: &[String],
) {
    let expected_type = source_entity_type_label(ep.source_entity_type);
    // Hop 1: source EntityReference cell on the database row.
    sql.push(format!(
        " LEFT JOIN entity_properties src{index} ON src{index}.entity_id = r.id::text \
         AND src{index}.entity_type = 'DATABASE_ROW' \
         AND src{index}.property_definition_id = "
    ))
    .push_bind(ep.source_definition_id)
    .push(format!(
        " AND src{index}.values->>'type' = 'EntityReference' \
          AND jsonb_typeof(src{index}.values->'value') = 'array' \
          AND jsonb_array_length(src{index}.values->'value') = 1 \
          AND src{index}.values->'value'->0->>'entity_type' = '{expected_type}' \
          AND src{index}.values->'value'->0->>'entity_id' ~ '{UUID_REGEX}'"
    ));

    let src_uuid_expr = format!(
        "(CASE WHEN src{index}.values->'value'->0->>'entity_id' ~ '{UUID_REGEX}' \
          THEN (src{index}.values->'value'->0->>'entity_id')::uuid END)"
    );

    // Hop 2: viewer-access-gated entity table + target entity_properties row.
    match ep.source_entity_type {
        EntityPropertySourceKind::Document => {
            sql.push(format!(
                " LEFT JOIN \"Document\" doc{index} \
                  ON doc{index}.id = src{index}.values->'value'->0->>'entity_id' \
                 AND doc{index}.\"deletedAt\" IS NULL \
                 AND (EXISTS ( \
                     SELECT 1 FROM entity_access ea \
                     WHERE ea.entity_id = (CASE WHEN doc{index}.id ~ '{UUID_REGEX}' THEN doc{index}.id::uuid END) \
                       AND ea.entity_type = 'document' \
                       AND ea.source_id = ANY("
            ))
            .push_bind(viewer_source_ids.to_vec())
            .push(format!(
                "::text[]) \
                 ) OR EXISTS ( \
                     SELECT 1 FROM \"DocumentPermission\" dp \
                     JOIN \"SharePermission\" sp ON sp.id = dp.\"sharePermissionId\" \
                     WHERE dp.\"documentId\" = doc{index}.id \
                       AND document_id_is_guessable(doc{index}.id, doc{index}.owner) IS NOT TRUE \
                       AND sp.\"linkShareAccessLevel\" IS NOT NULL \
                       AND sp.\"linkShare\" = 'TEAM' \
                       AND EXISTS ( \
                           SELECT 1 FROM owner_team(doc{index}.owner) ot \
                           WHERE ot.team_id::text = ANY("
            ))
            .push_bind(viewer_source_ids.to_vec())
            .push(format!(
                "::text[]) \
                       ) \
                 )) \
                 LEFT JOIN document_sub_type dst{index} \
                   ON dst{index}.document_id = doc{index}.id \
                 LEFT JOIN entity_properties p{index} \
                   ON p{index}.entity_id = doc{index}.id \
                  AND p{index}.entity_type = CASE WHEN dst{index}.sub_type = 'task' \
                      THEN 'TASK'::property_entity_type ELSE 'DOCUMENT'::property_entity_type END \
                  AND p{index}.property_definition_id = "
            ))
            .push_bind(target_property_id);
        }
        EntityPropertySourceKind::Task => {
            sql.push(format!(
                " LEFT JOIN \"Document\" doc{index} \
                  ON doc{index}.id = src{index}.values->'value'->0->>'entity_id' \
                 AND doc{index}.\"deletedAt\" IS NULL \
                 AND (EXISTS ( \
                     SELECT 1 FROM entity_access ea \
                     WHERE ea.entity_id = (CASE WHEN doc{index}.id ~ '{UUID_REGEX}' THEN doc{index}.id::uuid END) \
                       AND ea.entity_type = 'document' \
                       AND ea.source_id = ANY("
            ))
            .push_bind(viewer_source_ids.to_vec())
            .push(format!(
                "::text[]) \
                 ) OR EXISTS ( \
                     SELECT 1 FROM \"DocumentPermission\" dp \
                     JOIN \"SharePermission\" sp ON sp.id = dp.\"sharePermissionId\" \
                     WHERE dp.\"documentId\" = doc{index}.id \
                       AND document_id_is_guessable(doc{index}.id, doc{index}.owner) IS NOT TRUE \
                       AND sp.\"linkShareAccessLevel\" IS NOT NULL \
                       AND sp.\"linkShare\" = 'TEAM' \
                       AND EXISTS ( \
                           SELECT 1 FROM owner_team(doc{index}.owner) ot \
                           WHERE ot.team_id::text = ANY("
            ))
            .push_bind(viewer_source_ids.to_vec())
            .push(format!(
                "::text[]) \
                       ) \
                 )) \
                 LEFT JOIN document_sub_type dst{index} \
                   ON dst{index}.document_id = doc{index}.id \
                  AND dst{index}.sub_type = 'task' \
                 LEFT JOIN entity_properties p{index} \
                   ON p{index}.entity_id = dst{index}.document_id \
                  AND p{index}.entity_type = 'TASK'::property_entity_type \
                  AND p{index}.property_definition_id = "
            ))
            .push_bind(target_property_id);
        }
        EntityPropertySourceKind::Initiative => {
            sql.push(format!(
                " LEFT JOIN initiative ini{index} \
                  ON ini{index}.id = {src_uuid_expr} \
                 AND (EXISTS ( \
                     SELECT 1 FROM entity_access ea \
                     WHERE ea.entity_id = ini{index}.id \
                       AND ea.entity_type = 'initiative' \
                       AND ea.source_id = ANY("
            ))
            .push_bind(viewer_source_ids.to_vec())
            .push(format!(
                "::text[]) \
                 ) OR EXISTS ( \
                     SELECT 1 FROM \"SharePermission\" sp \
                     JOIN team_user owner_team ON owner_team.user_id = ini{index}.owner_user_id \
                     WHERE sp.id = ini{index}.share_permission_id \
                       AND sp.\"linkShareAccessLevel\" IS NOT NULL \
                       AND sp.\"linkShare\" = 'TEAM' \
                       AND owner_team.team_id::text = ANY("
            ))
            .push_bind(viewer_source_ids.to_vec())
            .push(format!(
                "::text[]) \
                 )) \
                 LEFT JOIN entity_properties p{index} \
                   ON p{index}.entity_id = ini{index}.id::text \
                  AND p{index}.entity_type = 'INITIATIVE'::property_entity_type \
                  AND p{index}.property_definition_id = "
            ))
            .push_bind(target_property_id);
        }
        EntityPropertySourceKind::Company => {
            sql.push(format!(
                " LEFT JOIN crm_companies co{index} \
                  ON co{index}.id = {src_uuid_expr} \
                 AND EXISTS ( \
                     SELECT 1 FROM team_user tu \
                     WHERE tu.team_id = co{index}.team_id \
                       AND tu.user_id = "
            ))
            .push_bind(viewer_user_id.to_owned())
            .push(format!(
                " AND (tu.crm_access OR tu.team_role <> 'member') \
                  AND (NOT co{index}.hidden OR tu.team_role <> 'member') \
                  AND (co{index}.visibility = 'team' OR co{index}.user_id = "
            ))
            .push_bind(viewer_user_id.to_owned())
            .push(format!(
                ") \
                 ) \
                 LEFT JOIN entity_properties p{index} \
                   ON p{index}.entity_id = co{index}.id::text \
                  AND p{index}.entity_type = 'COMPANY'::property_entity_type \
                  AND p{index}.property_definition_id = "
            ))
            .push_bind(target_property_id);
        }
        EntityPropertySourceKind::Contact => {
            sql.push(format!(
                " LEFT JOIN crm_contacts ct{index} \
                  ON ct{index}.id = {src_uuid_expr} \
                 AND EXISTS ( \
                     SELECT 1 FROM team_user tu \
                     LEFT JOIN crm_companies ctc ON ctc.id = ct{index}.company_id \
                     WHERE tu.team_id = ct{index}.team_id \
                       AND tu.user_id = "
            ))
            .push_bind(viewer_user_id.to_owned())
            .push(format!(
                " AND (tu.crm_access OR tu.team_role <> 'member') \
                  AND (NOT (ct{index}.hidden OR ctc.hidden IS TRUE) OR tu.team_role <> 'member') \
                  AND (ct{index}.visibility = 'team' OR ct{index}.user_id = "
            ))
            .push_bind(viewer_user_id.to_owned())
            .push(format!(
                ") AND (ct{index}.company_id IS NULL \
                        OR (ctc.team_id = ct{index}.team_id \
                            AND (ctc.visibility = 'team' OR ctc.user_id = "
            ))
            .push_bind(viewer_user_id.to_owned())
            .push(format!(
                "))) \
                 ) \
                 LEFT JOIN entity_properties p{index} \
                   ON p{index}.entity_id = ct{index}.id::text \
                  AND p{index}.entity_type = 'CONTACT'::property_entity_type \
                  AND p{index}.property_definition_id = "
            ))
            .push_bind(target_property_id);
        }
    }
}

fn sort_value(sql: &mut Sql, columns: &Columns<'_>, id: Uuid) -> Result<(), ViewRowsError> {
    let index = columns.index(id)?;
    match &columns.0[index].column.kind {
        ColumnKind::Text | ColumnKind::Link => {
            sql.push(format!(
                "lower(v{index} COLLATE \"und-x-icu\") COLLATE \"C\""
            ));
        }
        ColumnKind::Select { options, .. } => {
            sql.push(format!(
                "CASE WHEN v{index} IS NOT NULL THEN ARRAY(SELECT COALESCE(array_position("
            ));
            sql.push_bind(
                options
                    .iter()
                    .map(|option| option.id.to_string())
                    .collect::<Vec<_>>(),
            );
            sql.push(format!("::text[], value), 2147483647) FROM unnest(v{index}) WITH ORDINALITY AS members(value, ordinal) ORDER BY ordinal) END"));
        }
        _ => {
            sql.push(format!("v{index}"));
        }
    }
    Ok(())
}

fn literal(sql: &mut Sql, value: &Value) -> Result<(), ViewRowsError> {
    match value {
        Value::Text(value) | Value::Entity(value) => {
            sql.push_bind(value.clone());
        }
        Value::Number(value) => {
            sql.push_bind(*value);
        }
        Value::Bool(value) => {
            sql.push_bind(*value);
        }
        Value::Date(value) => {
            sql.push("(")
                .push_bind(value.timestamp())
                .push("::numeric + ")
                .push_bind(i64::from(value.timestamp_subsec_nanos()))
                .push("::numeric / 1000000000)");
        }
        Value::Option(value) => {
            sql.push_bind(value.to_string());
        }
        Value::Options(_) | Value::Entities(_) | Value::DateRange(_) => {
            return Err(ViewRowsError::InvalidQuery);
        }
    }
    Ok(())
}

fn predicate(sql: &mut Sql, columns: &Columns<'_>, filter: &Filter) -> Result<(), ViewRowsError> {
    sql.push("(");
    // The typed expressions below retain scalar/list and empty-cell semantics.
    // Expose positive membership separately so the property GIN index can prune
    // candidates before PostgreSQL expands JSON arrays.
    match filter {
        Filter::Has {
            column,
            value,
            negated: false,
        } => {
            membership_index(sql, columns, *column, std::slice::from_ref(value))?;
        }
        Filter::In {
            column,
            values,
            negated: false,
        } => {
            membership_index(sql, columns, *column, values)?;
        }
        _ => {}
    }
    match filter {
        Filter::And(parts) | Filter::Or(parts) => {
            if parts.is_empty() {
                sql.push(if matches!(filter, Filter::And(_)) {
                    "TRUE"
                } else {
                    "FALSE"
                });
            }
            for (index, part) in parts.iter().enumerate() {
                if index > 0 {
                    sql.push(if matches!(filter, Filter::And(_)) {
                        " AND "
                    } else {
                        " OR "
                    });
                }
                predicate(sql, columns, part)?;
            }
        }
        Filter::Comparison {
            column,
            operator,
            value,
        } if columns.kind(*column)? == &ColumnKind::DateRange => {
            range_comparison(sql, columns.index(*column)?, *operator, value)?;
        }
        Filter::Comparison {
            column,
            operator,
            value,
        } => {
            columns.reference(sql, *column, true)?;
            sql.push(match operator {
                ComparisonOperator::Equal => " = ",
                ComparisonOperator::NotEqual => " <> ",
                ComparisonOperator::Less => " < ",
                ComparisonOperator::LessOrEqual => " <= ",
                ComparisonOperator::Greater => " > ",
                ComparisonOperator::GreaterOrEqual => " >= ",
            });
            literal(sql, value)?;
        }
        Filter::In {
            column,
            values,
            negated,
        } => {
            if values.is_empty() {
                return Err(ViewRowsError::InvalidQuery);
            }
            columns.reference(sql, *column, true)?;
            sql.push(if *negated { " NOT IN (" } else { " IN (" });
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    sql.push(", ");
                }
                literal(sql, value)?;
            }
            sql.push(")");
        }
        Filter::Has {
            column,
            value,
            negated,
        } => {
            sql.push(if *negated {
                "NOT COALESCE("
            } else {
                "COALESCE("
            });
            literal(sql, value)?;
            sql.push(" = ANY(");
            columns.reference(sql, *column, false)?;
            sql.push("), FALSE)");
        }
        Filter::IsNull { column, negated } => {
            columns.reference(sql, *column, false)?;
            sql.push(if *negated { " IS NOT NULL" } else { " IS NULL" });
        }
        Filter::Like {
            column,
            pattern,
            escape,
            negated,
        } => {
            sql.push("lower(");
            columns.reference(sql, *column, true)?;
            sql.push(" COLLATE \"und-x-icu\") COLLATE \"C\"");
            sql.push(if *negated { " NOT LIKE " } else { " LIKE " });
            sql.push_bind(pattern.to_lowercase());
            sql.push(" ESCAPE ")
                .push_bind(escape.map(|value| value.to_string()).unwrap_or_default());
        }
    }
    sql.push(")");
    Ok(())
}

/// A range compared to a date the way the engine reads it
/// (`DateRange::compare_to`): `=` contains it, `<` ends before it, `<=`
/// starts on or before it, `>` starts after it and `>=` ends on or after it.
fn range_comparison(
    sql: &mut Sql,
    index: usize,
    operator: ComparisonOperator,
    value: &Value,
) -> Result<(), ViewRowsError> {
    let start = format!("v{index}[1]");
    let end = format!("v{index}[2]");
    let side = |sql: &mut Sql, bound: &str, symbol: &str| {
        sql.push(format!("{bound} {symbol} "));
        literal(sql, value)
    };
    match operator {
        ComparisonOperator::Equal => {
            sql.push("(");
            side(sql, &start, "<=")?;
            sql.push(" AND ");
            side(sql, &end, ">=")?;
            sql.push(")");
        }
        ComparisonOperator::NotEqual => {
            sql.push("(");
            side(sql, &end, "<")?;
            sql.push(" OR ");
            side(sql, &start, ">")?;
            sql.push(")");
        }
        ComparisonOperator::Less => side(sql, &end, "<")?,
        ComparisonOperator::LessOrEqual => side(sql, &start, "<=")?,
        ComparisonOperator::Greater => side(sql, &start, ">")?,
        ComparisonOperator::GreaterOrEqual => side(sql, &end, ">=")?,
    }
    Ok(())
}

fn membership_index(
    sql: &mut Sql,
    columns: &Columns<'_>,
    column: Uuid,
    values: &[Value],
) -> Result<(), ViewRowsError> {
    let index = columns.index(column)?;
    // Entity-property columns have no `DATABASE_ROW` GIN-indexed `raw` cell.
    if columns.is_entity_property(index) {
        return Ok(());
    }
    let needles = values
        .iter()
        .map(|value| match (&columns.0[index].column.kind, value) {
            (ColumnKind::Select { .. }, Value::Option(option)) => Some(serde_json::json!({
                "type": "SelectOption", "value": [option.to_string()]
            })),
            (ColumnKind::Entity { .. }, Value::Entity(entity)) => Some(serde_json::json!({
                "type": "EntityReference", "value": [{"entity_id": entity}]
            })),
            _ => None,
        })
        .collect::<Option<Vec<_>>>();
    if let Some(needles) = needles.filter(|values| !values.is_empty()) {
        sql.push("(");
        for (at, needle) in needles.into_iter().enumerate() {
            if at > 0 {
                sql.push(" OR ");
            }
            sql.push(format!("raw{index} @> ")).push_bind(needle);
        }
        sql.push(") AND ");
    }
    Ok(())
}
