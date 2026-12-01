//! The artifact's own database: chosen once, by the first version that
//! declares one, and changed at "Can use" through the artifact.

use databases::domain::models::Viewer as DatabaseViewer;

use super::*;
use crate::domain::models::Declares;
use crate::domain::ports::Attached;

impl<Versions, Objects, Documents, Rollout, Records, Databases, Saved>
    ArtifactService<Versions, Objects, Documents, Rollout, Records, Databases, Saved>
where
    Versions: ArtifactVersions,
    Objects: ArtifactObjects,
    Documents: ArtifactDocuments,
    Rollout: ArtifactsRollout,
    Records: ArtifactRecords + ArtifactPolicies + ArtifactReports,
    Databases: ArtifactDatabases,
    Saved: VersionSaved,
{
    /// Resolve what a save's `declares` says about the artifact's database
    /// to the database the artifact keeps, which the stored version then
    /// names by id.
    ///
    /// The first declaration decides: an id names a database the owner owns,
    /// and `true` creates one for the owner. After that the artifact keeps
    /// it: `true` names it, and any other id is refused, so an editor cannot
    /// attach someone else's table and hand it to everyone who can open the
    /// artifact. Returns the database this call created, so a create that
    /// fails later can remove it.
    pub(super) async fn resolve_database(
        &self,
        document: &ArtifactDocument,
        declares: &mut Declares,
        publisher: &Publisher,
    ) -> Result<Option<uuid::Uuid>, ArtifactError> {
        let Some(declared) = declares.database else {
            return Ok(None);
        };

        if let Some(kept) = self.records.database(&document.document_id).await? {
            if matches!(declared, DatabaseDeclaration::Id(id) if id != kept) {
                return Err(ArtifactError::InvalidPage(format!(
                    "this artifact keeps its data in database {kept}; a version cannot name another"
                )));
            }
            declares.database = Some(DatabaseDeclaration::Id(kept));
            return Ok(None);
        }

        // A shared read runs as one person, and so does the database an
        // artifact keeps: its owner, who opens it like any other.
        let Some(owner) = &document.owner else {
            return Err(ArtifactError::InvalidPage(
                "only an artifact a person owns keeps a database of its own".to_owned(),
            ));
        };

        let (database_id, created) = match declared {
            DatabaseDeclaration::Id(id) => {
                // Attaching a database shares it with everyone the artifact
                // is shared with, so only the owner, or their own agent,
                // attaches one: an editor may not hand out the owner's
                // other databases.
                if publisher.user_id.as_ref() != owner.as_ref() {
                    return Err(ArtifactError::InvalidPage(
                        "only the artifact's owner can attach an existing database; declare a new one instead".to_owned(),
                    ));
                }
                let owner_id = self.databases.owner_of(id).await?;
                if owner_id.as_deref() != Some(owner.as_ref()) {
                    return Err(ArtifactError::InvalidPage(format!(
                        "database {id} is not one this artifact's owner owns"
                    )));
                }
                (id, false)
            }
            DatabaseDeclaration::Own(_) => {
                // The bot saving for the owner made it; one saving for an
                // editor did not act for the owner, so it goes unattributed.
                let acting_bot = publisher
                    .bot_id
                    .filter(|_| publisher.user_id.as_ref() == owner.as_ref());
                let id = self
                    .databases
                    .create(owner, acting_bot, &document.name)
                    .await?;
                (id, true)
            }
        };

        let attached = self
            .records
            .attach_database(&document.document_id, database_id)
            .await;
        let kept = match attached {
            Ok(Attached::Now) => database_id,
            // Another save attached one first; the artifact keeps that one.
            Ok(Attached::Already(kept)) if created || kept == database_id => kept,
            Ok(Attached::Already(kept)) => {
                return Err(ArtifactError::InvalidPage(format!(
                    "this artifact keeps its data in database {kept}; a version cannot name another"
                )));
            }
            Ok(Attached::ToAnother) => {
                if created {
                    self.databases.discard(database_id).await;
                }
                return Err(ArtifactError::InvalidPage(format!(
                    "database {database_id} already belongs to another artifact"
                )));
            }
            Err(error) => {
                if created {
                    self.databases.discard(database_id).await;
                }
                return Err(error);
            }
        };
        if created && kept != database_id {
            self.databases.discard(database_id).await;
        }

        declares.database = Some(DatabaseDeclaration::Id(kept));
        Ok((created && kept == database_id).then_some(kept))
    }

    /// Row inserts, updates and deletes on the artifact's database for
    /// someone who can use the artifact. The artifact accepts them as a form
    /// accepts responses: the database's own sharing is not asked, and
    /// anything but a row change is refused.
    pub(super) async fn apply_rows(
        &self,
        receipt: &EntityAccessReceipt<CommentAccessLevel>,
        batch: OpBatch,
    ) -> Result<AppliedOps, ArtifactError> {
        let publisher = publisher_of(receipt.auth())?;
        let document = self.document(&receipt.entity().entity_id).await?;

        // Access through the artifact ends when it is trashed; the database
        // itself is kept for its owner.
        if document.trashed {
            return Err(ArtifactError::NotFound);
        }
        let database_id = self
            .records
            .database(&document.document_id)
            .await?
            .ok_or(ArtifactError::NoDatabase)?;
        tracing::Span::current().record("database_id", tracing::field::display(database_id));

        self.databases
            .apply_rows(
                database_id,
                DatabaseViewer {
                    user_id: publisher.user_id,
                    acting_bot: publisher.bot_id,
                },
                batch,
            )
            .await
    }
}
