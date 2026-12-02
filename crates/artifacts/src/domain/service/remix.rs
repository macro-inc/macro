//! Remix: a new artifact, owned by whoever remixes it, with the current
//! version's files and declarations. Approvals, data, consents and sharing
//! stay with the original; its own database comes over as an empty copy of
//! its structure.

use super::*;
use crate::domain::models::{Declares, RemixArtifact, RemixOrigin};
use crate::domain::ports::Attached;

/// What a remix's name adds to the original's.
const REMIX_SUFFIX: &str = " remix";

/// The longest document name, in characters (each at least one grapheme).
const MAX_NAME_CHARS: usize = 200;

/// "<name> remix", the original's name cut short when the suffix would push
/// it past the longest name allowed.
pub(super) fn remix_name(name: &str) -> String {
    let base: String = name
        .chars()
        .take(MAX_NAME_CHARS - REMIX_SUFFIX.chars().count())
        .collect();
    format!("{}{REMIX_SUFFIX}", base.trim_end())
}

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
    /// Remix the receipt's artifact for `principal`.
    pub(super) async fn remix_artifact(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        principal: &CreationPrincipal,
        request: RemixArtifact,
        now: DateTime<Utc>,
    ) -> Result<Artifact, ArtifactError> {
        // A visitor on a public link sees the page but not its files.
        self.refuse_visitor(receipt).await?;
        let publisher = Publisher {
            user_id: principal
                .user()
                .cloned()
                .ok_or(ArtifactError::NoActingUser)?,
            bot_id: principal.bot(),
        };
        self.require_enabled(&publisher).await?;

        let source = self.document(&receipt.entity().entity_id).await?;
        if source.trashed {
            return Err(ArtifactError::NotFound);
        }
        let original = self.current(&source.document_id).await?;
        tracing::Span::current().record("version", original.number);
        let name = match request.name {
            Some(name) => name,
            None => remix_name(&source.name),
        };

        let remix = self.documents.create(principal, &name, None).await?;
        tracing::Span::current().record("document_id", remix.document_id.as_str());

        // The `artifacts` row, the database and version 1 all land, or the
        // document goes, taking its row with it, and so does a database made
        // for it.
        let mut created_database = None;
        let saved = async {
            let origin = RemixOrigin {
                document_id: Some(source.document_id.clone()),
                version: original.number,
            };
            self.records
                .insert(&remix.document_id, Some(&origin))
                .await?;
            let mut declares = original.declares.clone();
            if declares.database.is_some() {
                created_database = Some(
                    self.remix_database(&source, &remix, &publisher, &mut declares)
                        .await?,
                );
            }
            for file in original.files.values() {
                self.objects
                    .copy(&source.document_id, &remix.document_id, &file.sha256)
                    .await?;
            }

            let version = ArtifactVersion {
                document_id: remix.document_id.clone(),
                number: 1,
                files: original.files.clone(),
                scenes: original.scenes.clone(),
                runtime: original.runtime,
                declares,
                message: Some(format!(
                    "Remixed from {} version {}",
                    source.name, original.number
                )),
                publisher,
                created_at: now,
            };
            if !self.versions.insert_next(&version).await? {
                return Err(ArtifactError::Internal(anyhow::anyhow!(
                    "a new remix already had a version"
                )));
            }
            self.saved.saved(None, &version).await;
            Ok::<_, ArtifactError>(version)
        }
        .await;

        match saved {
            Ok(current) => {
                if let Some(session_id) = request.origin_session {
                    self.share_with_origin_channel(&remix.document_id, session_id)
                        .await;
                }
                Ok(Artifact {
                    database_id: declared_database_id(&current),
                    document_id: remix.document_id,
                    name: remix.name,
                    remixed_from: Some(RemixOrigin {
                        document_id: Some(source.document_id),
                        version: original.number,
                    }),
                    current,
                })
            }
            Err(error) => {
                if let Some(database_id) = created_database {
                    self.databases.discard(database_id).await;
                }
                self.documents.discard(&remix.document_id).await;
                Err(error)
            }
        }
    }

    /// The remix's own database: an empty copy of the structure of the one
    /// the original keeps, owned by whoever remixes it, or a new one when the
    /// original's was since removed. Returns the database made.
    async fn remix_database(
        &self,
        source: &ArtifactDocument,
        remix: &ArtifactDocument,
        publisher: &Publisher,
        declares: &mut Declares,
    ) -> Result<uuid::Uuid, ArtifactError> {
        let database_id = match self.records.database(&source.document_id).await? {
            // Anyone who can open the artifact reads its database through
            // it, structure included, so copying the structure shows the
            // remixer nothing new.
            Some(kept) => {
                self.databases
                    .duplicate_structure(
                        kept,
                        &publisher.user_id,
                        publisher.bot_id,
                        &remix.name,
                    )
                    .await?
            }
            None => {
                self.databases
                    .create(&publisher.user_id, publisher.bot_id, &remix.name)
                    .await?
            }
        };

        match self
            .records
            .attach_database(&remix.document_id, database_id)
            .await
        {
            Ok(Attached::Now) => {
                declares.database = Some(DatabaseDeclaration::Id(database_id));
                Ok(database_id)
            }
            Ok(Attached::Already(_) | Attached::ToAnother) => {
                self.databases.discard(database_id).await;
                Err(ArtifactError::Internal(anyhow::anyhow!(
                    "a new remix's database was already attached"
                )))
            }
            Err(error) => {
                self.databases.discard(database_id).await;
                Err(error)
            }
        }
    }
}
