//! Lists that require a reference property's value (My tasks, a project's
//! tasks, a company's records) start from the rows holding it.
//!
//! A filter whose top-level `AND` path requires an entity-reference value of an
//! [indexed reference property](INDEXED_REFERENCE_PROPERTIES) can match only
//! entities holding that value, and the property's partial GIN index lists
//! them. When an arm can return at most [`MAX_NAMED_CANDIDATES`] of those rows,
//! it reads them from the index and checks the rest of its filter, and access,
//! on each, instead of reading every grant the viewer holds and leaving the
//! order of the two to the statistics.

use filter_ast::ExprFrame;
use item_filters::ast::{
    EntityFilterAst,
    properties::{EntityRefId, PropertiesLiteral, PropertyEntityType, PropertyMatchValue},
};
use recursion::CollapsibleExt;
use sqlx::PgConnection;
use system_properties_core::model::SystemPropertyKey;
use tracing::Instrument;
use uuid::Uuid;

use super::MAX_NAMED_CANDIDATES;
use crate::pg_soup_repo::candidate_gates::UUID_PATTERN;

/// A reference property whose rows a partial GIN index on `entity_properties`
/// lists: `USING gin ((values->'value') jsonb_path_ops) WHERE
/// property_definition_id = …`. Adding such an index is how a property opts in;
/// `the_list_matches_the_partial_reference_indexes` fails until it is listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pg_soup_repo) struct IndexedReferenceProperty {
    pub(in crate::pg_soup_repo) property_definition_id: Uuid,
    pub(in crate::pg_soup_repo) index: &'static str,
}

/// Every [`IndexedReferenceProperty`].
pub(in crate::pg_soup_repo) const INDEXED_REFERENCE_PROPERTIES: [IndexedReferenceProperty; 4] = [
    IndexedReferenceProperty {
        property_definition_id: SystemPropertyKey::ASSIGNEES_UUID,
        index: "idx_ep_assignee_value_gin",
    },
    IndexedReferenceProperty {
        property_definition_id: SystemPropertyKey::PROJECT_UUID,
        index: "idx_ep_project_value_gin",
    },
    IndexedReferenceProperty {
        property_definition_id: SystemPropertyKey::COMPANIES_UUID,
        index: "idx_ep_companies_value_gin",
    },
    IndexedReferenceProperty {
        property_definition_id: SystemPropertyKey::CONTACTS_UUID,
        index: "idx_ep_contacts_value_gin",
    },
];

/// A union arm whose filter reads `entity_properties`, and the
/// `property_entity_type` values its entities' rows carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pg_soup_repo) enum ReferenceArm {
    Documents,
    Chats,
    Projects,
    Initiatives,
    DatabaseRows,
    CalendarEvents,
}

impl ReferenceArm {
    #[cfg(test)]
    pub(in crate::pg_soup_repo) const ALL: [Self; 6] = [
        Self::Documents,
        Self::Chats,
        Self::Projects,
        Self::Initiatives,
        Self::DatabaseRows,
        Self::CalendarEvents,
    ];

    /// A document's rows are `DOCUMENT` or, for a task, `TASK`.
    fn entity_types(self) -> &'static [PropertyEntityType] {
        match self {
            Self::Documents => &[PropertyEntityType::Document, PropertyEntityType::Task],
            Self::Chats => &[PropertyEntityType::Chat],
            Self::Projects => &[PropertyEntityType::Project],
            Self::Initiatives => &[PropertyEntityType::Initiative],
            Self::DatabaseRows => &[PropertyEntityType::DatabaseRow],
            Self::CalendarEvents => &[PropertyEntityType::CalendarEvent],
        }
    }

    fn slot(self) -> usize {
        match self {
            Self::Documents => 0,
            Self::Chats => 1,
            Self::Projects => 2,
            Self::Initiatives => 3,
            Self::DatabaseRows => 4,
            Self::CalendarEvents => 5,
        }
    }
}

/// A value of an [`IndexedReferenceProperty`] every row the filter admits
/// must hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::pg_soup_repo) struct RequiredPropertyReference {
    pub(in crate::pg_soup_repo) property_definition_id: Uuid,
    pub(in crate::pg_soup_repo) entity_id: EntityRefId,
    /// The literal's own entity type, which narrows every arm's rows.
    pub(in crate::pg_soup_repo) entity_type: Option<PropertyEntityType>,
}

impl RequiredPropertyReference {
    /// The first indexed reference on the properties filter's top-level `AND`
    /// path, or `None` when the filter can admit a row without one.
    pub(in crate::pg_soup_repo) fn required_by(filter: &EntityFilterAst) -> Option<Self> {
        filter.properties_filter.as_deref().and_then(|expr| {
            expr.collapse_frames(
                |frame: ExprFrame<Option<Self>, PropertiesLiteral>| match frame {
                    ExprFrame::And(a, b) => a.or(b),
                    ExprFrame::Or(_, _) | ExprFrame::Not(_) => None,
                    ExprFrame::Literal(PropertiesLiteral {
                        property_definition_id,
                        entity_type,
                        value: PropertyMatchValue::EntityRef(entity_id),
                    }) if INDEXED_REFERENCE_PROPERTIES.iter().any(|indexed| {
                        indexed.property_definition_id == property_definition_id
                    }) =>
                    {
                        Some(Self {
                            property_definition_id,
                            entity_id,
                            entity_type,
                        })
                    }
                    ExprFrame::Literal(_) => None,
                },
            )
        })
    }

    /// The entity types of `arm`'s rows the reference can match.
    fn entity_types(&self, arm: ReferenceArm) -> Vec<PropertyEntityType> {
        arm.entity_types()
            .iter()
            .copied()
            .filter(|entity_type| self.entity_type.is_none_or(|only| only == *entity_type))
            .collect()
    }

    /// How many rows of each arm's entity types hold the reference, in the
    /// query's snapshot. It reads at most one past [`MAX_NAMED_CANDIDATES`]
    /// rows per arm, of any entity type: the property's index cannot tell
    /// them apart, so a cap on the matching types alone would read every row
    /// that holds the value. An arm's count is exact when fewer rows than
    /// that hold it in all.
    pub(in crate::pg_soup_repo) async fn count(
        self,
        connection: &mut PgConnection,
        arms: &[ReferenceArm],
    ) -> Result<ReferencedArms, sqlx::Error> {
        let mut rows = [None; 6];
        if arms.is_empty() {
            return Ok(ReferencedArms {
                reference: self,
                rows,
            });
        }
        let budget = i64::try_from(MAX_NAMED_CANDIDATES).unwrap_or(i64::MAX) + 1;
        let examined = budget.saturating_mul(i64::try_from(arms.len()).unwrap_or(i64::MAX));
        let span = tracing::info_span!(
            "soup.sql.count_property_reference",
            property_definition_id = %self.property_definition_id,
            arms = arms.len(),
            rows = tracing::field::Empty
        );
        // One row per entity type, as a JSON object: `persistent(false)`
        // plans it for the property it names, so the partial index applies.
        let held = sqlx::query_scalar!(
            r#"
            SELECT COALESCE(jsonb_object_agg(counted.entity_type, counted.rows), '{}') AS "held!"
            FROM (
                SELECT held.entity_type, COUNT(*) AS rows
                FROM (
                    SELECT ep.entity_type
                    FROM entity_properties ep
                    WHERE ep.property_definition_id = $1
                        AND ep.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', $2::text))
                    LIMIT $3
                ) held
                GROUP BY held.entity_type
            ) counted
            "#,
            self.property_definition_id,
            self.entity_id.to_string(),
            examined
        )
        .persistent(false)
        .fetch_one(connection)
        .instrument(span.clone())
        .await?;
        let held = held.as_object().cloned().unwrap_or_default();
        let rows_of = |entity_type: PropertyEntityType| {
            held.get(&entity_type.to_string())
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0)
        };
        let total: i64 = held.values().filter_map(serde_json::Value::as_i64).sum();
        span.record("rows", total);
        if total < examined {
            for &arm in arms {
                let matching: i64 = self.entity_types(arm).into_iter().map(rows_of).sum();
                rows[arm.slot()] = u32::try_from(matching).ok().filter(|&matching| {
                    usize::try_from(matching).is_ok_and(|matching| matching <= MAX_NAMED_CANDIDATES)
                });
            }
        }
        Ok(ReferencedArms {
            reference: self,
            rows,
        })
    }
}

/// A [`RequiredPropertyReference`] and, per arm, how many of its rows that arm
/// can return, when counted at most [`MAX_NAMED_CANDIDATES`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::pg_soup_repo) struct ReferencedArms {
    reference: RequiredPropertyReference,
    rows: [Option<u32>; 6],
}

impl ReferencedArms {
    /// Every arm with `rows` of its rows, as a test builds them.
    #[cfg(test)]
    pub(in crate::pg_soup_repo) fn every_arm(
        reference: RequiredPropertyReference,
        rows: u32,
    ) -> Self {
        let mut counted = [None; 6];
        for arm in ReferenceArm::ALL {
            counted[arm.slot()] = Some(rows);
        }
        Self {
            reference,
            rows: counted,
        }
    }

    /// How `arm` starts, when it starts from the reference.
    pub(in crate::pg_soup_repo) fn arm(&self, arm: ReferenceArm) -> Option<ReferencedArm<'_>> {
        self.rows[arm.slot()].map(|rows| ReferencedArm {
            reference: &self.reference,
            arm,
            rows,
        })
    }
}

/// An arm that starts from the rows holding its required reference.
#[derive(Clone, Copy, Debug)]
pub(in crate::pg_soup_repo) struct ReferencedArm<'a> {
    reference: &'a RequiredPropertyReference,
    arm: ReferenceArm,
    rows: u32,
}

impl ReferencedArm<'_> {
    /// The arm's candidates: its entity types' rows that hold the reference,
    /// read from the property's GIN index. `rows` is their count in the same
    /// snapshot: a constant `LIMIT` Postgres takes as its estimate, which
    /// never removes a row. `id_sql` is the arm's text id; a `uuid` id
    /// (`uuid_id`) compares a guarded cast instead, so its key index answers.
    pub(in crate::pg_soup_repo) fn candidates(self, id_sql: &str, uuid_id: bool) -> String {
        let RequiredPropertyReference {
            property_definition_id,
            entity_id,
            ..
        } = self.reference;
        let types = self
            .reference
            .entity_types(self.arm)
            .iter()
            .map(|entity_type| format!("'{entity_type}'"))
            .collect::<Vec<_>>()
            .join(", ");
        let types = if types.is_empty() {
            "NULL".to_owned()
        } else {
            types
        };
        let entity_id = entity_id.to_string().replace('\'', "''");
        let selected = if uuid_id {
            format!(
                "CASE WHEN ep_bound.entity_id ~ '{UUID_PATTERN}' THEN ep_bound.entity_id::uuid END"
            )
        } else {
            "ep_bound.entity_id".to_owned()
        };
        format!(
            r#"{id_sql} IN (
                    SELECT {selected}
                    FROM entity_properties ep_bound
                    WHERE ep_bound.property_definition_id = '{property_definition_id}'
                        AND ep_bound.values->'value' @> jsonb_build_array(jsonb_build_object('entity_id', '{entity_id}'))
                        AND ep_bound.entity_type IN ({types})
                    LIMIT {rows}
                )"#,
            rows = self.rows,
        )
    }
}
