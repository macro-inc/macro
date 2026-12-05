//! Form hydration for Soup's ID-based query modes. Cursor pages read forms
//! through the dynamic query's `form` arm.

#[cfg(test)]
mod test;

use model_entity::EntityType;
use model_owner::Owner;
use models_soup::{
    form::{Audience, FormStatus, SoupForm},
    item::SoupItem,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::models::AdvancedSortParams;

/// The live forms among `req.entities` the viewer holds a grant on, as the
/// dynamic query's `form` arm gates them, Drive visibility aside: an
/// explicit id names the form the caller wants.
pub(super) async fn by_ids(
    db: &PgPool,
    req: AdvancedSortParams<'_>,
) -> Result<Vec<SoupItem<()>>, sqlx::Error> {
    let ids = req
        .entities
        .iter()
        .filter(|entity| entity.entity_type == EntityType::Form)
        .filter_map(|entity| entity.entity_id.parse::<Uuid>().ok())
        .collect::<Vec<_>>();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_file!(
        "src/outbound/pg_soup_repo/form/by_ids.sql",
        req.user_id.as_ref(),
        &ids,
    )
    .fetch_all(db)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(SoupItem::Form(SoupForm {
                id: row.id,
                name: row.name,
                description: row.description,
                appearance: row.appearance.map(|value| value.0),
                owner_id: Owner::from_principal_str(&row.owner_id).map_err(super::type_err)?,
                database_id: row.database_id,
                table_id: row.table_id,
                status: row.status.parse::<FormStatus>().map_err(super::type_err)?,
                audience: row.audience.parse::<Audience>().map_err(super::type_err)?,
                is_hidden_in_drive: row.is_hidden_in_drive,
                project_id: super::parse_folder_id(row.project_id)?,
                created_at: row.created_at,
                updated_at: row.updated_at,
                trashed_at: row.trashed_at,
                extra: (),
            }))
        })
        .collect()
}
