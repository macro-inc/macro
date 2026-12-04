//! The databases artifacts keep their own data in, through the databases
//! domain service, as forms reach theirs.

use std::sync::Arc;

use bot_id::BotId;
use databases::domain::duplicate::{DatabaseDuplicateService, DuplicateContents};
use databases::domain::models::{
    AppliedOps, CreateDatabase, DatabaseError, DatabaseId, OpBatch, QueryId, SavedQueryError,
    Viewer,
};
use databases::domain::ports::{DatabaseMetadataReads, DatabaseRowWrites, DatabasesService};
use entity_access::domain::models::{EntityAccessReceipt, EntityType, RequiredPermission};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::{
    EditAccessLevel, OwnerAccessLevel, ViewAccessLevel,
};

use crate::domain::error::ArtifactError;
use crate::domain::ports::ArtifactDatabases;

/// The receipt for a database the artifact domain decided access to itself:
/// it checked the viewer's level on the artifact before calling, as forms
/// check a respondent before writing their answers.
fn internal_receipt<Level: RequiredPermission>(
    database_id: uuid::Uuid,
) -> EntityAccessReceipt<Level> {
    EntityAccessReceipt::dangerously_assert_internal_user(
        &database_id.to_string(),
        EntityType::Database,
    )
}

/// [`ArtifactDatabases`] over the databases domain service.
pub struct ServiceDatabases<D>(pub Arc<D>);

impl<D> ArtifactDatabases for ServiceDatabases<D>
where
    D: DatabasesService + DatabaseRowWrites + DatabaseMetadataReads + DatabaseDuplicateService,
{
    async fn create(
        &self,
        owner: &MacroUserIdStr<'static>,
        acting_bot: Option<BotId>,
        name: &str,
    ) -> Result<uuid::Uuid, ArtifactError> {
        let database = self
            .0
            .create_database(CreateDatabase {
                name: name.to_owned(),
                owner_id: owner.clone(),
                acting_bot,
                first_table: None,
            })
            .await?;
        Ok(database.id.into_uuid())
    }

    async fn duplicate_structure(
        &self,
        source: uuid::Uuid,
        owner: &MacroUserIdStr<'static>,
        acting_bot: Option<BotId>,
        name: &str,
    ) -> Result<uuid::Uuid, ArtifactError> {
        let copy = self
            .0
            .duplicate_database(
                internal_receipt::<ViewAccessLevel>(source),
                owner.clone(),
                acting_bot,
                Some(name.to_owned()),
                DuplicateContents::Structure,
            )
            .await?;
        Ok(copy.id.into_uuid())
    }

    async fn duplicate_queries(
        &self,
        source: uuid::Uuid,
        copy: uuid::Uuid,
        owner: &MacroUserIdStr<'static>,
        queries: Vec<uuid::Uuid>,
    ) -> Result<Vec<(uuid::Uuid, uuid::Uuid)>, ArtifactError> {
        let copied = self
            .0
            .duplicate_queries(
                internal_receipt::<ViewAccessLevel>(source),
                DatabaseId::from_uuid(copy),
                owner.clone(),
                queries.into_iter().map(QueryId::from_uuid).collect(),
            )
            .await
            .map_err(|error| match error {
                // The owner cannot see the copy made for them a moment ago.
                SavedQueryError::NotFound => ArtifactError::Internal(anyhow::anyhow!(
                    "a remix's database was not its owner's"
                )),
                error => ArtifactError::Internal(anyhow::Error::new(error)),
            })?;
        Ok(copied
            .into_iter()
            .map(|(query, duplicate)| (query.into_uuid(), duplicate.into_uuid()))
            .collect())
    }

    async fn owner_of(&self, database_id: uuid::Uuid) -> Result<Option<String>, ArtifactError> {
        match self
            .0
            .database_metadata(internal_receipt::<ViewAccessLevel>(database_id))
            .await
        {
            Ok(database) => Ok(Some(database.owner_id)),
            Err(DatabaseError::NotFound) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    async fn discard(&self, database_id: uuid::Uuid) {
        if let Err(error) = self
            .0
            .delete_database_permanently(internal_receipt::<OwnerAccessLevel>(database_id))
            .await
        {
            tracing::error!(error = ?error, %database_id, "failed to remove a database no artifact kept");
        }
    }

    async fn apply_rows(
        &self,
        database_id: uuid::Uuid,
        viewer: Viewer,
        batch: OpBatch,
    ) -> Result<AppliedOps, ArtifactError> {
        Ok(self
            .0
            .apply_row_ops(
                internal_receipt::<EditAccessLevel>(database_id),
                viewer,
                batch,
            )
            .await?)
    }
}
