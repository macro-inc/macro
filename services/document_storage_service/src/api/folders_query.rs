//! GraphQL folders reader backed by the projects domain service.

use std::{collections::HashMap, sync::Arc};

use async_graphql::async_trait::async_trait;
use chrono::{TimeZone, Utc};
use graphql_soup::{FoldersQueryError, FoldersQueryReader};
use macro_user_id::user_id::MacroUserIdStr;
use model::project::Project;
use model_entity::EntityAppearance;
use models_soup::project::SoupProject;
use projects_hex::domain::ports::ProjectService;
use sqlx::PgPool;
use uuid::Uuid;

use crate::api::context::ProjectService as DssProjectService;

/// Adapts [`ProjectService::list_accessible_projects`] into Soup projects for GraphQL,
/// enriching initiative backing folders with their linked initiative's appearance.
#[derive(Clone)]
pub(crate) struct DssFoldersQueryReader {
    pub projects: Arc<DssProjectService>,
    pub readonly_db: PgPool,
}

#[async_trait]
impl FoldersQueryReader for DssFoldersQueryReader {
    async fn list_folders<'a>(
        &'a self,
        user_id: &'a MacroUserIdStr<'static>,
    ) -> Result<Vec<SoupProject<()>>, FoldersQueryError> {
        let projects = self
            .projects
            .list_accessible_projects(user_id.clone())
            .await
            .map_err(|error| FoldersQueryError::Internal(anyhow::Error::from(error)))?;

        let initiative_ids: Vec<Uuid> = projects
            .iter()
            .filter_map(|project| project.initiative_id)
            .collect();
        let appearances = if initiative_ids.is_empty() {
            HashMap::new()
        } else {
            load_initiative_appearances(&self.readonly_db, &initiative_ids)
                .await
                .map_err(|error| FoldersQueryError::Internal(anyhow::Error::from(error)))?
        };

        Ok(projects
            .into_iter()
            .filter_map(|project| {
                let appearance = project
                    .initiative_id
                    .and_then(|initiative_id| appearances.get(&initiative_id).cloned());
                match project_to_soup(project, appearance) {
                    Ok(project) => Some(project),
                    Err(error) => {
                        tracing::error!(error = %error, "skipping inaccessible folder shape");
                        None
                    }
                }
            })
            .collect())
    }
}

async fn load_initiative_appearances(
    db: &PgPool,
    initiative_ids: &[Uuid],
) -> Result<HashMap<Uuid, EntityAppearance>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT id, appearance
        FROM initiative
        WHERE id = ANY($1)
          AND appearance IS NOT NULL
        "#,
        initiative_ids,
    )
    .fetch_all(db)
    .await?;

    let mut appearances = HashMap::with_capacity(rows.len());
    for row in rows {
        if let Some(raw) = row.appearance {
            match serde_json::from_value::<EntityAppearance>(raw) {
                Ok(parsed) => {
                    appearances.insert(row.id, parsed);
                }
                Err(error) => {
                    tracing::warn!(initiative_id = %row.id, error = %error, "ignoring malformed initiative appearance");
                }
            }
        }
    }
    Ok(appearances)
}

fn project_to_soup(
    project: Project,
    appearance: Option<EntityAppearance>,
) -> Result<SoupProject<()>, String> {
    let id = Uuid::parse_str(&project.id).map_err(|error| error.to_string())?;
    let parent_id = project
        .parent_id
        .as_deref()
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|error| error.to_string())?;

    Ok(SoupProject {
        id,
        name: project.name,
        owner_id: project.user_id,
        parent_id,
        initiative_id: project.initiative_id,
        appearance,
        created_at: project
            .created_at
            .unwrap_or_else(|| Utc.timestamp_opt(0, 0).unwrap()),
        updated_at: project
            .updated_at
            .unwrap_or_else(|| Utc.timestamp_opt(0, 0).unwrap()),
        viewed_at: None,
        deleted_at: project.deleted_at,
        extra: (),
    })
}
