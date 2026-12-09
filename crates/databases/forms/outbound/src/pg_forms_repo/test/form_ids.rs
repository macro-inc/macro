//! Live and trashed forms keep their ids from collab surfaces until purged.

use std::sync::Arc;

use collab_surface_core::ports::FormIds;

use super::*;
use crate::form_ids::RepositoryFormIds;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn live_and_trashed_forms_keep_their_ids_from_collab_surfaces_until_purged(pool: PgPool) {
    let table = insert_table(&pool).await;
    let repo = Arc::new(PgFormsRepo::new(pool.clone()));
    let ids = RepositoryFormIds::new(repo.clone());
    let form = form_over(&table);
    repo.create_form(&form, &layout_over(&table), false)
        .await
        .unwrap();

    // Live, before its builder ever opened: no surface holds the id yet.
    assert!(ids.is_form_id(form.id.into_uuid()).await.unwrap());
    repo.trash_form(form.id, at(10)).await.unwrap();
    assert!(ids.is_form_id(form.id.into_uuid()).await.unwrap());
    repo.delete_form(form.id).await.unwrap();
    assert!(!ids.is_form_id(form.id.into_uuid()).await.unwrap());
    assert!(!ids.is_form_id(Uuid::from_u128(0xabba)).await.unwrap());
}
