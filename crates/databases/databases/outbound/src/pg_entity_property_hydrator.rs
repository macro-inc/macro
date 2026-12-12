//! Batched, access-checked live hydration of entity-property columns onto
//! already-authorized `DATABASE_ROW` property lists.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;

use databases_core::catalog::{
    hydrate_entity_property_definition, is_entity_property_target_applicable,
};
use databases_core::entity_property_hydration::{
    EntityPropertyCellHydrator, EntityPropertyRowHydrator,
};
use databases_core::models::{ColumnConfig, EntityPropertySourceKind, PropertyDefinitionId};
use databases_types::{EntityPropertyTarget, RowId};
use macro_user_id::user_id::MacroUserIdStr;
use properties_outbound::{entity_properties_get_query, property_definition_queries};
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use properties_types::service::property_definition_with_options::PropertyDefinitionWithOptions;
use properties_types::service::property_value::PropertyValue;
use properties_types::shared::PropertyOwner;
use properties_types::{EntityReference, EntityType};
use sqlx::PgPool;
use tracing::Instrument;
use uuid::Uuid;

use crate::viewer_access::load_viewer_source_ids;

/// PostgreSQL adapter implementing [`EntityPropertyRowHydrator`] and
/// [`EntityPropertyCellHydrator`].
#[derive(Debug, Clone)]
pub struct PgEntityPropertyHydrator {
    pool: PgPool,
}

impl PgEntityPropertyHydrator {
    /// Construct a hydrator backed by MacroDB.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

struct RowEntityPropertySpec {
    row_id: RowId,
    placeholder_definition_id: PropertyDefinitionId,
    source_definition_id: PropertyDefinitionId,
    source_kind: EntityPropertySourceKind,
    target_property_id: PropertyDefinitionId,
}

fn parse_source_kind(label: &str) -> Option<EntityPropertySourceKind> {
    match label {
        "DOCUMENT" => Some(EntityPropertySourceKind::Document),
        "TASK" => Some(EntityPropertySourceKind::Task),
        "INITIATIVE" => Some(EntityPropertySourceKind::Initiative),
        "COMPANY" => Some(EntityPropertySourceKind::Company),
        "CONTACT" => Some(EntityPropertySourceKind::Contact),
        _ => None,
    }
}

/// Deterministic synthetic `EntityProperty.id` for a projected entity-property cell.
pub(crate) fn projected_property_id(
    row_id: RowId,
    placeholder_definition_id: PropertyDefinitionId,
) -> Uuid {
    Uuid::new_v5(&row_id.into_uuid(), placeholder_definition_id.as_bytes())
}

/// Extract a single referenced entity UUID from a cell's [`PropertyValue`].
fn single_entity_ref_from_value(
    value: &PropertyValue,
    expected_entity_type: EntityType,
) -> Option<(String, Uuid)> {
    let PropertyValue::EntityRef(refs) = value else {
        return None;
    };
    if refs.len() != 1 || refs[0].entity_type != expected_entity_type {
        return None;
    }
    let parsed = Uuid::parse_str(&refs[0].entity_id).ok()?;
    Some((refs[0].entity_id.clone(), parsed))
}

/// Extract a single referenced entity UUID from a row's stored `DATABASE_ROW` cells.
fn single_entity_ref_id(
    row_props: &[EntityPropertyWithDefinition],
    source_definition_id: PropertyDefinitionId,
    expected_entity_type: EntityType,
) -> Option<(String, Uuid)> {
    let prop = row_props
        .iter()
        .find(|entry| entry.property.property_definition_id == source_definition_id)?;
    single_entity_ref_from_value(prop.value.as_ref()?, expected_entity_type)
}

struct ResolvedHydration {
    definitions: HashMap<Uuid, PropertyDefinitionWithOptions>,
    resolved: Vec<(RowEntityPropertySpec, EntityPropertyWithDefinition)>,
}

impl PgEntityPropertyHydrator {
    async fn allowed_documents(
        &self,
        viewer_source_ids: &[String],
        doc_uuids: &[Uuid],
    ) -> Result<HashMap<String, bool>, sqlx::Error> {
        if doc_uuids.is_empty() || viewer_source_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let doc_ids: Vec<String> = doc_uuids.iter().map(Uuid::to_string).collect();
        let rows = sqlx::query!(
            r#"
            SELECT
                doc.id AS "id!",
                (dst.sub_type = 'task') AS "is_task"
            FROM "Document" doc
            LEFT JOIN document_sub_type dst ON dst.document_id = doc.id
            WHERE doc.id = ANY($1::text[])
              AND doc."deletedAt" IS NULL
              AND (
                  EXISTS (
                      SELECT 1
                      FROM entity_access ea
                      WHERE ea.entity_id = (
                          CASE
                              WHEN doc.id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                              THEN doc.id::uuid
                          END
                      )
                        AND ea.entity_type = 'document'
                        AND ea.source_id = ANY($2::text[])
                  )
                  OR EXISTS (
                      SELECT 1
                      FROM "DocumentPermission" dp
                      JOIN "SharePermission" sp ON sp.id = dp."sharePermissionId"
                      WHERE dp."documentId" = doc.id
                        AND document_id_is_guessable(doc.id, doc.owner) IS NOT TRUE
                        AND sp."linkShareAccessLevel" IS NOT NULL
                        AND sp."linkShare" = 'TEAM'
                        AND EXISTS (
                            SELECT 1
                            FROM owner_team(doc.owner) ot
                            WHERE ot.team_id::text = ANY($2::text[])
                        )
                  )
              )
            "#,
            &doc_ids,
            viewer_source_ids,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (row.id, row.is_task.unwrap_or(false)))
            .collect())
    }

    async fn allowed_initiatives(
        &self,
        viewer_source_ids: &[String],
        initiative_ids: &[Uuid],
    ) -> Result<HashSet<String>, sqlx::Error> {
        if initiative_ids.is_empty() || viewer_source_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let ids = sqlx::query_scalar!(
            r#"
            SELECT ini.id AS "id!"
            FROM initiative ini
            WHERE ini.id = ANY($1::uuid[])
              AND (
                  EXISTS (
                      SELECT 1
                      FROM entity_access ea
                      WHERE ea.entity_id = ini.id
                        AND ea.entity_type = 'initiative'
                        AND ea.source_id = ANY($2::text[])
                  )
                  OR EXISTS (
                      SELECT 1
                      FROM "SharePermission" sp
                      JOIN team_user owner_team ON owner_team.user_id = ini.owner_user_id
                      WHERE sp.id = ini.share_permission_id
                        AND sp."linkShareAccessLevel" IS NOT NULL
                        AND sp."linkShare" = 'TEAM'
                        AND owner_team.team_id::text = ANY($2::text[])
                  )
              )
            "#,
            initiative_ids,
            viewer_source_ids,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(ids.into_iter().map(|id| id.to_string()).collect())
    }

    async fn allowed_companies(
        &self,
        user_id: &str,
        company_ids: &[Uuid],
    ) -> Result<HashSet<String>, sqlx::Error> {
        if company_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let ids = sqlx::query_scalar!(
            r#"
            SELECT c.id AS "id!"
            FROM crm_companies c
            JOIN team_user tu
              ON tu.team_id = c.team_id
             AND tu.user_id = $1
            WHERE c.id = ANY($2::uuid[])
              AND (tu.crm_access OR tu.team_role <> 'member')
              AND (NOT c.hidden OR tu.team_role <> 'member')
              AND (c.visibility = 'team' OR c.user_id = $1)
            "#,
            user_id,
            company_ids,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(ids.into_iter().map(|id| id.to_string()).collect())
    }

    async fn allowed_contacts(
        &self,
        user_id: &str,
        contact_ids: &[Uuid],
    ) -> Result<HashSet<String>, sqlx::Error> {
        if contact_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let ids = sqlx::query_scalar!(
            r#"
            SELECT ct.id AS "id!"
            FROM crm_contacts ct
            JOIN team_user tu
              ON tu.team_id = ct.team_id
             AND tu.user_id = $1
            LEFT JOIN crm_companies co ON co.id = ct.company_id
            WHERE ct.id = ANY($2::uuid[])
              AND (tu.crm_access OR tu.team_role <> 'member')
              AND (NOT (ct.hidden OR co.hidden IS TRUE) OR tu.team_role <> 'member')
              AND (ct.visibility = 'team' OR ct.user_id = $1)
              AND (
                  ct.company_id IS NULL
                  OR (co.team_id = ct.team_id AND (co.visibility = 'team' OR co.user_id = $1))
              )
            "#,
            user_id,
            contact_ids,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(ids.into_iter().map(|id| id.to_string()).collect())
    }
    #[tracing::instrument(
        name = "database.entity_property.hydrate",
        skip_all,
        fields(
            database.rows = row_uuids.len() as i64,
            database.entity_property_columns = tracing::field::Empty,
            database.referenced_entities = tracing::field::Empty,
        ),
        err
    )]
    async fn resolve_projected(
        &self,
        user_id: &MacroUserIdStr<'static>,
        row_uuids: &[Uuid],
        source_ref: impl Fn(RowId, PropertyDefinitionId, EntityType) -> Option<(String, Uuid)>,
    ) -> Result<ResolvedHydration, rootcause::Report> {
        if row_uuids.is_empty() {
            return Ok(ResolvedHydration {
                definitions: HashMap::new(),
                resolved: Vec::new(),
            });
        }

        let raw_specs = sqlx::query!(
            r#"
            SELECT
                r.id AS "row_id!",
                ep_col.property_definition_id AS "placeholder_definition_id!",
                src_col.property_definition_id AS "source_definition_id!",
                src_pd.specific_entity_type::text AS "source_entity_type",
                ep_col.config AS "config!"
            FROM database_rows r
            JOIN database_columns ep_col
              ON ep_col.table_id = r.table_id
             AND ep_col.config->>'kind' = 'entity_property'
            JOIN database_columns src_col
              ON src_col.table_id = r.table_id
             AND src_col.id::text = ep_col.config->>'source_column_id'
            JOIN property_definitions src_pd
              ON src_pd.id = src_col.property_definition_id
             AND src_pd.data_type = 'ENTITY'::property_data_type
             AND NOT src_pd.is_multi_select
            WHERE r.id = ANY($1::uuid[])
            "#,
            row_uuids,
        )
        .fetch_all(&self.pool)
        .instrument(tracing::info_span!("database.entity_property.load_specs"))
        .await
        .map_err(|err| rootcause::report!(err))?;

        if raw_specs.is_empty() {
            tracing::Span::current().record("database.entity_property_columns", 0_i64);
            tracing::Span::current().record("database.referenced_entities", 0_i64);
            return Ok(ResolvedHydration {
                definitions: HashMap::new(),
                resolved: Vec::new(),
            });
        }

        let mut specs = Vec::with_capacity(raw_specs.len());
        let mut all_def_ids = HashSet::new();
        let mut target_def_ids = HashSet::new();
        for raw in raw_specs {
            let Some(source_kind) = raw
                .source_entity_type
                .as_deref()
                .and_then(parse_source_kind)
            else {
                continue;
            };
            let Ok(ColumnConfig::EntityProperty { target, .. }) =
                serde_json::from_value::<ColumnConfig>(raw.config)
            else {
                continue;
            };
            let EntityPropertyTarget::Property { property_id } = target;
            let target_property_id = property_id.into_uuid();
            all_def_ids.insert(raw.placeholder_definition_id);
            all_def_ids.insert(target_property_id);
            target_def_ids.insert(target_property_id);
            specs.push(RowEntityPropertySpec {
                row_id: RowId::from_uuid(raw.row_id),
                placeholder_definition_id: raw.placeholder_definition_id,
                source_definition_id: raw.source_definition_id,
                source_kind,
                target_property_id,
            });
        }
        if specs.is_empty() {
            return Ok(ResolvedHydration {
                definitions: HashMap::new(),
                resolved: Vec::new(),
            });
        }

        let unique_placeholders: HashSet<Uuid> = specs
            .iter()
            .map(|spec| spec.placeholder_definition_id)
            .collect();
        tracing::Span::current().record(
            "database.entity_property_columns",
            unique_placeholders.len() as i64,
        );

        let all_def_ids_vec: Vec<Uuid> = all_def_ids.into_iter().collect();
        let definitions: HashMap<Uuid, _> =
            property_definition_queries::get_property_definitions_with_options(
                &self.pool,
                &all_def_ids_vec,
            )
            .await
            .map_err(|err| rootcause::report!(err))?
            .into_iter()
            .map(|def| (def.definition.id, def))
            .collect();

        // Enforce #13983 definition visibility for every referenced target property.
        let team_target_ids: Vec<Uuid> = target_def_ids
            .iter()
            .copied()
            .filter(|id| {
                definitions
                    .get(id)
                    .is_some_and(|def| matches!(def.definition.owner, PropertyOwner::Team { .. }))
            })
            .collect();
        let visible_team_ids: HashSet<Uuid> = if team_target_ids.is_empty() {
            HashSet::new()
        } else {
            property_definition_queries::get_editable_property_definition_ids(
                &self.pool,
                &team_target_ids,
                user_id.as_ref(),
            )
            .await
            .map_err(|err| rootcause::report!(err))?
            .into_iter()
            .collect()
        };

        let is_target_visible = |target_id: Uuid, source_kind: EntityPropertySourceKind| -> bool {
            let Some(target_def) = definitions.get(&target_id) else {
                return false;
            };
            let visible = match &target_def.definition.owner {
                PropertyOwner::System => true,
                PropertyOwner::User { user_id: owner } => owner == user_id.as_ref(),
                PropertyOwner::Team { .. } => visible_team_ids.contains(&target_id),
                PropertyOwner::Database { .. } => false,
            };
            visible
                && is_entity_property_target_applicable(
                    &target_def.definition,
                    source_kind.entity_type(),
                )
        };

        // Match each visible spec to the single entity referenced by the row's source cell.
        let mut candidates: Vec<(RowEntityPropertySpec, String, Uuid)> = Vec::new();
        let mut doc_uuids = HashSet::new();
        let mut initiative_uuids = HashSet::new();
        let mut company_uuids = HashSet::new();
        let mut contact_uuids = HashSet::new();
        let mut visible_target_ids = HashSet::new();

        for spec in specs {
            if !definitions.contains_key(&spec.placeholder_definition_id)
                || !is_target_visible(spec.target_property_id, spec.source_kind)
            {
                continue;
            }
            let Some((entity_id, entity_uuid)) = source_ref(
                spec.row_id,
                spec.source_definition_id,
                spec.source_kind.entity_type(),
            ) else {
                continue;
            };
            visible_target_ids.insert(spec.target_property_id);
            match spec.source_kind {
                EntityPropertySourceKind::Document | EntityPropertySourceKind::Task => {
                    doc_uuids.insert(entity_uuid);
                }
                EntityPropertySourceKind::Initiative => {
                    initiative_uuids.insert(entity_uuid);
                }
                EntityPropertySourceKind::Company => {
                    company_uuids.insert(entity_uuid);
                }
                EntityPropertySourceKind::Contact => {
                    contact_uuids.insert(entity_uuid);
                }
            }
            candidates.push((spec, entity_id, entity_uuid));
        }

        if candidates.is_empty() {
            tracing::Span::current().record("database.referenced_entities", 0_i64);
            return Ok(ResolvedHydration {
                definitions,
                resolved: Vec::new(),
            });
        }

        // One batched access check per entity kind present on the page.
        let viewer_source_ids = if !doc_uuids.is_empty() || !initiative_uuids.is_empty() {
            load_viewer_source_ids(&self.pool, user_id.as_ref())
                .await
                .map_err(|err| rootcause::report!(err))?
        } else {
            Vec::new()
        };

        let doc_uuid_vec: Vec<Uuid> = doc_uuids.into_iter().collect();
        let initiative_uuid_vec: Vec<Uuid> = initiative_uuids.into_iter().collect();
        let company_uuid_vec: Vec<Uuid> = company_uuids.into_iter().collect();
        let contact_uuid_vec: Vec<Uuid> = contact_uuids.into_iter().collect();

        let allowed_docs = self
            .allowed_documents(&viewer_source_ids, &doc_uuid_vec)
            .await
            .map_err(|err| rootcause::report!(err))?;
        let allowed_inits = self
            .allowed_initiatives(&viewer_source_ids, &initiative_uuid_vec)
            .await
            .map_err(|err| rootcause::report!(err))?;
        let allowed_cos = self
            .allowed_companies(user_id.as_ref(), &company_uuid_vec)
            .await
            .map_err(|err| rootcause::report!(err))?;
        let allowed_cts = self
            .allowed_contacts(user_id.as_ref(), &contact_uuid_vec)
            .await
            .map_err(|err| rootcause::report!(err))?;

        let mut allowed_refs: HashSet<(EntityType, String)> = HashSet::new();
        let mut resolved_candidates: Vec<(RowEntityPropertySpec, EntityType, String)> = Vec::new();
        for (spec, entity_id, _) in candidates {
            let storage_type = match spec.source_kind {
                EntityPropertySourceKind::Document => {
                    let Some(&is_task) = allowed_docs.get(&entity_id) else {
                        continue;
                    };
                    if is_task {
                        EntityType::Task
                    } else {
                        EntityType::Document
                    }
                }
                EntityPropertySourceKind::Task => {
                    if !allowed_docs.get(&entity_id).copied().unwrap_or(false) {
                        continue;
                    }
                    EntityType::Task
                }
                EntityPropertySourceKind::Initiative => {
                    if !allowed_inits.contains(&entity_id) {
                        continue;
                    }
                    EntityType::Initiative
                }
                EntityPropertySourceKind::Company => {
                    if !allowed_cos.contains(&entity_id) {
                        continue;
                    }
                    EntityType::Company
                }
                EntityPropertySourceKind::Contact => {
                    if !allowed_cts.contains(&entity_id) {
                        continue;
                    }
                    EntityType::Contact
                }
            };
            allowed_refs.insert((storage_type, entity_id.clone()));
            resolved_candidates.push((spec, storage_type, entity_id));
        }

        tracing::Span::current().record("database.referenced_entities", allowed_refs.len() as i64);
        if resolved_candidates.is_empty() {
            return Ok(ResolvedHydration {
                definitions,
                resolved: Vec::new(),
            });
        }

        let entity_refs: Vec<EntityReference> = allowed_refs
            .into_iter()
            .map(|(entity_type, entity_id)| EntityReference {
                entity_id,
                entity_type,
                specific_message_id: None,
            })
            .collect();
        let visible_target_vec: Vec<Uuid> = visible_target_ids.into_iter().collect();

        let fetched = entity_properties_get_query::get_bulk_entity_properties_values_filtered(
            &self.pool,
            &entity_refs,
            &visible_target_vec,
            None,
        )
        .instrument(tracing::info_span!(
            "database.entity_property.load_values",
            entity_count = entity_refs.len() as i64,
            property_count = visible_target_vec.len() as i64,
        ))
        .await
        .map_err(|err| rootcause::report!(err))?;

        let mut value_lookup: HashMap<(EntityType, String, Uuid), EntityPropertyWithDefinition> =
            HashMap::new();
        for props in fetched.into_values() {
            for entry in props {
                value_lookup.insert(
                    (
                        entry.property.entity_type,
                        entry.property.entity_id.clone(),
                        entry.property.property_definition_id,
                    ),
                    entry,
                );
            }
        }

        let mut resolved = Vec::with_capacity(resolved_candidates.len());
        for (spec, storage_type, entity_id) in resolved_candidates {
            if let Some(source_entry) =
                value_lookup.get(&(storage_type, entity_id, spec.target_property_id))
            {
                resolved.push((spec, source_entry.clone()));
            }
        }

        Ok(ResolvedHydration {
            definitions,
            resolved,
        })
    }
}

impl EntityPropertyRowHydrator for PgEntityPropertyHydrator {
    async fn hydrate_rows(
        &self,
        user_id: &MacroUserIdStr<'static>,
        rows: &mut HashMap<RowId, Vec<EntityPropertyWithDefinition>>,
    ) -> Result<(), rootcause::Report> {
        if rows.is_empty() {
            return Ok(());
        }
        let row_uuids: Vec<Uuid> = rows.keys().map(|id| id.into_uuid()).collect();
        let ResolvedHydration {
            definitions,
            resolved,
        } = self
            .resolve_projected(user_id, &row_uuids, |row_id, source_def_id, entity_type| {
                let row_props = rows.get(&row_id)?;
                single_entity_ref_id(row_props, source_def_id, entity_type)
            })
            .await?;

        for (spec, source_entry) in resolved {
            let (Some(placeholder), Some(target_def)) = (
                definitions.get(&spec.placeholder_definition_id),
                definitions.get(&spec.target_property_id),
            ) else {
                continue;
            };
            let hydrated_def = hydrate_entity_property_definition(placeholder, target_def);
            let mut projected_property = source_entry.property;
            // Derive a deterministic synthetic id per (row, placeholder column) so
            // normalized GraphQL caches never collide across rows, columns, or the
            // source entity's own `GraphqlProperty:<id>` record.
            projected_property.id =
                projected_property_id(spec.row_id, spec.placeholder_definition_id);
            projected_property.entity_id = spec.row_id.to_string();
            projected_property.entity_type = EntityType::DatabaseRow;
            projected_property.property_definition_id = spec.placeholder_definition_id;

            let row_props = rows.entry(spec.row_id).or_default();
            if !row_props.iter().any(|existing| {
                existing.property.property_definition_id == spec.placeholder_definition_id
            }) {
                row_props.push(EntityPropertyWithDefinition {
                    property: projected_property,
                    definition: hydrated_def.definition,
                    value: source_entry.value,
                    options: (!hydrated_def.property_options.is_empty())
                        .then_some(hydrated_def.property_options),
                });
            }
        }

        Ok(())
    }
}

impl EntityPropertyCellHydrator for PgEntityPropertyHydrator {
    fn hydrate_storage_cells<'a>(
        &'a self,
        user_id: &'a MacroUserIdStr<'static>,
        rows: &'a mut HashMap<RowId, HashMap<PropertyDefinitionId, PropertyValue>>,
    ) -> Pin<Box<dyn Future<Output = Result<(), rootcause::Report>> + Send + 'a>> {
        Box::pin(async move {
            if rows.is_empty() {
                return Ok(());
            }
            let row_uuids: Vec<Uuid> = rows.keys().map(|id| id.into_uuid()).collect();
            let ResolvedHydration { resolved, .. } = self
                .resolve_projected(user_id, &row_uuids, |row_id, source_def_id, entity_type| {
                    let value = rows.get(&row_id)?.get(&source_def_id)?;
                    single_entity_ref_from_value(value, entity_type)
                })
                .await?;

            for (spec, source_entry) in resolved {
                if let Some(value) = source_entry.value {
                    rows.entry(spec.row_id)
                        .or_default()
                        .entry(spec.placeholder_definition_id)
                        .or_insert(value);
                }
            }

            Ok(())
        })
    }
}
