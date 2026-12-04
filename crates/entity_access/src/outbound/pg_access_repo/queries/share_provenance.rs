//! How a batch of entities reached one viewer, read from `entity_access`.

#[cfg(test)]
mod test;

use std::collections::{HashMap, HashSet};

use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use model_entity::EntityType;
use models_entity_access_management::EntityAccessSourceType;
use sqlx::PgPool;
use uuid::Uuid;

use super::SourceIds;
use crate::domain::models::{EntityShareProvenance, ShareProvenanceKind};

/// The grant that decides how the viewer reached a requested entity, with
/// the channel or team it came through.
struct Grant {
    entity_id: Uuid,
    entity_type: String,
    source_id: String,
    source_type: EntityAccessSourceType,
    channel_id: Option<Uuid>,
    channel_is_dm: Option<bool>,
    channel_name: Option<String>,
    team_id: Option<Uuid>,
    team_name: Option<String>,
}

/// Resolves how each entity reached the viewer, in one statement: the
/// requested `(entity_id, entity_type)` pairs probe `entity_access` by its
/// entity index, keep the grants whose source is one of the viewer's, join
/// each channel or team grant to its row by primary key, and return the most
/// direct grant per entity. Only sources the viewer belongs to are read, so
/// no other channel or team is exposed. Runs read-only under a 5 s
/// `statement_timeout`.
#[tracing::instrument(
    err,
    skip(pool, user_id, source_ids, entities),
    fields(entity_count = entities.len())
)]
pub async fn get_entities_share_provenance(
    pool: &PgPool,
    user_id: &MacroUserId<Lowercase<'_>>,
    source_ids: &SourceIds,
    entities: &[(Uuid, EntityType)],
) -> Result<Vec<EntityShareProvenance>, sqlx::Error> {
    if entities.is_empty() || source_ids.0.is_empty() {
        return Ok(Vec::new());
    }

    let mut entity_ids = Vec::with_capacity(entities.len());
    let mut entity_types = Vec::with_capacity(entities.len());
    let mut seen = HashSet::with_capacity(entities.len());
    for &(id, entity_type) in entities {
        if seen.insert((id, entity_type)) {
            entity_ids.push(id);
            entity_types.push(entity_type.as_ref().to_owned());
        }
    }

    let mut transaction = pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *transaction)
        .await?;
    let grants = sqlx::query_file_as!(
        Grant,
        "src/outbound/pg_access_repo/queries/share_provenance/grants.sql",
        &entity_ids,
        &entity_types,
        &source_ids.0,
        user_id.as_ref(),
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;

    let type_by_name: HashMap<&str, EntityType> = entities
        .iter()
        .map(|(_, entity_type)| (entity_type.as_ref(), *entity_type))
        .collect();
    let mut by_entity: HashMap<(Uuid, EntityType), EntityShareProvenance> = grants
        .into_iter()
        .filter_map(|grant| {
            let entity_type = *type_by_name.get(grant.entity_type.as_str())?;
            let entry = provenance(user_id.as_ref(), entity_type, grant)?;
            Some(((entry.entity_id, entity_type), entry))
        })
        .collect();

    // In the caller's order, once per entity.
    Ok(entities
        .iter()
        .filter_map(|key| by_entity.remove(key))
        .collect())
}

/// The provenance one grant gives, if it is one that counts: the viewer's
/// own user grant, or a grant to a channel or team row that still exists.
fn provenance(
    viewer_id: &str,
    entity_type: EntityType,
    grant: Grant,
) -> Option<EntityShareProvenance> {
    let base = EntityShareProvenance {
        entity_id: grant.entity_id,
        entity_type,
        kind: ShareProvenanceKind::Direct,
        channel_id: None,
        channel_name: None,
        team_id: None,
        team_name: None,
    };
    match grant.source_type {
        EntityAccessSourceType::User if grant.source_id == viewer_id => Some(base),
        EntityAccessSourceType::Channel => {
            let channel_id = grant.channel_id?;
            let is_dm = grant.channel_is_dm?;
            Some(EntityShareProvenance {
                kind: if is_dm {
                    ShareProvenanceKind::Dm
                } else {
                    ShareProvenanceKind::Channel
                },
                channel_id: Some(channel_id),
                // A direct message's name is its participants, not a label.
                channel_name: if is_dm { None } else { grant.channel_name },
                ..base
            })
        }
        EntityAccessSourceType::Team => Some(EntityShareProvenance {
            kind: ShareProvenanceKind::Team,
            team_id: Some(grant.team_id?),
            team_name: Some(grant.team_name?),
            ..base
        }),
        EntityAccessSourceType::User | EntityAccessSourceType::Bot => None,
    }
}
